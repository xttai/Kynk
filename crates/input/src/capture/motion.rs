use std::{
    ptr::null,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SYNCHRONIZATION_SYNCHRONIZE,
        SetWaitableTimer, TIMER_MODIFY_STATE,
    },
    UI::WindowsAndMessaging::{MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT},
};

pub(super) const MOTION_INTERVAL: Duration = Duration::from_millis(1);

// A 1 ms message timeout can last a full Windows clock tick. Arm a one-shot
// only for unflushed motion. New raw input must not postpone that deadline.
pub(super) struct MotionTimer {
    handle: HANDLE,
    armed: Option<Instant>,
}

impl MotionTimer {
    pub(super) fn new() -> Self {
        // SAFETY: an unnamed, auto-reset timer owned by this capture thread.
        let handle = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                SYNCHRONIZATION_SYNCHRONIZE | TIMER_MODIFY_STATE,
            )
        };
        Self {
            handle,
            armed: None,
        }
    }

    pub(super) fn wait_until(&mut self, deadline: Instant) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return;
        }
        // SAFETY: both pointers are valid for each call. No completion callback
        // is registered. Older systems retain the bounded message-only wait.
        unsafe {
            if !self.handle.is_null() && self.armed != Some(deadline) {
                let due = -(remaining.as_nanos().div_ceil(100) as i64);
                self.armed = (SetWaitableTimer(self.handle, &due, 0, None, null(), 0) != 0)
                    .then_some(deadline);
            }
            let count = u32::from(self.armed.is_some());
            let wake = MsgWaitForMultipleObjectsEx(
                count,
                &self.handle,
                1,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if wake == WAIT_OBJECT_0 {
                self.armed = None;
            }
        }
    }
}

impl Drop for MotionTimer {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: no other thread holds the handle or waits on this timer.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_motion_never_arms_a_fresh_wait() {
        let mut timer = MotionTimer::new();
        timer.wait_until(Instant::now() - MOTION_INTERVAL);
        assert!(timer.armed.is_none());
    }

    #[test]
    #[ignore = "local clock measurement on an idle Windows thread"]
    fn measure_trailing_motion() {
        let mut timer = MotionTimer::new();
        assert!(!timer.handle.is_null());
        for precise in [false, true] {
            let mut samples = [0; 200];
            for sample in &mut samples {
                let start = Instant::now();
                while start.elapsed() < MOTION_INTERVAL {
                    if precise {
                        timer.wait_until(start + MOTION_INTERVAL);
                    } else {
                        // SAFETY: original message wait with no handles.
                        unsafe {
                            windows_sys::Win32::UI::WindowsAndMessaging::MsgWaitForMultipleObjects(
                                0,
                                null(),
                                0,
                                1,
                                QS_ALLINPUT,
                            )
                        };
                    }
                }
                *sample = start.elapsed().as_micros();
            }
            samples.sort_unstable();
            println!(
                "precise={precise} microseconds p50={} p95={} max={}",
                samples[100], samples[190], samples[199]
            );
        }
    }
}
