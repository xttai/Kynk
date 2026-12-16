#![windows_subsystem = "windows"]
use std::{
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::{
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
    w,
};

fn close(root: &Path) -> io::Result<()> {
    // SAFETY: identify the tray owner by its full executable path before requesting normal exit.
    unsafe {
        let window = FindWindowW(w!("Kynk.Tray"), w!("Kynk"));
        if window.is_null() {
            return Ok(());
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut buffer = vec![0u16; 32768];
            let mut n = buffer.len() as u32;
            if QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut n) == 0 {
                return Err(io::Error::last_os_error());
            }
            let image = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..n as usize]));
            if image.canonicalize()? != root.join("Kynk.exe").canonicalize()? {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if PostMessageW(window, WM_APP + 24, 0, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            if WaitForSingleObject(handle, 10000) != WAIT_OBJECT_0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Ok(())
        })();
        CloseHandle(handle);
        result
    }
}

fn clear_profile(parent: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    if !parent.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = parent.join("dev.kynk.desktop");
    for attempt in 0..21 {
        let info = match fs::symlink_metadata(&path) {
            Ok(info) => info,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if !info.is_dir() || info.file_attributes() & 0x400 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        match fs::remove_dir_all(&path) {
            Ok(()) => return Ok(()),
            Err(e) if attempt == 20 => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    unreachable!()
}
fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    match args.next().and_then(|s| s.into_string().ok()).as_deref() {
        Some("close") => close(&root),
        Some("purge") => {
            for key in ["LOCALAPPDATA", "APPDATA"] {
                let path = std::env::var_os(key).ok_or(io::ErrorKind::NotFound)?;
                clear_profile(Path::new(&path))?;
            }
            Ok(())
        }
        None => rustinput_adb::service::stop_bundled(&root).map(|_| ()),
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
fn main() {
    if run().is_err() {
        std::process::exit(1)
    }
}

#[test]
fn isolated_cleanup() {
    let sandbox = std::env::temp_dir().join(format!(
        "kynk-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&sandbox).unwrap();
    let app = sandbox.join("dev.kynk.desktop");
    fs::create_dir_all(app.join("EBWebView")).unwrap();
    fs::write(app.join("settings.json"), "test").unwrap();
    fs::write(app.join("EBWebView/cache"), "test").unwrap();
    let other = sandbox.join("other.txt");
    fs::write(&other, "keep").unwrap();
    clear_profile(&sandbox).unwrap();
    clear_profile(&sandbox).unwrap();
    assert!(!app.exists() && other.exists());
    fs::remove_file(other).unwrap();
    fs::remove_dir(sandbox).unwrap();
}
