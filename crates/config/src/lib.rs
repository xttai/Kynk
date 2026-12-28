use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct WirelessTarget {
    pub serial: String,
    pub model: String,
    pub address: String,
    pub instance: Option<String>,
    pub tls: bool,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    schema: u8,
    // Older versions omitted false. Explicit null means follow Windows.
    #[serde(default = "legacy_chinese")]
    pub english: Option<bool>,
    #[serde(default, rename = "experimental_quick_switch", alias = "quick_switch")]
    pub quick_switch: bool,
    #[serde(default)]
    pub developer: bool,
    #[serde(default)]
    pub root_wifi: bool,
    #[serde(default = "enabled")]
    pub wake_screen: bool,
    #[serde(default = "enabled")]
    pub idle_return: bool,
    #[serde(default = "default_idle_seconds")]
    pub idle_seconds: u32,
    #[serde(default = "enabled")]
    pub close_to_tray: bool,
    pub auto_reconnect: bool,
    #[serde(default)]
    pub last_wireless: Option<WirelessTarget>,
    #[serde(default)]
    pub shortcuts: Shortcuts,
}
fn legacy_chinese() -> Option<bool> {
    Some(false)
}
fn enabled() -> bool {
    true
}
pub const IDLE_SECONDS: std::ops::RangeInclusive<u32> = 10..=7200;
fn default_idle_seconds() -> u32 {
    300
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: 1,
            english: None,
            quick_switch: false,
            developer: false,
            root_wifi: false,
            wake_screen: true,
            idle_return: true,
            idle_seconds: default_idle_seconds(),
            close_to_tray: true,
            auto_reconnect: true,
            last_wireless: None,
            shortcuts: Shortcuts::default(),
        }
    }
}
impl Settings {
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut value: Self = serde_json::from_slice(&data)?;
        if !IDLE_SECONDS.contains(&value.idle_seconds) {
            value.idle_seconds = default_idle_seconds();
        }
        // Preserve a legacy F1–F3 global switch when adding navigation defaults.
        let sc = &mut value.shortcuts;
        let raw: serde_json::Value = serde_json::from_slice(&data)?;
        if raw.get("experimental_quick_switch").is_none() {
            value.quick_switch = false;
            if sc.back == (Chord { mods: 0, vk: 112 })
                && sc.recent == (Chord { mods: 0, vk: 114 })
                && sc.home == Shortcuts::default().home
            {
                std::mem::swap(&mut sc.back, &mut sc.recent);
            }
        }
        for key in [&mut sc.back, &mut sc.home, &mut sc.recent] {
            if *key == sc.device && key.mods == 0 && (112..=114).contains(&key.vk) {
                key.mods = 2;
            }
        }
        sc.migrate_controls(&raw["shortcuts"]);
        value
            .shortcuts
            .validate()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if value.schema != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsupported schema",
            ));
        }
        Ok(value)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
#[test]
fn replace_and_reject_unknown_schema() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut cfg = Settings::load(&path).unwrap();
    cfg.save(&path).unwrap();
    cfg.auto_reconnect = false;
    cfg.last_wireless = Some(WirelessTarget {
        serial: "serial".into(),
        model: "model".into(),
        address: "192.0.2.1:5555".into(),
        instance: None,
        tls: false,
    });
    cfg.close_to_tray = false;
    cfg.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), cfg);
    fs::write(&path, br#"{"schema":2,"auto_reconnect":true}"#).unwrap();
    assert!(Settings::load(&path).is_err());
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Chord {
    pub mods: u32,
    pub vk: u16,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub back: Chord,
    pub home: Chord,
    pub recent: Chord,
    pub quick_settings: Chord,
    pub volume_down: Chord,
    pub volume_up: Chord,
    pub brightness_down: Chord,
    pub brightness_up: Chord,
    pub volume_mute: Chord,
    pub global_enabled: bool,
    pub device: Chord,
}
impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            back: Chord { mods: 0, vk: 114 },
            home: Chord { mods: 0, vk: 113 },
            recent: Chord { mods: 0, vk: 112 },
            quick_settings: Chord { mods: 0, vk: 115 },
            volume_down: Chord { mods: 0, vk: 116 },
            volume_up: Chord { mods: 0, vk: 117 },
            brightness_down: Chord { mods: 0, vk: 118 },
            brightness_up: Chord { mods: 0, vk: 119 },
            volume_mute: Chord { mods: 0, vk: 120 },
            global_enabled: true,
            device: Chord {
                mods: 3,
                vk: u16::from(b'S'),
            },
        }
    }
}
impl Shortcuts {
    pub fn global_switch(&self) -> Option<Chord> {
        self.global_enabled.then_some(self.device)
    }

