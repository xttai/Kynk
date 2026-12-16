use std::time::Duration;
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub heartbeat: Duration,
    pub missed_limit: std::num::NonZeroU32,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            heartbeat: Duration::from_millis(500),
            missed_limit: std::num::NonZeroU32::new(3).unwrap(),
        }
    }
}
impl Timing {
    pub fn timed_out(self, elapsed: Duration) -> bool {
        elapsed >= self.heartbeat.saturating_mul(self.missed_limit.get())
    }
}
#[test]
fn timeout_boundary() {
    let timing = Timing::default();
    assert!(!timing.timed_out(Duration::from_millis(1499)));
    assert!(timing.timed_out(Duration::from_millis(1500)));
}
#[cfg(test)]
mod probe;
pub mod usb;
