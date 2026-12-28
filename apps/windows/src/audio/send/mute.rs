//! Temporary mute of the exact render device opened for loopback.
use std::sync::{
    Arc,
    atomic::{
        AtomicBool,
        Ordering::{Acquire, Release},
    },
};
use windows::{
    Win32::{
        Foundation::S_OK,
        Media::Audio::{AUDIO_VOLUME_NOTIFICATION_DATA, Endpoints::*, IMMDevice},
        System::Com::CLSCTX_ALL,
    },
    core::{Interface, Result, implement},
};

#[implement(IAudioEndpointVolumeCallback)]
struct Changes(Arc<AtomicBool>);

impl IAudioEndpointVolumeCallback_Impl for Changes_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: the system owns the event for the duration of this callback.
        // Any unmute while we own the mute relinquishes it, even if the user
        // immediately mutes again. A level-only change does not.
        if let Some(event) = unsafe { data.as_ref() }
            && !event.bMuted.as_bool()
        {
            self.0.store(true, Release);
        }
        Ok(())
    }
}

struct Guard {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    overridden: Arc<AtomicBool>,
    owned: bool,
}

impl Guard {
    fn acquire(device: &IMMDevice) -> Result<Option<Self>> {
        // SAFETY: this worker owns the COM apartment through the guard's drop.
        unsafe {
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            if volume.GetMute()?.as_bool() {
                return Ok(None);
            }
            let overridden = Arc::new(AtomicBool::new(false));
            let callback: IAudioEndpointVolumeCallback = Changes(overridden.clone()).into();
            volume.RegisterControlChangeNotify(&callback)?;
            let mut guard = Self {
                volume,
                callback,
                overridden,
                owned: false,
            };
            // The generated wrapper discards S_FALSE (already muted). Only
            // take ownership when Windows confirms that we changed the state.
            let result = (guard.volume.vtable().SetMute)(
                guard.volume.as_raw(),
                true.into(),
                std::ptr::null(),
            );
            result.ok()?;
            guard.owned = result == S_OK;
            Ok(guard.owned.then_some(guard))
        }
    }

    fn restore(&mut self) -> Result<()> {
        // SAFETY: restore on the original device, never on a new default.
        unsafe {
            if self.owned && self.volume.GetMute()?.as_bool() && !self.overridden.load(Acquire) {
                self.volume.SetMute(false, std::ptr::null())?;
            }
        }
        self.owned = false;
        Ok(())
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.restore();
        // SAFETY: the guard owns a successful registration and the callback.
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

#[derive(Default)]
pub(super) struct AutoMute {
    requested: bool,
    guard: Option<Guard>,
}

impl AutoMute {
    pub fn requested(&self) -> bool {
        self.requested
    }

    pub fn change(&mut self, device: &IMMDevice, requested: bool) -> Result<()> {
        self.requested = requested;
        if !requested {
            return self.restore();
        }
        if self.guard.is_none() {
            self.guard = Guard::acquire(device)?;
        }
        Ok(())
    }

    pub fn restore(&mut self) -> Result<()> {
        if let Some(guard) = self.guard.as_mut() {
            guard.restore()?;
            self.guard = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_unmute_and_remute_relinquish_the_original_mute() {
        let changed = Arc::new(AtomicBool::new(false));
        let callback: IAudioEndpointVolumeCallback = Changes(changed.clone()).into();
        for (muted, overridden) in [(true, false), (false, true), (true, true)] {
            let mut event = AUDIO_VOLUME_NOTIFICATION_DATA {
                bMuted: muted.into(),
                ..Default::default()
            };
            // SAFETY: event lives through the synchronous test notification.
            unsafe { callback.OnNotify(&mut event).unwrap() };
            assert_eq!(changed.load(Acquire), overridden);
        }
    }
}