    // Wire type 6 uses one-based action IDs in this order.
    pub fn android(&self) -> [Chord; 9] {
        [
            self.back,
            self.home,
            self.recent,
            self.quick_settings,
            self.volume_down,
            self.volume_up,
            self.brightness_down,
            self.brightness_up,
            self.volume_mute,
        ]
    }

    fn migrate_controls(&mut self, saved: &serde_json::Value) {
        // Only move a missing default. An explicitly saved conflict must still fail validation.
        let mut used = self.android().to_vec();
        used.push(self.device);
        for (name, key) in [
            ("quick_settings", &mut self.quick_settings),
            ("volume_down", &mut self.volume_down),
            ("volume_up", &mut self.volume_up),
            ("brightness_down", &mut self.brightness_down),
            ("brightness_up", &mut self.brightness_up),
            ("volume_mute", &mut self.volume_mute),
        ] {
            if saved.get(name).is_none() && used.iter().filter(|&&c| c == *key).count() > 1 {
                // Avoid Alt+F4. There are at most nine other bindings.
                if let Some(mods) = [2, 4, 6, 3, 5, 7, 8, 10, 12]
                    .into_iter()
                    .find(|&mods| !used.contains(&Chord { mods, vk: key.vk }))
                {
                    key.mods = mods;
                    used.push(*key);
                }
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut all = self.android().to_vec();
        all.push(self.device);
        for (i, &c) in all.iter().enumerate() {
            if all[..i].contains(&c) {
                return Err("快捷键不能重复".into());
            }
            if c.mods > 15
                || !matches!(c.vk,8|9|13|27|32..=40|45..=46|48..=57|65..=90|96..=105|112..=135)
            {
                return Err("请选择有效的主键".into());
            }
            if (c.mods == 1 && matches!(c.vk, 9 | 115))
                || (c.mods == 3 && c.vk == 46)
                || (c.mods == 8 && c.vk == 76)
            {
                return Err("该快捷键由 Windows 保留".into());
            }
        }

        if self.device.mods & 11 == 0 && !(112..=135).contains(&self.device.vk) {
            return Err("全局快捷键请搭配 Ctrl、Alt 或 Win，或选择功能键".into());
        }
        Ok(())
    }
}
#[test]
fn disabling_global_switch_preserves_the_return_chord() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(
        &path,
        r#"{"schema":1,"auto_reconnect":true,"shortcuts":{"device":{"mods":0,"vk":120}}}"#,
    )
    .unwrap();
    let mut cfg = Settings::load(&path).unwrap();
    assert_eq!(cfg.shortcuts.volume_mute, Chord { mods: 2, vk: 120 });
    assert_eq!(
        cfg.shortcuts.global_switch(),
        Some(Chord { mods: 0, vk: 120 })
    );
    cfg.shortcuts.global_enabled = false;
    cfg.save(&path).unwrap();
    let mut loaded = Settings::load(&path).unwrap().shortcuts;
    assert_eq!(loaded, cfg.shortcuts);
    assert_eq!(loaded.global_switch(), None);
    assert_eq!(loaded.device.vk, 120);
    loaded.device = loaded.volume_down;
    assert!(loaded.validate().is_err());
}
#[test]
fn migrate_shortcuts_and_detect_conflict() {
    let cfg: Settings = serde_json::from_str(r#"{"schema":1,"auto_reconnect":false}"#).unwrap();
    assert!(cfg.close_to_tray);
    assert!(!cfg.quick_switch && cfg.wake_screen);
    assert!(cfg.idle_return);
    assert_eq!(cfg.idle_seconds, 300);
    assert_eq!(cfg.shortcuts, Shortcuts::default());
    assert!(cfg.shortcuts.validate().is_ok());
    let mut invalid = cfg.shortcuts;
    invalid.device = Chord { mods: 0, vk: 65 };
    let previous: Shortcuts =
        serde_json::from_str(r#"{"device":{"mods":3,"vk":83},"computer":{"mods":3,"vk":65}}"#)
            .unwrap();
    assert_eq!(previous.device.vk, 83);
    assert_eq!(
        (previous.back.vk, previous.home.vk, previous.recent.vk),
        (114, 113, 112)
    );
    let mut conflict = previous;
    conflict.home = previous.recent;
    assert!(conflict.validate().is_err());
    assert!(
        !serde_json::to_string(&previous)
            .unwrap()
            .contains("computer")
    );
    assert!(invalid.validate().is_err());
}

#[test]
fn migrate_experiment_once() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    fs::write(&p, r#"{"schema":1,"auto_reconnect":true,"quick_switch":true,"shortcuts":{"back":{"mods":0,"vk":112},"recent":{"mods":0,"vk":114}}}"#).unwrap();
    let mut s = Settings::load(&p).unwrap();
    assert!(!s.quick_switch);
    assert_eq!(s.shortcuts.back.vk, 114);
    s.quick_switch = true;
    s.shortcuts.back.vk = 122;
    s.save(&p).unwrap();
    assert_eq!(Settings::load(&p).unwrap(), s);
}

#[test]
fn android_defaults_and_conflicts() {
    let mut sc = Shortcuts::default();
    assert_eq!(
        sc.android(),
        [114, 113, 112, 115, 116, 117, 118, 119, 120].map(|vk| Chord { mods: 0, vk })
    );
    sc.brightness_up = sc.volume_down;
    assert!(sc.validate().is_err());
    sc.brightness_up = Chord { mods: 1, vk: 115 };
    assert!(sc.validate().is_err());
    sc.brightness_up = sc.device;
    assert!(sc.validate().is_err());
}

#[test]
fn legacy_function_keys_keep_priority_over_missing_controls() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(
        &path,
        r#"{"schema":1,"auto_reconnect":true,"shortcuts":{
        "device":{"mods":0,"vk":115},"home":{"mods":2,"vk":115},
        "recent":{"mods":0,"vk":116},"back":{"mods":0,"vk":119},
        "brightness_down":{"mods":2,"vk":116}
    }}"#,
    )
    .unwrap();
    let mut cfg = Settings::load(&path).unwrap();
    let sc = cfg.shortcuts;
    assert_eq!(sc.device, Chord { mods: 0, vk: 115 });
    assert_eq!(sc.home, Chord { mods: 2, vk: 115 });
    assert_eq!(sc.recent, Chord { mods: 0, vk: 116 });
    assert_eq!(sc.back, Chord { mods: 0, vk: 119 });
    assert_eq!(sc.quick_settings, Chord { mods: 4, vk: 115 });
    assert_eq!(sc.volume_down, Chord { mods: 4, vk: 116 });
    assert_eq!(sc.volume_up, Shortcuts::default().volume_up);
    assert_eq!(sc.brightness_up, Chord { mods: 2, vk: 119 });
    cfg.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), cfg);
    cfg.shortcuts.volume_down = sc.recent;
    cfg.save(&path).unwrap();
    assert!(Settings::load(&path).is_err());
}

#[test]
fn default_switch_and_saved_override() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut cfg = Settings::load(&path).unwrap();
    assert_eq!(cfg.shortcuts.device, Chord { mods: 3, vk: 83 });
    cfg.shortcuts.device.vk = 120;
    assert!(cfg.shortcuts.validate().is_ok());
    cfg.shortcuts.volume_mute = cfg.shortcuts.device;
    assert!(cfg.shortcuts.validate().is_err());
    cfg.shortcuts.volume_mute.vk = 121;
    assert!(cfg.shortcuts.validate().is_ok());
    cfg.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap().shortcuts, cfg.shortcuts);
}
