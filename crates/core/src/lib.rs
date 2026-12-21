use rustinput_config::Settings;
pub use rustinput_protocol::MAJOR;
use std::{io, path::PathBuf, sync::Mutex};

pub struct Preferences {
    path: PathBuf,
    settings: Mutex<Settings>,
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct InputOptions {
    pub developer: bool,
    pub quick: bool,
    pub wake: bool,
    pub idle_return: bool,
    pub idle_seconds: u32,
    pub root_wifi: bool,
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
    pub fn input_options(&self, change: Option<InputOptions>) -> io::Result<InputOptions> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| io::Error::other("settings unavailable"))?;
        if let Some(options) = change {
            if !rustinput_config::IDLE_SECONDS.contains(&options.idle_seconds) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "空闲时长应在 10 秒到 120 分钟之间",
                ));
            }
            let mut next = current.clone();
            next.developer = options.developer;
            next.quick_switch = options.developer && options.quick;
            next.root_wifi = options.developer && options.root_wifi;
            next.wake_screen = options.wake;
            next.idle_return = options.idle_return;
            next.idle_seconds = options.idle_seconds;
            next.save(&self.path)?;
            *current = next;
        }
        Ok(InputOptions {
            developer: current.developer,
            quick: current.developer && current.quick_switch,
            wake: current.wake_screen,
            idle_return: current.idle_return,
            idle_seconds: current.idle_seconds,
            root_wifi: current.developer && current.root_wifi,
        })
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
