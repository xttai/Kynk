# Kynk

**一套键鼠，切换电脑和安卓设备。** 用 Windows 电脑的键盘在平板上写笔记，用鼠标在手机上切换应用。按 **Ctrl + Alt + S** 切到安卓，再按一次回到电脑。

**One keyboard and mouse for Windows and Android.** Type notes on your tablet or switch apps on your phone using your PC keyboard and mouse. Press **Ctrl + Alt + S** to control Android and press it again to return to Windows.

[**下载 Windows 安装包 · Download for Windows x64**](https://github.com/xttai/Kynk/releases/download/v0.3.6/Kynk-0.3.6-windows-x64-setup.exe)　·　[发布说明与校验文件 · Release notes & SHA-256](https://github.com/xttai/Kynk/releases/tag/v0.3.6)

[中文使用指南](README.zh-CN.md)　·　[English guide](README.en.md)　·　[安装与连接 · Quick start](#install)　·　[软件截图 · Screenshots](#screenshots)

![Kynk 0.3.6 控制台，已通过 Wi-Fi 连接平板，可点击开始控制。Kynk dashboard with a tablet connected over Wi-Fi.](docs/screenshots/dashboard-zh.png)

操作时请看手机或平板的屏幕。Kynk 只传递键鼠输入和你选择共享的文字，不投屏。<br>
Keep the Android screen in view. Kynk sends keyboard and mouse input, plus text if you enable sharing. It does not mirror the screen.

## 主要特点 · Features

| | 中文 | English |
| --- | --- | --- |
| **USB / Wi-Fi** | 插线自动识别，也可无线配对。下次启动时可自动重连上次的无线设备。 | Detect devices over USB or pair over Wi-Fi. Kynk can reconnect to your last wireless device. |
| **键鼠切换 · Control** | 从多台设备中选择一台，用同一个快捷键切入和返回。主窗口收进托盘后也能切换。 | Choose a device and switch in either direction with one shortcut, even from the system tray. |
| **复制粘贴 · Clipboard** | 电脑复制、平板粘贴，反过来也可以。只分享新复制的纯文本，可随时关闭。 | Copy on one device and paste on the other. Sharing is optional and works with newly copied plain text. |
| **安卓导航 · Navigation** | 用键盘返回、回主页或打开多任务。可自定义导航键和切换键。 | Go back, open Home or view recent apps. Customize the navigation keys and control shortcut. |
| **界面 · Appearance** | 支持简体中文和英文、深浅主题，还能跟随 Windows 强调色。 | Choose English or Simplified Chinese, light or dark mode, and your Windows accent color. |

<a id="install"></a>
## 安装与连接 · Quick start

**系统要求**　Windows 11 x64、Microsoft Edge WebView2 运行时，以及支持调试和虚拟键鼠（UHID）的 Android 11 或更高版本设备。<br>
**Requirements**　Windows 11 x64 with the Microsoft Edge WebView2 Runtime, and Android 11 or later with debugging and virtual keyboard and mouse support (UHID).

### 1. 在电脑上安装 · Install on Windows

1. [下载安装包 · Download the installer](https://github.com/xttai/Kynk/releases/download/v0.3.6/Kynk-0.3.6-windows-x64-setup.exe) — `Kynk-0.3.6-windows-x64-setup.exe`<br>
   从发布页下载时，展开 **Assets**，选择 **setup.exe** 结尾的文件。安装包未签名，建议先[核对 SHA-256](README.zh-CN.md#安装-kynk)。<br>
   On the release page, expand **Assets** and choose the file ending in **setup.exe**. The installer is unsigned. [Check its SHA-256](README.en.md#before-you-install) before running it.
2. 双击安装包，选择安装目录，按提示完成安装，然后从开始菜单打开 **Kynk**。升级前请先右键托盘图标退出旧版。<br>
   Run the installer, choose a folder, finish setup and open **Kynk** from Start. If upgrading, exit the previous version from the tray first.

**只需在电脑上安装。** 安装包已含安卓调试工具 ADB 和配套服务，手机无需安装 App，普通控制无需 Root。<br>
**Install on the PC only.** ADB and the Android server are included. You do not need a phone app or root for normal use.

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

| 默认按键 · Default keys | 操作 | Action |
| --- | --- | --- |
| **Ctrl + Alt + S** | 切到安卓或返回电脑 | Switch between Android and Windows |
| F3 | 返回 | Back |
| F2 / Win + D | 回到主页 | Home |
| F1 | 打开多任务 | Recent apps |
| Alt + Tab | 切换安卓应用 | Switch Android apps |

<a id="screenshots"></a>
## 软件截图 · Screenshots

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
