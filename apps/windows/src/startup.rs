use std::{io, path::Path};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Kynk";
pub const FLAG: &str = "--autostart";

fn command(path: &Path) -> io::Result<String> {
    let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(format!("\"{path}\" {FLAG}"))
}

fn read(user: &RegKey) -> io::Result<Option<String>> {
    match user
        .open_subkey_with_flags(RUN, KEY_READ)
        .and_then(|k| k.get_value(NAME))
    {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn update(change: Option<bool>) -> io::Result<bool> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let expected = command(&std::env::current_exe()?)?;
    let registered = read(&user)?;
    let matches = registered.as_deref() == Some(expected.as_str());
    let Some(enable) = change else {
        return Ok(matches);
    };
    if enable == matches {
        return Ok(matches);
    }
    if enable {
        if registered.is_some() {
            return Err(io::Error::other(
                "已有其他路径的 Kynk 启动项，请先在原版本中关闭",
            ));
        }
        let (key, _) = user.create_subkey_with_flags(RUN, KEY_SET_VALUE)?;
        key.set_value(NAME, &expected)?;
    } else {
        user.open_subkey_with_flags(RUN, KEY_SET_VALUE)?
            .delete_value(NAME)?;
    }
    let enabled = read(&user)?.as_deref() == Some(expected.as_str());
    if enabled != enable {
        return Err(io::Error::other("Windows 未保存启动项"));
    }
    Ok(enabled)
}

#[tauri::command]
pub fn autostart(change: Option<bool>) -> Result<bool, String> {
    update(change).map_err(|e| format!("无法访问开机启动设置：{e}"))
}

#[test]
fn quoted_unicode_path() {
    assert_eq!(
        command(Path::new(r"C:\用户\Local Apps\Kynk.exe")).unwrap(),
        r#""C:\用户\Local Apps\Kynk.exe" --autostart"#
    );
}
