# Kynk 0.3.7

**Cross-platform keyboard & mouse sharing**

Use your Windows keyboard and mouse on an Android phone or tablet over USB or Wi-Fi. Press **Ctrl + Alt + S** to switch to Android and press it again to return to your PC. Keep the Android screen in view. Kynk sends input without streaming video.

[**Download Kynk 0.3.7 for Windows x64**](https://github.com/xttai/Kynk/releases/download/v0.3.7/Kynk-0.3.7-windows-x64-setup.exe) · [Release notes and checksums](https://github.com/xttai/Kynk/releases/tag/v0.3.7) · [简体中文](README.zh-CN.md)

![Kynk dashboard with a wireless Android connection, the Start control button and clipboard sharing turned off](docs/screenshots/dashboard.png)

[Back to the bilingual overview](README.md)

## Before you install

- **PC** — Windows 11 x64 with the Microsoft Edge WebView2 Runtime.
- **Phone or tablet** — Android 11 or later with debugging enabled and UHID support. Some manufacturers restrict virtual input devices.
- **Connection** — A USB data cable or a trusted Wi-Fi network shared by both devices.

Run the Windows installer and choose a writable folder. The installer includes ADB and the Android server. You do not need to install an Android app. If you are upgrading, exit Kynk from the system tray first.

To check the download, run the following command in the download folder and compare its output with the SHA-256 file on the release page.

```powershell
Get-FileHash .\Kynk-*-windows-x64-setup.exe -Algorithm SHA256
```

## Update from GitHub

Open **About → Check for updates** to look for a newer stable release. Kynk checks only when asked. **Release notes** opens the [GitHub release page](https://github.com/xttai/Kynk/releases/latest).

Choose **Download update**. Kynk checks the file size, the SHA-256 file and the digest when supplied by GitHub. Stop control and clipboard sharing, then select **Exit and install** to launch setup. The installer is unsigned. A checksum cannot verify the publisher's identity. If the check fails, you can download the installer from the release page.

## Connect your first device

### USB

1. On Android, enable **Developer options → USB debugging**. Connect the device with a data cable and unlock it.
2. Approve the debugging prompt only if you trust the PC.
3. Open **Devices** in Kynk and select the authorized device. Choose **Dashboard → Start control**. Wait for the control bar before typing.

### Wi-Fi

1. On Android, open **Developer options → Wireless debugging → Pair device with pairing code**. Leave the dialog open.
2. In Kynk, open **Wireless**. Choose the nearby pairing service or enter the IP address and pairing port. Enter the six-digit code.
3. Return to the main **Wireless debugging** screen on Android. Connect using the address and **connection port** shown there. This port usually differs from the pairing port.
4. Select the wireless entry in **Devices**. If both USB and wireless entries appear, choose the wireless one before unplugging the cable.

Automatic reconnection remembers the last wireless device. Reconnecting does not take control or enable clipboard sharing. You can turn it off under **Settings → General**.

## Control and customize

In 0.3.7, Android adds the virtual keyboard and mouse only after you start control with the shortcut, dashboard or tray menu and the control bar takes focus. Returning to Windows or losing focus removes the devices. **Dashboard → Mouse and keyboard** shows the last control request source until you quit Kynk. A request may have been cancelled before Android received it.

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

Version 0.3.7 changes the input handshake. Use the full installer to update the Windows executable and `kynk-server.apk` together. Hold a volume or brightness key to repeat. On some devices the brightness keys turn off adaptive brightness.

Upgrading preserves saved shortcuts. If a new default is already in use, Kynk adds a modifier to the new shortcut. Check or change the assigned keys in **Settings → Shortcuts**. To reset just the switch key, set **Switch control** to **Ctrl + Alt + S**, then select **Save shortcuts**.

These Android shortcuts work while the control bar has focus. Kynk installs a temporary Windows keyboard hook for this session and removes it when control ends. Custom bindings take priority. Changing focus away from the control bar returns input to Windows. Some Windows system shortcuts may still run locally.

| Customize keyboard shortcuts | Choose a theme and accent color |
| --- | --- |
| ![Shortcut editor with four configurable bindings](docs/screenshots/shortcuts.png) | ![Appearance settings with system theme and accent colors](docs/screenshots/appearance.png) |

- **Clipboard** — Turn on **Share clipboard** on the dashboard to share newly copied plain text in both directions. Leave it off when copying passwords or verification codes.
- **Language** — Kynk follows the Windows display language on first launch. Chinese variants use Simplified Chinese. Other languages use English. Override this under **Settings → General → Display language**.
- **Tray** — Start at sign-in and close to tray are independent options. Right-click the tray icon to exit completely.
- **Latency** — The dashboard shows the latest heartbeat round trip (RTT) while an input channel is open. A dash means no fresh sample is available. This measures the connection, not screen response time.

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

Use paired wireless debugging on trusted networks. Legacy TCP ADB can be unencrypted. **Devices → Stop ADB** can interrupt other tools using the bundled ADB server. Stop control and clipboard sharing first.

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

[Development guide (Chinese)](docs/development.md) · [Contributing](CONTRIBUTING.md) · [Report an issue](https://github.com/xttai/Kynk/issues)

## License

Kynk is developed by [xuan_ (@xttai)](https://github.com/xttai) and released under the [MIT License](LICENSE). Third-party components retain their own licenses. See the [Gradle notices](docs/Gradle-NOTICE.txt), [Apache 2.0 license](docs/Apache-2.0.txt) and the Platform-Tools notices included with the installer.
