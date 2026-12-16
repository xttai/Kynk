//! Explicit, single-device text transfer.
#[cfg(windows)]
pub mod desktop;
pub mod wire;
pub const LIMIT: usize = 256 * 1024;
#[derive(Default)]
pub struct Policy {
    pub send: bool,
    pub receive: bool,
}
impl Policy {
    pub fn may_send(&self, locked: bool, sensitive: bool, bytes: usize) -> bool {
        self.send && !locked && !sensitive && bytes <= 256 * 1024
    }
}
#[test]
fn opt_in_and_limits() {
    let mut policy = Policy::default();
    assert!(!policy.may_send(false, false, 5));
    policy.send = true;
    assert!(!policy.may_send(true, false, 5));
    assert!(!policy.may_send(false, true, 5));
    assert!(!policy.may_send(false, false, 262145));
    assert!(policy.may_send(false, false, 262144));
}
