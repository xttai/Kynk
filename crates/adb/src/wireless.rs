use crate::{command, run};
use std::{io, net::SocketAddr, path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, time::timeout};

fn endpoint(address: &str) -> io::Result<SocketAddr> {
    address
        .trim()
        .parse::<SocketAddr>()
        .ok()
        .filter(|v| v.port() != 0 && !v.ip().is_unspecified() && !v.ip().is_multicast())
        .ok_or_else(|| io::Error::other("请输入设备 IP 和端口，例如 192.0.2.8:12345"))
}

pub async fn discover(exe: &Path) -> io::Result<Vec<(String, String)>> {
    Ok(services(exe)
        .await?
        .into_iter()
        .map(|s| (s.kind, s.address))
        .collect())
}

#[derive(PartialEq, Eq, Debug)]
pub struct Service {
    pub instance: String,
    pub kind: String,
    pub address: String,
}
impl Service {
    pub fn matches(&self, serial: &str, instance: Option<&str>, tls: bool) -> bool {
        if self.kind != if tls { "connect" } else { "legacy" } {
            return false;
        }
        match instance {
            Some(name) => self.instance == name,
            None => !serial.is_empty() && self.instance.starts_with(&format!("adb-{serial}-")),
        }
    }
}
pub async fn identity(exe: &Path, id: u64) -> io::Result<(String, Option<String>)> {
    let raw = run(
        exe,
        &[
            "-t",
            &id.to_string(),
            "shell",
            "getprop ro.serialno; getprop persist.adb.wifi.guid",
        ],
    )
    .await?;
    let mut lines = raw.lines().map(str::trim);
    let serial = lines.next().unwrap_or_default();
    if serial.is_empty() || serial.eq_ignore_ascii_case("unknown") || serial.len() > 128 {
        return Err(io::Error::other("设备没有可验证的序列号，无法记忆"));
    }
    Ok((
        serial.to_owned(),
        lines.next().filter(|s| !s.is_empty()).map(str::to_owned),
    ))
}
pub async fn services(exe: &Path) -> io::Result<Vec<Service>> {
    Ok(parse_services(&run(exe, &["mdns", "services"]).await?))
}
fn parse_services(data: &str) -> Vec<Service> {
    let mut found = Vec::new();
    for line in data.lines() {
        let mut parts = line.split_whitespace();
        let instance = parts
            .next()
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_owned();
        let kind = match parts.next().unwrap_or("").trim_end_matches('.') {
            "_adb-tls-pairing._tcp" => "pair",
            "_adb-tls-connect._tcp" => "connect",
            "_adb._tcp" => "legacy",
            _ => continue,
        };
        if let Ok(addr) = endpoint(parts.next().unwrap_or("")) {
            let service = Service {
                instance,
                kind: kind.to_owned(),
                address: addr.to_string(),
            };
            if !found.contains(&service) {
                found.push(service);
            }
        }
    }
    found
}

#[test]
fn discovery_never_confuses_pairing_or_other_devices() {
    let services = parse_services(
        "adb-abc-A _adb-tls-pairing._tcp 192.0.2.1:1111\nadb-abc-A _adb-tls-connect._tcp. 192.0.2.2:2222\nadb-abcd-A _adb._tcp 192.0.2.3:5555",
    );
    assert_eq!(
        services
            .iter()
            .filter(|s| s.matches("abc", Some("adb-abc-A"), true))
            .count(),
        1
    );
    assert!(services[1].matches("abc", None, true));
    assert!(!services[2].matches("abc", None, false));
    assert!(!services[1].matches("abc", Some("adb-abc-B"), true));
}

pub async fn pair(exe: &Path, address: &str, code: &str) -> io::Result<()> {
    let addr = endpoint(address)?;
    if code.len() != 6 || !code.bytes().all(|v| v.is_ascii_digit()) {
        return Err(io::Error::other("请输入手机显示的六位配对码"));
    }
    let mut child = super::spawn(
        command(exe, &["pair", &addr.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )?;
    let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    input.write_all(code.as_bytes()).await?;
    input.write_all(b"\n").await?;
    drop(input);
    let result = timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .map_err(|_| io::Error::other("配对超时，请重新打开配对码窗口"))??;
    if !result.status.success()
        || !String::from_utf8_lossy(&result.stdout).contains("Successfully paired")
    {
        return Err(io::Error::other("配对失败，请核对配对端口、配对码和网络"));
    }
    Ok(())
}

pub async fn connect(exe: &Path, address: &str) -> io::Result<()> {
    let addr = endpoint(address)?.to_string();
    let response = run(exe, &["connect", &addr]).await?;
    if response.starts_with("connected to ") || response.starts_with("already connected to ") {
        return Ok(());
    }
    if response.contains("authenticate") {
        return Err(io::Error::other(
            "无线授权失败，请先配对或在设备上确认调试授权",
        ));
    }
    Err(io::Error::other(
        "无法连接，请检查同一局域网和无线调试首页的连接端口",
    ))
}

pub async fn disconnect(exe: &Path, serial: &str) -> io::Result<()> {
    let mdns = serial.contains("._adb-tls-connect._tcp")
        && serial
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    if !mdns {
        endpoint(serial)?;
    }
    let reply = run(exe, &["disconnect", serial]).await?;
    if !reply.starts_with("disconnected") {
        return Err(io::Error::other("断开失败，请刷新设备列表"));
    }
    Ok(())
}

#[test]
fn requires_single_explicit_endpoint() {
    for bad in [
        "",
        "192.0.2.5",
        "::",
        "0.0.0.0:5555",
        "127.0.0.1:0",
        "--all",
        "192.0.2.5:65536",
    ] {
        assert!(endpoint(bad).is_err());
    }
    assert_eq!(endpoint("[::1]:37001").unwrap().port(), 37001);
}
