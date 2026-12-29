# Kynk 0.4.1

Control Android from a Windows PC or another Android device. [Stream audio](#audio-forwarding) between Windows and Android in either direction.

[**Windows 11 x64 installer**](https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-windows-x64-setup.exe) · [**Android 11+ APK**](https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-android.apk) · [Release notes and checksums](https://github.com/xttai/Kynk/releases/tag/v0.4.1) · [简体中文](README.zh-CN.md)

Connect over USB or Wi-Fi. Press **Ctrl + Alt + S** to switch your keyboard and mouse between Windows and Android. Keep the Android screen in view. The Windows app sends input without streaming video.

![Kynk Keyboard & mouse page with a sample wireless Android connection, the Start control button and clipboard sharing turned off](docs/screenshots/dashboard.png)

[Back to the bilingual overview](README.md)

## Android to Android

Both devices need Android 11 or later. Install the APK on the controlling phone or tablet only. Use the live screen to control the other device without a computer or root access.

1. Use a shared trusted network. Open **Getting started** in Kynk and enable wireless debugging on the target. If this host is already paired, skip to step 2. Otherwise, choose **Pair device with pairing code** on the target and **Pair** in Kynk. Enter the address, pairing port and six-digit code from the dialog.
2. Choose **Connect a paired device**. Use the IP and **connection port** on the main Wireless debugging screen. Enter them manually if discovery fails. Next time, choose **Reconnect**. If discovery misses a changed port, update the address manually. Settings lets you forget the last connection without revoking the pairing.
3. For USB, use an OTG-capable host and a data cable. Enable USB debugging on the target, choose **Connect** under Available devices and approve both prompts.
4. Choose **Start control** under Devices. Tap, long-press, swipe or pinch directly on the live screen. To type, tap the keyboard displayed by the target. The floating bar sends Back, Home and Recents to the target. Tap **Stop** or use Back on the host to finish.
5. If the screen is visible but touch is blocked, check debugging permissions on the target. Some Xiaomi devices require **USB debugging (Security Settings)** and a restart. This allows authorized debugging hosts to simulate input. Use it only in a trusted environment.

Open **Video quality** on the dashboard for Smooth, Balanced and HD presets or adjust the longest edge, frame rate limit and bitrate individually. Changes are saved on the host for the next session. Try Smooth to reduce lag or heat. Actual resolution and frame rate depend on the devices and network.

Open **Settings → Sound and screen** to set preferences for the next session.

- **Play audio on this device** is on by default. Switch it off to leave playback on the target. Some devices or apps may restrict forwarding. Unlock Android 11 targets before starting.
- **Control with screen off** is off by default. Enabling it turns off the target display after video starts. You can also use **Screen off / Keep control** in the toolbar. Video and touch continue. Tap **Restore screen** or stop control to request that the display turn back on.
- **Lock remote device after control** is on by default. Once video has appeared, ending control sends a sleep request to the connected target. Its lock delay still applies. A failed connection or PC audio playback alone does not trigger this option.
- If the target sleeps or locks, **Wake screen** wakes the display. Unlock the device as usual.

Control stays active when you switch apps with Kynk visible in a floating or split-screen window. Hiding Kynk stops control.

**Settings → Devices and connections → Turn off wireless debugging on exit** is off by default. When enabled, pressing Back on the dashboard or choosing **Quit Kynk** in Settings requests that the selected connected wireless device turn off wireless debugging. Other wireless debugging connections will also close. Enable it manually next time. Stopping control, switching apps and USB connections do not trigger this option. Check the target if the app was killed, the connection dropped or the system refused the request.

The controller keeps its pairing identity in private app storage. Revoke pairing on the target when needed. Clipboard sync and automatic wireless reconnection are currently unavailable on Android.

Use PowerShell 7.3+, Node.js 22.12+, JDK 17, Android platform 37.0 and Build Tools 36.0.0. Set `ANDROID_HOME` and point `JAVA25_HOME` to Java 25 for controller JVM tests. Run `./scripts/build-controller.ps1` from the repository root to produce a debug APK and SHA-256 file under `dist`. The script downloads and verifies the [scrcpy 4.0 server](https://github.com/Genymobile/scrcpy/releases/tag/v4.0) and its license. Add `-Offline` after caching dependencies.

## Before you install

- **PC** — Windows 11 x64 with the Microsoft Edge WebView2 Runtime.
- **Phone or tablet** — Android 11 or later with debugging enabled and UHID support. Some manufacturers restrict virtual input devices.
- **Connection** — A USB data cable or a trusted Wi-Fi network shared by both devices.

Run the Windows installer and choose a writable folder. The installer includes ADB and the Android server. Keyboard and mouse control works without the APK. If you are upgrading, exit Kynk from the system tray first.

To check the download, run the following command in the download folder and compare its output with the SHA-256 file on the release page.

```powershell
Get-FileHash .\Kynk-*-windows-x64-setup.exe -Algorithm SHA256
```

## Update from GitHub

**Android**　If you use the 0.4.0 release, download the new APK from [GitHub Releases](https://github.com/xttai/Kynk/releases/latest) and install it over the existing app. Debug and release builds use different signing certificates and cannot replace each other.

Starting with 0.4.1, open **Settings → About → Check**. Finish connecting, stop control and audio forwarding, then tap **Download**. Kynk verifies the file size, SHA-256, package name, version and signing certificate. Tap **Install** and confirm in Android. If asked, allow installs from Kynk, return to the app and tap **Install** again.

**Windows**

Open **About → Check for updates** to look for a newer stable release. Kynk checks only when asked. **Release notes** opens the [GitHub release page](https://github.com/xttai/Kynk/releases/latest).

Choose **Download update**. Kynk checks the file size, the SHA-256 file and the digest when supplied by GitHub. Stop control, audio forwarding and clipboard sharing, then select **Exit and install** to launch setup. The installer is unsigned. A checksum cannot verify the publisher's identity. If the check fails, you can download the installer from the release page.

## Connect your first device

### USB

1. On Android, enable **Developer options → USB debugging**. Connect the device with a data cable and unlock it.
2. Approve the debugging prompt only if you trust the PC.
3. Open **Devices** in Kynk and select the authorized device. Choose **Keyboard & mouse → Start control**. Wait for the control bar before typing.

### Wi-Fi

1. On Android, open **Developer options → Wireless debugging → Pair device with pairing code**. Leave the dialog open.
2. In Kynk, open **Wireless**. Choose the nearby pairing service or enter the IP address and pairing port. Enter the six-digit code.
3. Return to the main **Wireless debugging** screen on Android. Connect using the address and **connection port** shown there. This port usually differs from the pairing port.
4. Select the wireless entry in **Devices**. If both USB and wireless entries appear, choose the wireless one before unplugging the cable.

Automatic reconnection remembers the last wireless device. Reconnecting does not take control or enable clipboard sharing. You can turn it off under **Settings → General**.

## Audio forwarding

Select an authorized Android 11+ device over USB or wireless ADB. Open **Audio forwarding** in the sidebar and choose one direction at a time. Keyboard and mouse control is independent.

**PC → Android**

1. Install the matching Kynk controller APK on the receiving phone or tablet. Tap **Audio → Open Kynk app info** or go to **Settings → Apps → Kynk**.
2. Under **Battery** or **Battery saver**, allow background activity. Select **Unrestricted** if available. If your device clears background apps, lock Kynk in Recents where supported.
3. On Windows, select **PC → Android** and turn on **Play PC audio on Android**. Android starts receiving in the background. If your device blocks automatic startup, tap **Audio → Start listening manually** on Android and retry from Windows within two minutes.
4. **Automatically mute this PC** is on by default. Change it at any time. Kynk remembers the choice on this PC. Once Android acknowledges the stream, Kynk mutes the Windows output used for forwarding. Stopping, disconnecting or turning off the option only reverses Kynk’s own mute. An output that was already muted or that you unmuted and muted again stays muted.
5. Adjust media volume on Android. Press Home to switch apps and keep Kynk in Recents while listening. Stop on either device.

**Android → PC** moves Android playback to the default Windows output. Turn on **Play Android audio on this PC**. This direction works without installing the Android APK. Unlock Android 11 devices first. Some devices and apps restrict forwarding.

Both directions share playback only. Kynk does not use the microphone or save audio. Playback continues when you switch back to Windows or minimize Kynk to the tray. Changing devices, disconnecting or quitting ends the stream. Restart it manually after reconnecting. To listen on Android, repeat step 3.

## Control and customize

In 0.3.7, Android adds the virtual keyboard and mouse only after you start control with the shortcut, Keyboard & mouse page or tray menu and the control bar takes focus. Returning to Windows or losing focus removes the devices. **Keyboard & mouse → Connection details** shows the last control request source until you quit Kynk. A request may have been cancelled before Android received it.

**Settings → Control → Return to PC when idle** is on by default with a five-minute timeout. Choose a preset or select **Custom…** and enter 10 to 7200 whole seconds. Turning the option off preserves your timeout. PC keyboard input, mouse movement, clicks and scrolling restart the timer. Holding a key or dragging keeps the session active. Touching the tablet directly does not reset the timer.

When you switch back or the idle timer expires, you can use your keyboard and mouse on Windows immediately. The control bar slides off the top of the screen. If animations are off in Kynk or Windows, the bar disappears immediately.

| Default shortcut | Action |
| --- | --- |
| Ctrl + Alt + S | Switch between Windows and Android |
| Win + D | Go to the Android home screen |
| Alt + Tab | Switch Android apps |
| F3 | Back |
| F2 | Home |
| F1 | Recent apps |
| F4 | Open Quick Settings. Press again to close. |
| F5 / F6 | Lower / raise volume |
| F7 / F8 | Lower / raise screen brightness |
| F9 | Mute or unmute (0.3.8+) |
| Middle-click | Go to the Android home screen (0.3.8+) |

Use the full installer to update the Windows executable and `kynk-server.apk` together. Hold volume up, volume down or a brightness key to repeat. Mute toggles once per press. To change the mute key, go to **Settings → Shortcuts → Volume**. Middle-click always goes Home. Scrolling works as usual. On some devices the brightness keys turn off adaptive brightness.

Upgrading preserves saved shortcuts. If a new default is already in use, Kynk adds a modifier to the new shortcut. Check or change the assigned keys in **Settings → Shortcuts**. To reset just the switch key, set **Switch control** to **Ctrl + Alt + S**, then select **Save shortcuts**.

These Android shortcuts work while the control bar has focus. Kynk installs a temporary Windows keyboard hook for this session and removes it when control ends. Custom bindings take priority. Changing focus away from the control bar returns input to Windows. Some Windows system shortcuts may still run locally.

| Customize keyboard shortcuts | Choose a theme and accent color |
| --- | --- |
| ![Shortcut editor with four configurable bindings](docs/screenshots/shortcuts.png) | ![Appearance settings with system theme and accent colors](docs/screenshots/appearance.png) |

- **Clipboard** — Turn on **Share clipboard** in **Keyboard & mouse** to share newly copied plain text in both directions. Leave it off when copying passwords or verification codes.
- **Language** — Kynk follows the Windows display language on first launch. Chinese variants use Simplified Chinese. Other languages use English. Override this under **Settings → General → Display language**.
- **Tray** — Start at sign-in and close to tray are independent options. Right-click the tray icon to exit completely.
- **Latency** — **Keyboard & mouse → Connection details** shows the latest heartbeat round trip (RTT) while an input channel is open. A dash means no fresh sample is available. This measures the connection, not screen response time.

### Optional experiments

Enable **Settings → General → Developer mode** to see **Settings → Control → Experiments**. Turning Developer mode off disables both options.

- **Quick switch** keeps the communication channel ready between sessions. The virtual keyboard and mouse disconnect when you return to your PC. The idle connection may use extra power.
- **Low-latency Wi-Fi (Root)** temporarily disables Wi-Fi power saving on compatible rooted Android devices during wireless control. Kynk checks the original state and attempts to restore it when you return or the device stops receiving keepalives for about three seconds. USB and ordinary wireless control do not require root.

Both options default to off. Root access is granted to the Android ADB shell. Use it only on a trusted computer and network. The device must support su, iw, flock and wlan0. If the root process is forcibly killed or the driver fails, check the power setting manually. See the [recovery instructions](docs/development.md).

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No USB device | Try a data cable, check the ADB driver in Device Manager and confirm the prompt on Android. |
| Wireless pairing works but connection fails | Check the connection port again. If discovery is blocked, enter the address manually. |
| A key produces the wrong character | Check the physical keyboard layout and input method on Android. |
| The switch shortcut has no effect | Select an authorized device and check for a shortcut conflict in Settings. |

Use paired wireless debugging on trusted networks. Legacy TCP ADB can be unencrypted. **Devices → Stop ADB** can interrupt other tools using the bundled ADB server. Stop control, audio forwarding and clipboard sharing first.

To uninstall, open **Windows Settings → Apps → Installed apps**. By default Kynk keeps your preferences. Select the data removal option for a fresh start.

## Build from source

Kynk uses Rust, Tauri 2, React and TypeScript on Windows. A Kotlin server runs temporarily through ADB on Android.

Use PowerShell 7 on Windows x64 with Git, stable Rust MSVC and rustfmt, Visual Studio 2022 C++ tools, Windows SDK, WebView2, Node.js 24, npm 11 and NSIS 3. Set JAVA_HOME to JDK 17 and ANDROID_HOME to an Android SDK with Platform 34, Build Tools 34.0.0 and Platform-Tools.

```powershell
git clone https://github.com/xttai/Kynk.git
cd Kynk
./scripts/verify.ps1 -Target Windows
./scripts/verify.ps1 -Target Android
./scripts/package.ps1 -MakeNsis 'C:\Program Files (x86)\NSIS\makensis.exe'
```

The debug executable is in **target/debug** alongside **kynk-server.apk**. The installer and checksum are in **dist**. The first build downloads dependencies. Hardware tests require an authorized device and are excluded from the default test run.

The Windows scripts verify the [scrcpy 4.0 server](https://github.com/Genymobile/scrcpy/releases/tag/v4.0) and its license. For a manual deployment, keep `scrcpy-server-v4.0` and `scrcpy-LICENSE.txt` next to the executable.

[Development guide (Chinese)](docs/development.md) · [Contributing](CONTRIBUTING.md) · [Report an issue](https://github.com/xttai/Kynk/issues)

## License

Kynk is developed by [xuan_ (@xttai)](https://github.com/xttai) and released under the [MIT License](LICENSE). Third-party components retain their own licenses. See the [Gradle notices](docs/Gradle-NOTICE.txt), [Apache 2.0 license](docs/Apache-2.0.txt) and the Platform-Tools notices included with the installer.
