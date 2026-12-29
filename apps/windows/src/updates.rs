//! Manual, stable-channel updates. The webview never supplies a URL, path or checksum.
use reqwest::{Client, StatusCode, Url, redirect::Policy};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    sync::atomic::Ordering,
    time::Duration,
};
use tauri::{AppHandle, Manager, State};
use tempfile::TempPath;
use tokio::sync::Mutex;

const LATEST: &str = "https://api.github.com/repos/xttai/Kynk/releases/latest";
const DOWNLOAD: &str = "https://github.com/xttai/Kynk/releases/download";
const INVALID: &str = "发布信息不完整，请查看 GitHub 发布页。";
const NETWORK: &str = "无法连接 GitHub，请检查网络后重试。";
const INTEGRITY: &str = "安装包校验失败，请重新下载。";
const STORAGE: &str = "无法保存安装包，请检查临时目录和可用空间。";
const BUSY: &str = "正在处理更新，请稍候。";
const EXPIRED: &str = "请重新检查更新。";
const MAX_SIZE: usize = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Available {
    version: String,
    size: usize,
}

struct Candidate {
    info: Available,
    name: String,
    digest: Option<String>,
    ready: Option<Installer>,
}

struct Installer {
    path: TempPath,
    hash: String,
}

#[derive(Default)]
pub struct Updates(Mutex<Option<Candidate>>);

fn candidate(current: &str, release: Release) -> Result<Option<Candidate>> {
    let version = release.tag_name.strip_prefix('v').ok_or(INVALID)?;
    let next = Version::parse(version).map_err(|_| INVALID)?;
    if release.draft || release.prerelease || !next.pre.is_empty() || !next.build.is_empty() {
        return Err(INVALID);
    }
    if next <= Version::parse(current).map_err(|_| INVALID)? {
        return Ok(None);
    }
    let name = format!("Kynk-{next}-windows-x64-setup.exe");
    let find = |file: &str| {
        let mut matches = release.assets.iter().filter(|a| a.name == file);
        let asset = matches.next().ok_or(INVALID)?;
        if asset.size == 0 || matches.next().is_some() {
            return Err(INVALID);
        }
        Ok(asset)
    };
    let setup = find(&name)?;
    if setup.size > MAX_SIZE || find(&format!("{name}.sha256"))?.size > 512 {
        return Err(INVALID);
    }
    Ok(Some(Candidate {
        info: Available {
            version: next.to_string(),
            size: setup.size,
        },
        name,
        digest: setup.digest.clone(),
        ready: None,
    }))
}

fn asset_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
}

async fn fetch(url: &str, limit: usize) -> Result<Vec<u8>> {
    let client = Client::builder()
        .user_agent(concat!("Kynk/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(if limit > 1024 * 1024 {
            120
        } else {
            20
        }))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() <= 3
                && attempt.previous().first().and_then(Url::host_str) == Some("github.com")
                && asset_host(attempt.url())
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| NETWORK)?;
    let mut response = client.get(url).send().await.map_err(|_| NETWORK)?;
    match response.status() {
        StatusCode::OK => {}
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            return Err("GitHub 暂时限制了请求，请稍后重试。");
        }
        _ => return Err("获取更新失败，请稍后重试或查看 GitHub 发布页。"),
    }
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(INVALID);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > limit - body.len() {
            return Err(INVALID);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn latest(current: &str) -> Result<Option<Candidate>> {
    let body = fetch(LATEST, 1024 * 1024).await?;
    candidate(current, serde_json::from_slice(&body).map_err(|_| INVALID)?)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut text, "{byte:02x}").unwrap();
    }
    text
}

fn verify(update: &Candidate, checksum: &[u8], bytes: &[u8]) -> Result<String> {
    if bytes.len() != update.info.size || !bytes.starts_with(b"MZ") {
        return Err(INTEGRITY);
    }
    let hash = hex(&Sha256::digest(bytes));
    let line = std::str::from_utf8(checksum)
        .map_err(|_| INTEGRITY)?
        .trim_end();
    if line != format!("{hash}  {}", update.name)
        || update
            .digest
            .as_ref()
            .is_some_and(|d| d != &format!("sha256:{hash}"))
    {
        return Err(INTEGRITY);
    }
    Ok(hash)
}

