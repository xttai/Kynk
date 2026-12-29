<div align="center">
  <img src="apps/android/controller/src/main/res/drawable-nodpi/kynk.png" width="96" alt="Kynk">
  <h1>Kynk</h1>
  <p><strong>一套键鼠，两块屏幕。耳机也不用来回切。</strong></p>
  <p>Windows 键鼠共享 · 双向音频转发 · 安卓设备间实时触控</p>
  <p>Control Android from Windows or another Android device. Stream audio in either direction.</p>
  <p>
    <a href="https://github.com/xttai/Kynk/releases/tag/v0.4.1"><img alt="Kynk v0.4.1" src="https://img.shields.io/badge/release-v0.4.1-e87518?style=flat-square"></a>
    <img alt="USB and Wi-Fi" src="https://img.shields.io/badge/ADB-USB%20%2F%20Wi--Fi-414141?style=flat-square">
    <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-16835d?style=flat-square"></a>
  </p>
  <p>
    <a href="https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-windows-x64-setup.exe"><img alt="下载 Windows 11 x64 安装包" src="https://img.shields.io/badge/Windows%2011%20x64-Download%20EXE-0969da?style=for-the-badge"></a>
    <a href="https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-android.apk"><img alt="下载 Android 11 及以上版本 APK" src="https://img.shields.io/badge/Android%2011%2B-Download%20APK-16835d?style=for-the-badge&amp;logo=android&amp;logoColor=white"></a>
  </p>
  <p>
    <a href="README.zh-CN.md">中文指南</a> · <a href="README.en.md">English</a> ·
    <a href="https://github.com/xttai/Kynk/releases/tag/v0.4.1">更新日志与校验文件</a> ·
    <a href="https://github.com/xttai/Kynk/issues">反馈问题</a>
  </p>
</div>

**手机来了消息，手不用离开键盘。** 按一次 <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>S</kbd>，用电脑键盘回复，再按一次回到电脑。耳机还连着手机？在 Windows 打开音频转发，就能用同一副耳机听电脑上的视频。

<p align="center">
  <img src="docs/screenshots/kynk-demo.gif" width="780" alt="Kynk 演示：从键鼠转发切换到音频转发，在安卓到电脑和电脑到安卓之间换向">
  <br><sub>Windows 客户端操作演示 · 使用示例设备数据</sub>
</p>

## 📥 我需要安装哪个版本？

| 你想做什么 | 电脑端 | 安卓端 |
| --- | --- | --- |
| 用电脑键鼠操作手机或平板、双向复制文字 | [安装 Windows 版][win] | 免安装 |
| 用电脑音箱或耳机听安卓声音 | [安装 Windows 版][win] | 免安装 |
| 用手机或平板听电脑声音 | [安装 Windows 版][win] | [在接收端安装 APK][apk] |
| 用平板控制手机，或用手机控制另一台安卓设备 | 无需电脑 | [只在主控端安装 APK][apk] |

支持 Windows 11 x64 和 Android 11 及以上版本。常用功能无需 Root。Windows 端需要 WebView2，键鼠控制还需要安卓设备支持虚拟键鼠（UHID）。

## 🖥️ Windows 端

### 一套键鼠，随时切换

- **看着手机操作**。键盘输入、鼠标点击和滚轮直接发到安卓设备，电脑上无需打开投屏窗口。
- **跨设备复制粘贴**。在电脑复制链接，到平板粘贴，也可以反过来。默认关闭，开启后只同步新复制的纯文本。
- **自动交还控制权**。切到其他电脑窗口时立即释放键鼠。默认空闲 5 分钟自动返回，也能自定义时间或关闭。
- **多设备与托盘**。在「设备管理」选择当前目标。收进托盘后仍能用快捷键切换，还可开启无线自动重连。

<details>
<summary><strong>查看默认快捷键</strong></summary>

| 按键 | 操作 |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>S</kbd> | 切到安卓 / 返回电脑 |
| <kbd>F1</kbd> / <kbd>F2</kbd> / <kbd>F3</kbd> | 多任务 / 主页 / 返回 |
| <kbd>F4</kbd> | 展开或收起快捷设置 |
| <kbd>F5</kbd> / <kbd>F6</kbd> | 降低 / 提高音量 |
| <kbd>F7</kbd> / <kbd>F8</kbd> | 降低 / 提高亮度 |
| <kbd>F9</kbd> | 静音 / 恢复声音 |
| 鼠标中键 | 返回安卓主页 |

在「设置 → 快捷键」中修改键盘快捷键。鼠标中键固定回到主页。

</details>

