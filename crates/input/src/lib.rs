//! Physical key state and foreground input sharing.
#[cfg(windows)]
mod foreground;
use std::collections::BTreeSet;
#[derive(Default)]
pub struct Pressed(BTreeSet<(u16, u16)>);
impl Pressed {
    pub fn update(&mut self, page: u16, usage: u16, down: bool) -> bool {
        if down {
            self.0.insert((page, usage))
        } else {
            self.0.remove(&(page, usage))
        }
    }
    pub fn release_all(&mut self) -> BTreeSet<(u16, u16)> {
        std::mem::take(&mut self.0)
    }
}
#[test]
fn repeats_and_release() {
    let mut keys = Pressed::default();
    assert!(keys.update(7, 4, true));
    assert!(!keys.update(7, 4, true));
    assert_eq!(keys.release_all().len(), 1);
    assert!(!keys.update(7, 4, false));
}
#[cfg(windows)]
pub mod capture;
mod hid;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
pub use overlay::{english, set_english, set_motion};
