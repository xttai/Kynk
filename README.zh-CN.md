# Kynk 0.3.4

**Kynk — Cross-platform keyboard & mouse sharing**

Kynk 取自 Keyboard + Link，用于 Windows 与 Android 之间的键鼠共享。

作者 `xuan_` · [MIT 许可证](LICENSE) · [参与贡献](CONTRIBUTING.md)

**Display language** — On first launch Kynk follows the Windows display language. Chinese variants use Simplified Chinese. Other languages use English. Open **设置 (Settings) → 常规 (General) → 显示语言 / Language** and select **English**. Kynk remembers your choice. To switch back, select **简体中文**.

新用户默认跟随 Windows 显示语言。中文系统使用简体中文，其他系统使用英文。可在「设置 → 常规 → 显示语言」选择跟随 Windows、简体中文或 English。主界面、系统托盘菜单与控制条使用相同的语言设置。

[下载 Windows x64 安装包](https://github.com/xttai/Kynk/releases/download/v0.3.4/Kynk-0.3.4-windows-x64-setup.exe) · [English](README.md) · [查看发布说明](https://github.com/xttai/Kynk/releases/tag/v0.3.4)

支持 Windows 11 x64 和 Android 11 及以上版本，手机还需支持 UHID 并允许 ADB 调试。

## 安装 Kynk

在「设备管理」点击「停止 ADB」可暂停本次运行的设备检测和无线重连。请先停止控制并关闭双向复制粘贴。此操作会断开其他工具共用的 Kynk 内置 ADB 会话，其他目录启动的 ADB 不会被关闭。「启动 ADB」或重新打开软件可恢复检测。

覆盖更新前请从托盘退出旧版。0.3.4 卸载时会自动退出当前安装的 Kynk，释放内置 ADB。默认保留用户配置和缓存。勾选「同时删除用户配置和缓存」会清空当前用户的 Kynk 设置和 WebView 数据，不影响系统 ADB 密钥或手机。静默卸载默认保留配置。

在 Windows 11 x64 上运行 `Kynk-0.3.4-windows-x64-setup.exe`。安装到当前用户的 `%LOCALAPPDATA%\Programs\Kynk`，桌面和开始菜单均有快捷方式。需要 Microsoft Edge WebView2 运行时。安装包包含 ADB、配套 DLL、第三方声明及 Android Server，无需另装手机应用。卸载请使用 Windows「设置 → 应用 → 已安装的应用」。

新安装不再自动导入 RustInput 的旧配置。

面向 Windows 11 与 Android 的开源键鼠共享项目。当前版本支持 USB 与无线 ADB 键鼠控制。桌面程序可跟踪 ADB、选择在线端点、显示授权状态和驱动问题，无需安装 Android App。可按需开启双向纯文本复制粘贴。

## 键鼠控制和托盘

在「设置 → 常规 → 启动与托盘」打开「开机自启动」，当前用户下次登录 Windows 时 Kynk 会自动启动到托盘。默认关闭，不需要管理员权限。点击桌面快捷方式可以唤回窗口。自启动和关闭窗口时保留在托盘可以分别设置。若 Windows 在任务管理器中禁用了该启动项，请在系统「启动应用」中检查。

升级会保留已保存的快捷键。如需只修改切换键，在「设置 → 快捷键」中将「切换控制权」设为 Ctrl + Alt + S 并保存。

保持手机解锁，在控制台确认 USB 或无线目标。单台设备自动显示，多台时先在设备管理中选择。点击「开始控制」或使用全局快捷键 Ctrl + Alt + S，等待独立控制窗口出现。再次按同一组合键返回 Windows，也可切换窗口释放控制。系统快捷键可能由本机处理。中文输入依赖手机的实体键盘布局和输入法。

「设置 → 控制」中默认关闭实验性快速切换，默认开启切入时唤醒屏幕。开启快速切换时仅预连一次，输入通道断开后等待手动切入。对已选择的在线设备（含上次无线连接自动恢复的设备），Kynk 会通过已授权 ADB 预先启动 Server 和虚拟实体键鼠。仅在主动切入且控制条拥有焦点时传送输入。首次准备需稍等，后续复用同一连接。切回电脑时释放所有按键。待机连接可能增加耗电、影响手机软键盘显示，关闭快速切换后按需连接。唤醒只尝试点亮屏幕，不解锁，深度睡眠或无线网络断开时可能不可用。

收进托盘时关闭设置界面的 WebView2，Rust 继续负责设备状态、快捷键、控制和已开启的文本同步。打开主窗口时重新加载界面，未保存的表单会清空。

在「设置 → 快捷键」设置唯一的双向切换组合，点击「保存快捷键」。旧配置沿用原切换到设备的组合，原返回键不再生效。恢复默认后也要保存。前台控制条位于光标所在显示器的顶部，显示实际设备和切换组合。若新组合注册失败，旧设置保持不变。

点击窗口关闭按钮会停止控制并隐藏至 Windows 通知区域。通过任务栏右下角 ∧ 找到 Kynk 橙色指针图标。Windows 决定它是显示在折叠区还是直接显示在任务栏通知区。左键托盘图标显示主窗口，右键可显示主窗口、控制设备、返回电脑或退出软件。已选择的端点断开后会清空选择。有多个在线端点时，请先选中目标。单个在线端点可直接使用全局快捷键。

## 无线连接

1. 手机与电脑连接同一可信网络，在 Android 开发者选项开启无线调试。打开桌面端「无线连接」。
2. 首次使用时在手机上选择「使用配对码配对设备」，在电脑点击「重新发现」，选择配对服务或手动填写配对 IP 和端口，输入六位码并配对。已配对可跳过。
3. 在无线调试首页查看连接地址，选择相应服务的「连接」或手动输入 IP:端口。配对端口与连接端口通常不同。若地址变化，请重新发现。
4. 在设备管理确认无线 ADB 已授权并选择目标。USB 和无线可能同时列出同一设备，拔线前请选择无线行。断开连接会影响其他使用该端点的 ADB 工具。
5. 优先使用 Android 的无线调试配对。传统 TCP 端点可能未加密，仅在可信局域网使用。软件不会自动开放手机 TCP 端口或连接发现的陌生设备。

## USB 设备检测

用可传输数据的 USB 线连接手机，开启 USB 调试，只对可信电脑确认调试授权。启动桌面端，打开「设备管理」。USB 由 ADB 自动接入，选择设备后等待输入通道就绪。

若设备列表为空，请先查看驱动提示，检查数据线和 Windows 设备管理器。修正后点击「重新检测」。调试版可将 adb.exe 绝对路径单独写入 EXE 同目录下的 data/adb-path.txt。详细故障排查与真机验收见[开发指南](docs/development.md)。

## 构建

使用 Windows x64、PowerShell 7、Git、Rust stable MSVC 与 rustfmt、Visual Studio 2022 C++ 桌面工具及 Windows SDK、WebView2、Node 24 和 npm 11。Android 需要 JDK 17、SDK Platform 34、Build Tools 34.0.0、platform-tools，配置 JAVA_HOME 和 ANDROID_HOME。首次构建需要访问依赖仓库。

在仓库根目录运行以下命令。

```powershell
./scripts/verify.ps1 -Target Windows -CheckAdb
./scripts/verify.ps1 -Target Android
./scripts/package.ps1 -MakeNsis 'C:\Program Files (x86)\NSIS\makensis.exe'
```

首次请构建两端，Android 构建会将 kynk-server.apk 复制到 target/debug，运行时需与 EXE 放在同一目录。可省略 Target 顺序构建两端。依赖齐备后可加 -Offline。桌面端运行 target/debug/kynk-windows.exe。server 模块是独立 DEX 容器，通过 ADB 临时启动，无需安装到手机。

[架构提案](RustInput-研究与架构.md) · [开发指南](docs/development.md) · [进度](TODO.md)

Kynk 的原创代码采用 [MIT 许可证](LICENSE)。Gradle Wrapper 使用 [Apache 2.0](docs/Apache-2.0.txt)，保留其[第三方声明](docs/Gradle-NOTICE.txt)。各依赖沿用各自许可证。Android SDK Platform-Tools 需自行安装，发布含 ADB 的二进制包前请另行核对分发条款。





控制 Android 时，默认用 F3 返回、F2 回到主页、F1 打开多任务。在「设置 → 快捷键」分别修改并保存，避免与常用按键冲突。启动时等待顶部控制条获取焦点再打字。失焦会停止共享，Windows 系统保留组合仍可能在电脑执行。托盘启动不再显示主窗口，连接失败时请打开主窗口查看提示。部署时一起更新 EXE 和 kynk-server.apk。

### 外观与导航

在「设置 → 外观」选择跟随系统、亮色或暗色，也可选择预设色或自定义强调色。Windows 11 原生标题栏与页面底色同步。外观偏好保存在本机 WebView 数据中。「关于」单独列出作者、版本和协议。

导航改为 UHID 实体键，避免部分小米系统拒绝 shell 按键时结束共享。请同时更新 Windows EXE 和配套 Server。较旧 Android 系统对最近任务实体键的支持可能不同。

### 复制粘贴

打开「无线连接 → 首次连接 Android」查看手机设置步骤。USB 只需开启 USB 调试并在手机上授权。无线调试需先用配对端口配对，再用连接端口连接。

选择一台可信设备，在「控制台」或「设置 → 控制」打开「双向复制粘贴」。等待显示正在同步，再在任一端复制文字，到另一端手动粘贴。切回电脑或隐藏到托盘后仍可用。关闭开关、切换设备、断开连接或退出程序后停止。默认关闭，重启不会自动开启。

只支持新复制的纯文本，单次最多 256 KiB（UTF-8）。不传历史、文件或图片。不记录文本内容。未标记为敏感的密码和验证码也可能同步。传统 TCP ADB 可能未加密，建议使用 USB 或已配对的无线调试。系统自己的剪贴板历史和云同步仍由系统管理。

默认橙色。「设置 → 外观 → 使用 Windows 强调色」跟随个性化设置，并按明暗主题调整对比度。「设置 → 常规 → 启动与托盘」可关闭托盘驻留，关闭后点击 × 退出。

### 无线自动重连

在「无线连接」或「设置 → 常规 → 连接」开启无线自动重连。首次手动连接，或在「设备管理」选择一台已授权的无线设备。Kynk 会在本机记住最后一台无线设备。重启或意外断线时，将尝试恢复连接并核对设备序列号，不自动接管键鼠或开启复制粘贴。手动断开上次设备会暂停本次运行的重连，重新连接、关开重连开关或重启软件即可恢复。关闭开关不会主动断开现有 ADB 连接，也不会禁止 ADB 自身的自动发现。

手机需要保持调试开启，电脑和手机需要处于可互通的可信网络。地址变化时优先通过 mDNS 寻找同一服务。若网络屏蔽发现、设备不再广播或已撤销授权，可能需要重新填写地址或配对。传统 TCP ADB 地址可能未加密，建议使用已配对的无线调试。

打开「设置 → 常规 → 启动与托盘 → 关闭窗口时保留在托盘」后，点击 × 会隐藏主窗口。Windows 决定图标显示在通知区或折叠区。右键托盘图标选择「退出软件」可完全退出。若注册图标失败，软件会重试并询问是否退出。
