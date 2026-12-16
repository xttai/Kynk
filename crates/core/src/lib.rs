use rustinput_config::Settings;
pub use rustinput_protocol::MAJOR;
use std::{io, path::PathBuf, sync::Mutex};

pub struct Preferences {
    path: PathBuf,
    settings: Mutex<Settings>,
}
impl Preferences {
    pub fn language(&self, change: Option<Option<bool>>) -> io::Result<Option<bool>> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| io::Error::other("settings unavailable"))?;
        if let Some(english) = change {
            let mut next = current.clone();
            next.english = english;
            next.save(&self.path)?;
            *current = next;
        }
        Ok(current.english)
    }
    pub fn input_options(&self, change: Option<(bool, bool)>) -> io::Result<(bool, bool)> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| io::Error::other("settings unavailable"))?;
        if let Some((quick, wake)) = change {
            let mut next = current.clone();
            next.quick_switch = quick;
            next.wake_screen = wake;
            next.save(&self.path)?;
            *current = next;
        }
        Ok((current.quick_switch, current.wake_screen))
    }
    pub fn last_wireless(&self) -> Option<rustinput_config::WirelessTarget> {
        self.settings.lock().unwrap().last_wireless.clone()
    }
    pub fn remember(&self, target: rustinput_config::WirelessTarget) -> io::Result<()> {
        let mut current = self.settings.lock().unwrap();
        if current.last_wireless.as_ref() != Some(&target) {
            let mut next = current.clone();
            next.last_wireless = Some(target);
            next.save(&self.path)?;
            *current = next;
        }
        Ok(())
    }
    pub fn open(path: PathBuf) -> io::Result<Self> {
        Ok(Self {
            settings: Mutex::new(Settings::load(&path)?),
            path,
        })
    }
    pub fn close_to_tray(&self, change: Option<bool>) -> io::Result<bool> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| io::Error::other("settings unavailable"))?;
        if let Some(value) = change {
            let mut next = current.clone();
            next.close_to_tray = value;
            next.save(&self.path)?;
            *current = next;
        }
        Ok(current.close_to_tray)
    }
    pub fn reconnect(&self, change: Option<bool>) -> io::Result<bool> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| io::Error::other("settings unavailable"))?;
        if let Some(value) = change {
            let mut next = current.clone();
            next.auto_reconnect = value;
            next.save(&self.path)?;
            *current = next;
        }
        Ok(current.auto_reconnect)
    }
}
pub mod monitor;

impl Preferences {
    pub fn shortcuts(&self) -> rustinput_config::Shortcuts {
        self.settings.lock().unwrap().shortcuts
    }
    pub fn save_shortcuts(&self, shortcuts: rustinput_config::Shortcuts) -> Result<(), String> {
        shortcuts.validate()?;
        let mut current = self.settings.lock().unwrap();
        let mut next = current.clone();
        next.shortcuts = shortcuts;
        next.save(&self.path).map_err(|e| e.to_string())?;
        *current = next;
        Ok(())
    }
}