fn stage(update: &Candidate, checksum: &[u8], bytes: &[u8]) -> Result<Installer> {
    let hash = verify(update, checksum, bytes)?;
    let mut file = tempfile::Builder::new()
        .prefix("Kynk-update-")
        .suffix(".exe")
        .tempfile()
        .map_err(|_| STORAGE)?;
    file.write_all(bytes).map_err(|_| STORAGE)?;
    let path = file.into_temp_path();
    // Preserve Windows' normal Internet-zone checks for the unsigned installer.
    let mut zone = path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| STORAGE)?;
    Ok(Installer { path, hash })
}

async fn download(update: &Candidate) -> Result<Installer> {
    let url = format!("{DOWNLOAD}/v{}/{}", update.info.version, update.name);
    let checksum = fetch(&format!("{url}.sha256"), 512).await?;
    let bytes = fetch(&url, update.info.size).await?;
    stage(update, &checksum, &bytes)
}

impl Installer {
    fn verified_file(&self, size: usize) -> Result<File> {
        // FILE_SHARE_READ prevents a write or replacement between verification and launch.
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.path)
            .map_err(|_| INTEGRITY)?;
        if file.metadata().map_err(|_| INTEGRITY)?.len() != size as u64 {
            return Err(INTEGRITY);
        }
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 32768];
        loop {
            let count = file.read(&mut buffer).map_err(|_| INTEGRITY)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        if hex(&hash.finalize()) != self.hash {
            return Err(INTEGRITY);
        }
        Ok(file)
    }
}

#[tauri::command]
pub async fn check_update(state: State<'_, Updates>) -> Result<Option<Available>> {
    let mut slot = state.0.try_lock().map_err(|_| BUSY)?;
    *slot = None;
    *slot = latest(env!("CARGO_PKG_VERSION")).await?;
    Ok(slot.as_ref().map(|update| update.info.clone()))
}

#[tauri::command]
pub async fn download_update(state: State<'_, Updates>) -> Result<()> {
    let mut slot = state.0.try_lock().map_err(|_| BUSY)?;
    let update = slot.as_mut().ok_or(EXPIRED)?;
    update.ready = Some(download(update).await?);
    Ok(())
}

