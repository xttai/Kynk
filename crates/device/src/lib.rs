use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Transport {
    Usb,
    Wireless,
    Local,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Status {
    Online,
    Unauthorized,
    Offline,
    Other(String),
}
impl From<&str> for Status {
    fn from(value: &str) -> Self {
        match value {
            "device" => Self::Online,
            "unauthorized" | "authorizing" => Self::Unauthorized,
            "offline" => Self::Offline,
            other => Self::Other(other.to_owned()),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub serial: String,
    pub transport_id: Option<u64>,
    pub transport: Transport,
    pub status: Status,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub release: Option<String>,
    pub sdk: Option<u32>,
    pub diagnostic: Option<String>,
}
impl Endpoint {
    pub fn key(&self) -> String {
        format!("{}:{}", self.transport_id.unwrap_or_default(), self.serial)
    }
}
#[test]
fn unknown_is_not_online() {
    assert_ne!(Status::from("recovery"), Status::Online);
}
#[test]
fn authorization_distinct() {
    assert_ne!(Status::from("unauthorized"), Status::from("offline"));
}
