# Kynk

**一套键鼠，切换 Windows 和安卓。** 通过 USB 或 Wi-Fi 连接手机或平板，按 **Ctrl + Alt + S** 切到安卓，再按一次回到电脑。手机端无需安装应用，普通控制无需 Root。

**One keyboard and mouse for Windows and Android.** Connect your phone or tablet over USB or Wi-Fi. Press **Ctrl + Alt + S** to switch to Android and press it again to return to Windows. No Android app or root required for normal use.

[**下载 Kynk 0.3.7 · Windows x64**](https://github.com/xttai/Kynk/releases/download/v0.3.7/Kynk-0.3.7-windows-x64-setup.exe)　·　[发布说明与校验文件 · Release notes & SHA-256](https://github.com/xttai/Kynk/releases/tag/v0.3.7)

[中文使用指南](README.zh-CN.md)　·　[English guide](README.en.md)　·　[安装与连接 · Quick start](#install)　·　[软件截图 · Screenshots](#screenshots)

**0.3.7 新功能**　在「关于」页检查 GitHub 更新。空闲 5 分钟自动返回电脑，时长可调。用 F4 开关控制中心，F5–F8 调节音量和亮度。<br>
**New in 0.3.7**　Check for GitHub updates in **About**. Return to Windows after a configurable five-minute idle period. Toggle Quick Settings with F4 and adjust volume and brightness with F5–F8.

![Kynk 0.3.7 控制台，平板已通过 Wi-Fi 连接，键鼠仍在电脑上。Kynk dashboard with a sample tablet connected over Wi-Fi.](docs/screenshots/dashboard-zh.png)

操作时请看手机或平板的屏幕。Kynk 只传递键鼠输入和你选择共享的文字，不投屏。<br>
Keep the Android screen in view. Kynk sends keyboard and mouse input, plus text if you enable sharing. It does not mirror the screen.

## 主要特点 · Features

| | 中文 | English |
| --- | --- | --- |
| **USB / Wi-Fi** | 插线自动识别，也可无线配对。下次启动时可自动重连上次的无线设备。 | Detect devices over USB or pair over Wi-Fi. Kynk can reconnect to your last wireless device. |
| **键鼠切换 · Control** | 从多台设备中选择一台，用同一个快捷键切入和返回。主窗口收进托盘后也能切换。 | Choose a device and switch in either direction with one shortcut, even from the system tray. |
| **复制粘贴 · Clipboard** | 电脑复制、平板粘贴，反过来也可以。只分享新复制的纯文本，可随时关闭。 | Copy on one device and paste on the other. Sharing is optional and works with newly copied plain text. |
| **安卓快捷键 · Android shortcuts** | 用键盘导航、展开或收起控制中心、调节音量和亮度。可在设置中改键。 | Navigate Android, toggle Quick Settings and adjust volume or brightness. Customize the shortcuts in Settings. |
| **界面 · Appearance** | 支持简体中文和英文、深浅主题，还能跟随 Windows 强调色。 | Choose English or Simplified Chinese, light or dark mode, and your Windows accent color. |

<a id="install"></a>
## 安装与连接 · Quick start

**系统要求**　Windows 11 x64、Microsoft Edge WebView2 运行时，以及支持调试和虚拟键鼠（UHID）的 Android 11 或更高版本设备。<br>
**Requirements**　Windows 11 x64 with the Microsoft Edge WebView2 Runtime, and Android 11 or later with debugging and virtual keyboard and mouse support (UHID).

### 1. 在电脑上安装 · Install on Windows

1. [下载已发布的安装包 · Download the latest published installer](https://github.com/xttai/Kynk/releases/latest)<br>
   从发布页下载时，展开 **Assets**，选择 **setup.exe** 结尾的文件。安装包未签名，建议先[核对 SHA-256](README.zh-CN.md#安装-kynk)。<br>
   On the release page, expand **Assets** and choose the file ending in **setup.exe**. The installer is unsigned. [Check its SHA-256](README.en.md#before-you-install) before running it.
2. 双击安装包，选择安装目录，按提示完成安装，然后从开始菜单打开 **Kynk**。升级前请先右键托盘图标退出旧版。<br>
   Run the installer, choose a folder, finish setup and open **Kynk** from Start. If upgrading, exit the previous version from the tray first.

**只需在电脑上安装。** 安装包已含安卓调试工具 ADB 和配套服务，手机无需安装 App，普通控制无需 Root。<br>
**Install on the PC only.** ADB and the Android server are included. You do not need a phone app or root for normal use.

从 0.3.7 起，打开「关于 → 检查更新」即可查看 GitHub 正式版。选择「下载更新」，校验通过后点击「退出并安装」。<br>
Starting with 0.3.7, go to **About → Check for updates** for stable releases on GitHub. Select **Download update**, then **Exit and install** after verification.

<a id="usb"></a>
### 2. 连接设备 · Connect your device

首次使用建议选 USB。若找不到「开发者选项」，进入「设置 → 关于手机 / 平板」，连续点按「版本号」7 次。小米设备通常点按「OS 版本」。<br>
Start with USB. If **Developer options** is hidden, open **Settings → About phone/tablet** and tap **Build number** seven times. On Xiaomi devices, look for **OS version**.

**USB 数据线 · USB cable**

1. 打开「开发者选项 → USB 调试」，解锁设备，用能传输数据的 USB 线连接电脑。<br>
   Enable **Developer options → USB debugging**, unlock the device and connect it using a USB data cable.
2. 在安卓设备上确认调试授权，只允许你信任的电脑。<br>
   Approve the debugging prompt on Android only if you trust the PC.

<details>
<summary><strong>想用 Wi-Fi？展开无线配对步骤 · Prefer Wi-Fi? Show pairing steps</strong></summary>

1. 电脑和安卓设备接入同一可信局域网。在安卓「开发者选项 → 无线调试」中选择「使用配对码配对设备」，保持弹窗打开。<br>
   Use the same trusted network. On Android, open **Developer options → Wireless debugging → Pair device with pairing code**. Keep the dialog open.
2. 在 Kynk「无线连接」中选择附近的配对服务，或填写弹窗中的 IP 和配对端口，输入六位配对码。<br>
   In Kynk **Wireless**, select a nearby pairing service or enter the IP and pairing port from the dialog. Enter the six-digit code.
3. 配对后返回安卓「无线调试」主页，使用该页的 IP 和**连接端口**连接。它通常与配对端口不同。<br>
   Return to the main **Wireless debugging** screen and connect using its IP and **connection port**. This usually differs from the pairing port.

</details>

### 3. 开始控制 · Start control

在「设备管理」选择已授权的设备，回到「控制台」点击「开始控制」。等电脑顶部出现控制条后再打字。切换到其他电脑窗口也会释放控制。<br>
Select the authorized device in **Devices**, then click **Dashboard → Start control**. Wait for the control bar before typing. Switching focus to another Windows app releases control.

从 0.3.7 起，设备上线、无线重连和快速切换待机时，键鼠都留在电脑上。主动切入并取得焦点后，安卓才会接入虚拟键鼠。返回电脑时自动移除。可在控制台的「鼠标与键盘」下查看上次控制请求来自哪里。<br>
In 0.3.7, USB detection, Wi-Fi reconnection and Quick switch leave the keyboard and mouse on your PC. Android adds the virtual devices when you start control and the bar takes focus. Returning to Windows removes them. See **Mouse and keyboard** on the dashboard for the source of the last control request.

默认连续 **5 分钟**没有操作电脑键鼠时自动返回 Windows。可在「设置 → 控制」关闭或更改空闲时长。返回时，原控制条从屏幕顶部滑出。<br>
After **5 minutes** without keyboard or mouse input, Kynk returns control to Windows. Change the timeout or turn it off under **Settings → Control**. When you return, the control bar slides off the top of the screen.

| 默认按键 · Default keys | 操作 | Action |
| --- | --- | --- |
| **Ctrl + Alt + S** | 切到安卓或返回电脑 | Switch between Android and Windows |
| F3 | 返回 | Back |
| F2 / Win + D | 回到主页 | Home |
| F1 | 打开多任务 | Recent apps |
| F4 | 展开控制中心，再按一次收起 | Open Quick Settings. Press again to close. |
| F5 / F6 | 降低 / 提高音量 | Volume down / up |
| F7 / F8 | 降低 / 提高亮度 | Brightness down / up |
| Alt + Tab | 切换安卓应用 | Switch Android apps |

请用完整安装包升级，以便同时更新 Windows 程序和安卓服务。按住音量或亮度键可连续调节。部分设备使用亮度键后会关闭自动亮度。<br>
Use the full installer to update the Windows app and Android server together. Hold a volume or brightness key to repeat. Brightness keys may turn off adaptive brightness on some devices.

<a id="screenshots"></a>
## 软件截图 · Screenshots

截图使用示例设备数据。 · Screenshots use sample device data.

| 控制设置 · Idle return | 关于 · GitHub updates |
| --- | --- |
| ![中文控制设置](docs/screenshots/control-zh.png) | ![中文软件更新](docs/screenshots/about-zh.png) |
| ![English control settings](docs/screenshots/control.png) | ![Check for GitHub updates](docs/screenshots/about.png) |

| 快捷键 · Shortcuts | 外观 · Appearance |
| --- | --- |
| ![中文快捷键设置](docs/screenshots/shortcuts-zh.png) | ![中文外观设置](docs/screenshots/appearance-zh.png) |
| ![English shortcut settings](docs/screenshots/shortcuts.png) | ![English appearance settings](docs/screenshots/appearance.png) |

<details>
<summary>英文控制台 · English dashboard</summary>

![English dashboard with a connected tablet and clipboard sharing off](docs/screenshots/dashboard.png)

</details>

## 帮助与开发 · Help and development

- [中文指南与故障排查](README.zh-CN.md) · [English guide and troubleshooting](README.en.md#troubleshooting)
- [源码构建 · Build from source](README.en.md#build-from-source) · [开发日志 · Development notes](docs/development.md)
- [反馈问题 · Report an issue](https://github.com/xttai/Kynk/issues) · [参与贡献 · Contributing](CONTRIBUTING.md)

## 项目作者 · Author

<a href="https://github.com/xttai"><img src="https://avatars.githubusercontent.com/u/56496851?v=4&amp;s=96" width="48" height="48" align="middle" alt="">　<strong>xuan_</strong> (@xttai)</a>

[所有贡献者 · All contributors](https://github.com/xttai/Kynk/graphs/contributors) · [MIT 许可证 · MIT License](LICENSE)