#[tauri::command]
pub fn install_update(app: AppHandle, state: State<'_, Updates>) -> Result<()> {
    use std::ptr::null;
    use windows_sys::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        w,
    };

    let mut slot = state.0.try_lock().map_err(|_| BUSY)?;
    let update = slot.as_mut().ok_or(EXPIRED)?;
    let installer = update.ready.as_ref().ok_or(EXPIRED)?;
    let _guard = installer.verified_file(update.info.size)?;
    let control = app.state::<crate::control::Control>();
    if control.busy()
        || app.state::<crate::copy_text::CopyState>().running()
        || app.state::<crate::audio::AudioState>().running()
        || control.quitting.load(Ordering::Acquire)
    {
        return Err("请先停止控制、音频转发和双向复制粘贴");
    }
    let path: Vec<_> = installer
        .path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let arg: Vec<_> = format!("/UPDATEPID={}\0", std::process::id())
        .encode_utf16()
        .collect();
    // SAFETY: both strings live through the call. Setup waits for this client to exit.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            path.as_ptr(),
            arg.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("安装程序未启动，Kynk 将继续运行。");
    }
    // Setup may still be reading the executable while Kynk exits.
    let _ = update.ready.take().unwrap().path.keep();
    crate::tray::quit_app(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Release {
        let name = "Kynk-0.3.10-windows-x64-setup.exe";
        Release {
            tag_name: "v0.3.10".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                Asset {
                    name: name.into(),
                    size: 4,
                    digest: None,
                },
                Asset {
                    name: format!("{name}.sha256"),
                    size: 101,
                    digest: None,
                },
            ],
        }
    }

    #[test]
    fn stable_versions_are_compared_numerically() {
        assert!(candidate("0.3.9", fixture()).unwrap().is_some());
        assert!(candidate("0.3.10", fixture()).unwrap().is_none());
        assert!(candidate("0.4.0", fixture()).unwrap().is_none());
        for tag in ["0.4.0", "v0.4.0-beta.1", "v0.4.0+test", "v1.0.0/other"] {
            let mut r = fixture();
            r.tag_name = tag.into();
            assert!(candidate("0.3.7", r).is_err());
        }
        let mut r = fixture();
        r.draft = true;
        assert!(candidate("0.3.7", r).is_err());
        let mut r = fixture();
        r.prerelease = true;
        assert!(candidate("0.3.7", r).is_err());
    }

    #[test]
    fn local_beta_can_upgrade_to_the_corresponding_stable_release() {
        let mut stable = fixture();
        stable.tag_name = "v0.4.1".into();
        for asset in &mut stable.assets {
            asset.name = asset.name.replace("0.3.10", "0.4.1");
        }
        assert!(candidate("0.4.1-beta", stable).unwrap().is_some());
        assert!(candidate("0.4.1-beta", fixture()).unwrap().is_none());
    }

    #[test]
    fn require_matching_setup_and_checksum_with_bounded_sizes() {
        let mut r = fixture();
        r.assets.pop();
        assert!(candidate("0.3.7", r).is_err());
        let mut r = fixture();
        r.assets[0].name = "other.exe".into();
        assert!(candidate("0.3.7", r).is_err());
        let mut r = fixture();
        r.assets[0].size = MAX_SIZE + 1;
        assert!(candidate("0.3.7", r).is_err());
        let mut r = fixture();
        r.assets.push(fixture().assets.remove(0));
        assert!(candidate("0.3.7", r).is_err());
    }

    #[test]
    fn restrict_github_asset_redirects() {
        assert!(asset_host(
            &Url::parse("https://release-assets.githubusercontent.com/file").unwrap()
        ));
        for url in [
            "http://release-assets.githubusercontent.com/file",
            "https://release-assets.githubusercontent.com.example.org/file",
            "https://objects.githubusercontent.com:8080/file",
            "https://user@objects.githubusercontent.com/file",
        ] {
            assert!(!asset_host(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn reject_mismatched_checksum_digest_filename_and_post_download_changes() {
        let mut update = candidate("0.3.7", fixture()).unwrap().unwrap();
        let bytes = b"MZ01";
        let hash = hex(&Sha256::digest(bytes));
        let checksum = format!("{hash}  {}\r\n", update.name);
        assert!(verify(&update, checksum.as_bytes(), b"MZ02").is_err());
        assert!(verify(&update, checksum.as_bytes(), b"MZ0").is_err());
        assert!(verify(&update, format!("{hash}  other.exe").as_bytes(), bytes).is_err());
        update.digest = Some("sha256:wrong".into());
        assert!(verify(&update, checksum.as_bytes(), bytes).is_err());
        update.digest = Some(format!("sha256:{hash}"));
        let file = stage(&update, checksum.as_bytes(), bytes).unwrap();
        let locked = file.verified_file(4).unwrap();
        assert!(fs::write(&file.path, b"MZ02").is_err());
        drop(locked);
        fs::write(&file.path, b"MZ02").unwrap();
        assert!(file.verified_file(4).is_err());
    }

    #[test]
    #[ignore = "downloads the public GitHub release to a temporary file without running it"]
    fn github_release_download() {
        tauri::async_runtime::block_on(async {
            let update = latest("0.0.0").await.unwrap().unwrap();
            let installer = download(&update).await.unwrap();
            installer.verified_file(update.info.size).unwrap();
            println!("{} {} {}", update.name, update.info.size, installer.hash);
        });
    }
}
