use rustinput_core::Preferences;
#[test]
fn language_round_trip_preserves_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let prefs = Preferences::open(path.clone()).unwrap();
    assert_eq!(prefs.language(None).unwrap(), None);
    prefs.close_to_tray(Some(false)).unwrap();
    assert_eq!(
        Preferences::open(path.clone())
            .unwrap()
            .language(None)
            .unwrap(),
        None
    );
    prefs.language(Some(Some(true))).unwrap();
    let reopened = Preferences::open(path.clone()).unwrap();
    assert_eq!(reopened.language(None).unwrap(), Some(true));
    assert!(!reopened.close_to_tray(None).unwrap());
    reopened.language(Some(Some(false))).unwrap();
    assert_eq!(
        Preferences::open(path.clone())
            .unwrap()
            .language(None)
            .unwrap(),
        Some(false)
    );
    reopened.language(Some(None)).unwrap();
    assert_eq!(
        Preferences::open(path.clone())
            .unwrap()
            .language(None)
            .unwrap(),
        None
    );
    std::fs::write(&path, r#"{"schema":1,"auto_reconnect":true}"#).unwrap();
    assert_eq!(
        Preferences::open(path).unwrap().language(None).unwrap(),
        Some(false)
    );
}
#[test]
fn persists_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    Preferences::open(path.clone())
        .unwrap()
        .reconnect(Some(false))
        .unwrap();
    assert!(!Preferences::open(path).unwrap().reconnect(None).unwrap());
}
#[test]
fn failure_preserves_memory_value() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = Preferences::open(dir.path().join("nested/settings.json")).unwrap();
    std::fs::write(dir.path().join("nested"), b"file").unwrap();
    assert!(prefs.reconnect(Some(false)).is_err());
    assert!(prefs.reconnect(None).unwrap());
}
#[test]
fn shortcut_round_trip_and_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let prefs = Preferences::open(path.clone()).unwrap();
    let mut keys = prefs.shortcuts();

    keys.device.vk = 74;
    prefs.save_shortcuts(keys).unwrap();
    let mut conflict = keys;
    conflict.device.mods = 0;
    assert!(prefs.save_shortcuts(conflict).is_err());
    assert_eq!(prefs.shortcuts(), keys);
    assert_eq!(Preferences::open(path).unwrap().shortcuts(), keys);
}

#[test]
fn experiments_require_developer_mode_and_disable_together() {
    use rustinput_core::InputOptions;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let prefs = Preferences::open(path.clone()).unwrap();
    let defaults = prefs.input_options(None).unwrap();
    assert!(!defaults.root_wifi && !defaults.developer && !defaults.quick);
    let both = InputOptions {
        developer: true,
        quick: true,
        root_wifi: true,
        wake: false,
        ..defaults
    };
    prefs.input_options(Some(both)).unwrap();
    let reopened = Preferences::open(path.clone()).unwrap();
    assert_eq!(reopened.input_options(None).unwrap(), both);
    reopened
        .input_options(Some(InputOptions {
            developer: false,
            ..both
        }))
        .unwrap();
    assert_eq!(
        Preferences::open(path)
            .unwrap()
            .input_options(None)
            .unwrap(),
        InputOptions {
            wake: false,
            ..defaults
        }
    );
}

#[test]
fn idle_return_migrates_and_remembers_duration_while_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{"schema":1,"auto_reconnect":false,"wake_screen":false}"#,
    )
    .unwrap();
    let prefs = Preferences::open(path.clone()).unwrap();
    let mut options = prefs.input_options(None).unwrap();
    assert!(options.idle_return && !options.wake);
    assert_eq!(options.idle_seconds, 300);
    options.idle_seconds = 90;
    options.idle_return = false;
    prefs.input_options(Some(options)).unwrap();
    let reopened = Preferences::open(path.clone()).unwrap();
    assert_eq!(reopened.input_options(None).unwrap(), options);
    for seconds in [0, 9, 7201, u32::MAX] {
        let mut invalid = options;
        invalid.idle_seconds = seconds;
        assert!(reopened.input_options(Some(invalid)).is_err());
        assert_eq!(reopened.input_options(None).unwrap(), options);
    }
    options.idle_return = true;
    reopened.input_options(Some(options)).unwrap();
    assert_eq!(
        Preferences::open(path)
            .unwrap()
            .input_options(None)
            .unwrap(),
        options
    );
}
