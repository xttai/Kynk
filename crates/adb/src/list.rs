use rustinput_device::{Endpoint, Status, Transport};
use std::io;

pub fn parse_list(list: &str) -> io::Result<Vec<Endpoint>> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "List of devices attached")
        .map(|line| {
            let mut parts = line.split_ascii_whitespace();
            let serial = parts.next().ok_or(io::ErrorKind::InvalidData)?;
            let state = parts.next().ok_or(io::ErrorKind::InvalidData)?;
            let mut transport_id = None;
            let mut model = None;
            let mut transport = if serial.starts_with("emulator-") {
                Transport::Local
            } else if serial.contains("_adb-tls-connect.")
                || serial.parse::<std::net::SocketAddr>().is_ok()
            {
                Transport::Wireless
            } else {
                Transport::Unknown
            };
            for field in parts {
                if let Some(v) = field.strip_prefix("transport_id:") {
                    transport_id = Some(
                        v.parse::<u64>()
                            .ok()
                            .filter(|v| *v != 0)
                            .ok_or(io::ErrorKind::InvalidData)?,
                    );
                } else if let Some(v) = field.strip_prefix("model:") {
                    model = Some(v.replace('_', " "));
                } else if field.starts_with("usb:") {
                    transport = Transport::Usb;
                }
            }
            let status = Status::from(state);
            let diagnostic = match &status {
                Status::Unauthorized => Some("请解锁设备并确认 USB 或无线调试授权"),
                Status::Offline => Some("设备离线，请检查数据线或网络，等待重新上线"),
                Status::Other(_) => {
                    Some("当前 ADB 状态不支持读取系统属性，请检查调试权限及启动模式")
                }
                _ => None,
            }
            .map(str::to_owned);
            Ok(Endpoint {
                serial: serial.to_owned(),
                transport_id,
                transport,
                status,
                model,
                manufacturer: None,
                release: None,
                sdk: None,
                diagnostic,
            })
        })
        .collect()
}
#[test]
fn empty_is_valid() {
    assert!(
        parse_list("List of devices attached\r\n\r\n")
            .unwrap()
            .is_empty()
    );
    assert!(parse_list("").unwrap().is_empty());
    assert!(parse_list("truncated").is_err());
}
