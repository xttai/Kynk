pub mod audio;
mod list;
#[cfg(windows)]
pub mod service;
mod tracker;
#[cfg(windows)]
pub mod windows;
pub use list::parse_list;
use rustinput_device::{Endpoint, Status, Transport};
use std::{
    env, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::RwLock,
    time::Duration,
};
use tokio::{process::Command, time::timeout};
pub use tracker::Tracker;

pub fn locate(root: &Path, settings: &Path) -> io::Result<PathBuf> {
    let bundled = root.join("platform-tools/adb.exe");
    if bundled.is_file() {
        return Ok(bundled);
    }
    let file = settings.join("adb-path.txt");
    match std::fs::read_to_string(file) {
        Ok(raw) => {
            let path = PathBuf::from(raw.trim().trim_start_matches('\u{feff}'));
            if path.is_absolute()
                && path.is_file()
                && path
                    .file_name()
                    .is_some_and(|v| v.eq_ignore_ascii_case("adb.exe"))
            {
                return Ok(path);
            }
            return Err(io::Error::other(
                "adb-path.txt 必须指向有效的 adb.exe 绝对路径",
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(_) => return Err(io::Error::other("无法读取 adb-path.txt")),
    }
    let sdk = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .chain(env::var_os("LOCALAPPDATA").map(|v| PathBuf::from(v).join("Android/Sdk")));
    let path = env::var_os("PATH").unwrap_or_default();
    sdk.map(|v| v.join("platform-tools/adb.exe"))
        .chain(env::split_paths(&path).map(|v| v.join("adb.exe")))
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "未找到 adb.exe，请配置 Android SDK 或 adb-path.txt",
            )
        })
}
fn diagnostic(stderr: &str) -> &'static str {
    let msg = stderr.to_ascii_lowercase();
    if msg.contains("unauthorized") {
        "设备尚未授权，请解锁并确认调试"
    } else if msg.contains("offline") {
        "设备离线，请检查 USB 或网络"
    } else if msg.contains("more than one") {
        "存在多个目标，请按传输 ID 选择"
    } else if msg.contains("not found") || msg.contains("no devices") {
        "设备已断开，请刷新列表"
    } else if msg.contains("version") && msg.contains("match") {
        "ADB 版本冲突，请统一 platform-tools 版本"
    } else if msg.contains("daemon") || msg.contains("5037") {
        "ADB 服务不可用，请检查本机 5037 端口和 ADB 版本"
    } else {
        "ADB 命令失败，请检查平台工具、驱动和调试权限"
    }
}
pub mod wireless;
// After the bounded exit grace period even late tunnel cleanup commands must
// not restart the server. The gate covers process creation, never command I/O.
static EXITING: RwLock<bool> = RwLock::new(false);

fn spawn(cmd: &mut Command) -> io::Result<tokio::process::Child> {
    let exiting = EXITING.read().unwrap();
    if *exiting {
        return Err(io::ErrorKind::Interrupted.into());
    }
    cmd.spawn()
}

fn command(exe: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.kill_on_drop(true)
        .env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
        .env_remove("ANDROID_ADB_SERVER_PORT")
        .env_remove("ANDROID_SERIAL")
        .args(args);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd
}
pub(crate) async fn run(exe: &Path, args: &[&str]) -> io::Result<String> {
    let child = spawn(
        command(exe, args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
    .map_err(|e| io::Error::new(e.kind(), "无法启动 adb.exe，请检查文件和执行权限"))?;
    let result = timeout(Duration::from_secs(6), child.wait_with_output())
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ADB 超时，请检查设备和服务状态"))?
        .map_err(|e| io::Error::new(e.kind(), "无法启动 adb.exe，请检查文件和执行权限"))?;
    if !result.status.success() {
        return Err(io::Error::other(diagnostic(&String::from_utf8_lossy(
            &result.stderr,
        ))));
    }
    Ok(String::from_utf8_lossy(&result.stdout)
        .trim_end()
        .to_owned())
}
pub async fn version(exe: &Path) -> io::Result<String> {
    let stdout = run(exe, &["version"]).await?;
    let mut lines = stdout.lines();
    let api = lines
        .next()
        .and_then(|s| s.strip_prefix("Android Debug Bridge version "))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "无法识别 ADB 版本"))?;
    Ok(
        match lines.next().and_then(|s| s.strip_prefix("Version ")) {
            Some(build) => format!("{api} / {build}"),
            None => api.to_owned(),
        },
    )
}
pub async fn devices(exe: &Path) -> io::Result<Vec<Endpoint>> {
    let output = run(exe, &["devices", "-l"]).await?;
    if !output.starts_with("List of devices attached") {
        return Err(io::Error::other("ADB 列表响应异常"));
    }
    parse_list(&output)
}
pub async fn inspect(exe: &Path, mut device: Endpoint) -> Endpoint {
    if device.status != Status::Online {
        return device;
    }
    let id = device.transport_id.map(|v| v.to_string());
    let target = match &id {
        Some(v) => ["-t", v.as_str()],
        None => ["-s", device.serial.as_str()],
    };
    if device.transport == Transport::Unknown {
        let path = run(exe, &[target[0], target[1], "get-devpath"])
            .await
            .unwrap_or_default();
        if path.starts_with("usb:")
            || run(exe, &["-d", "get-serialno"])
                .await
                .is_ok_and(|s| s == device.serial)
        {
            device.transport = Transport::Usb;
        }
    }
    let props = "getprop ro.product.manufacturer; getprop ro.product.model; getprop ro.build.version.release; getprop ro.build.version.sdk";
    match run(exe, &[target[0], target[1], "shell", props]).await {
        Ok(output) => {
            let fields: Vec<_> = output.lines().map(str::trim).collect();
            if let [brand, model, release, sdk] = fields.as_slice() {
                if !brand.is_empty() {
                    device.manufacturer = Some(brand.to_string());
                }
                if !model.is_empty() {
                    device.model = Some(model.to_string());
                }
                if !release.is_empty() {
                    device.release = Some(release.to_string());
                }
                device.sdk = sdk.parse().ok();
            }
            if device.release.is_none() || device.sdk.is_none() || device.model.is_none() {
                device.diagnostic = Some("系统属性不完整，请等待设备启动后刷新".into());
            }
        }
        Err(e) => device.diagnostic = Some(e.to_string()),
    }
    device
}
#[test]
fn classify_errors() {
    assert!(diagnostic("cannot connect to daemon").contains("5037"));
    assert!(diagnostic("unauthorized").contains("授权"));
    assert!(!diagnostic("unknown private data").contains("private"));
}
#[tokio::test]
async fn missing_binary() {
    assert!(
        version(Path::new("Z:/nonexistent/rustinput/adb.exe"))
            .await
            .is_err()
    );
}

pub mod power;
pub mod tunnel;