### 🎧 声音往哪传，由你选

在 Windows 的「音频转发」页选择方向，打开播放开关。**无需启动键鼠控制**，切回电脑后仍可继续听。

| 方向 | 使用场景 |
| --- | --- |
| **安卓 → 电脑** | 平板上看视频，通过电脑的音箱或耳机听。Android 11 设备请先解锁。 |
| **电脑 → 安卓** | 耳机已经连着手机，直接从电脑发起转发。手机自动接收，电脑默认静音。 |

「自动静音电脑」可以随时关闭，Kynk 会记住选择。停止转发或断线时，只撤销本次自动静音。两种方向一次选一种，只传播放声音，不采集麦克风。部分应用可能限制音频转发。

> [!TIP]
> **让安卓持续接收电脑声音**<br>
> 打开安卓端「音频 → 打开 Kynk 应用信息」，在「电池」或「省电策略」里允许后台运行，有「无限制」就选中。按主页键切到后台，不要从最近任务划掉 Kynk。离线后播放会停止，重连后在电脑重新开启即可。

## 📱 安卓端

### 用平板的大屏，直接操作手机

主控设备显示另一台安卓设备的实时画面。直接点按、长按、滑动、双指缩放，用悬浮工具栏返回主页或切换应用。两台设备之间直接连接，无需电脑中转。

| 设备与连接 | 接收电脑声音 |
| --- | --- |
| ![安卓平板的设备首页和无线连接入口](docs/screenshots/android-zh.png) | ![安卓端的音频接收和后台运行说明](docs/screenshots/android-audio-zh.png) |

- **画质可调**。流畅、均衡、高清三档可选，也能分别调整分辨率、帧率和码率。
- **小窗与分屏**。控制画面仍可见时，切到其他应用也能继续控制。完全切入后台后停止控制。
- **息屏控制**。可关闭被控端实体屏幕，在主控端继续看画面和操作。
- **结束后锁屏**。默认开启，可在「设置 → 声音与屏幕」关闭。实际锁定时间取决于被控端的系统设置。仅接收电脑声音不会触发锁屏。

## 🚀 第一次连接

| 连接方式 | 操作步骤 |
| --- | --- |
| **USB** | 在被控安卓设备开启「开发者选项 → USB 调试」，用数据线连接并确认授权。用安卓设备作主控时，主控需要支持 USB OTG。 |
| **Wi-Fi** | 两端加入同一可信网络。在被控端开启「无线调试」，用配对码完成配对，再用无线调试首页的**连接端口**连接。配对端口和连接端口通常不同。 |

连接后，在 Windows「键鼠转发」或安卓「设备」页点「开始控制」。只想听声音，直接到 Windows「音频转发」页即可。

<details>
<summary><strong>常见问题与升级说明</strong></summary>

**为什么安卓有画面，但点不动？**<br>
检查被控设备是否允许调试输入。部分小米设备还需要开启「USB 调试（安全设置）」并重启。只向可信设备授权。

**为什么手机没有自动接收电脑声音？**<br>
确认安卓端已安装配套 APK 并允许后台运行。若系统仍限制启动，在安卓「音频」页点「手动开启接收」，两分钟内在电脑重试。

**怎样升级？**<br>
**Windows** 可在「关于 → 检查更新」获取正式版。手动升级时请先从托盘退出旧版，使用完整安装包。Windows 安装包未签名，可在[发布页][release]核对 SHA-256。

**安卓** 从 0.4.0 正式版升级时，请下载并安装[新版 APK][apk]。从 0.4.1 起，可在「设置 → 关于 → 检查更新」获取后续正式版。正式版与调试版的签名不同，不能直接互相覆盖。

</details>

---

[中文使用指南](README.zh-CN.md) · [English guide](README.en.md) · [源码构建](README.zh-CN.md#构建) · [参与贡献](CONTRIBUTING.md) · [MIT 许可证](LICENSE)

由 [xuan_ (@xttai)](https://github.com/xttai) 开发。感谢 [scrcpy](https://github.com/Genymobile/scrcpy) 和 [Kadb](https://github.com/flyfishxu/Kadb)。

如果 Kynk 帮你少切换了一次设备，欢迎点个 ⭐ Star。也欢迎在 [Issues](https://github.com/xttai/Kynk/issues) 分享你希望支持的设备和使用场景。

[win]: https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-windows-x64-setup.exe
[apk]: https://github.com/xttai/Kynk/releases/download/v0.4.1/Kynk-0.4.1-android.apk
[release]: https://github.com/xttai/Kynk/releases/tag/v0.4.1
