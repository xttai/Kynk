## 0.3.6 平板组合键修订

以下行为取代旧版的键盘 Raw Input 说明。鼠标仍使用 Raw Input。控制条取得前台后临时安装 Windows WH_KEYBOARD_LL 钩子，只在该控制条处于前台时接管键盘。钩子只排队，不执行网络操作，不记录按键日志。结束捕获时卸载并清空队列。真实失焦、断线或切回仍结束控制。安全桌面和系统安全组合键不在支持范围内。

用户配置的切换键和导航键优先。Win + D 默认映射到 Android Home，Alt + Tab 作为物理键组合交给 Android，按住 Alt 可继续按 Tab。实测从平板应用返回主页、切回应用后控制条均保持前台，Ctrl + Alt + S 可返回电脑。44 项 Rust 测试通过。版本仍为 0.3.6。

## 0.3.6 开发者模式和无线低延迟

设置 → 常规 → 开发者模式，随后到设置 → 控制 → 实验性选项。默认关闭。关闭开发者模式同时停用快速切换和无线低延迟。旧配置中的快速切换受同样限制。

仅在无线目标的输入捕获已成功进入后，Rust 才为该 transport ID 打开独立的 ADB shell。授权对象是设备上的 ADB Shell，建议只在可信电脑与网络使用。程序不安装模块、不写启动项。平板需要 su、iw、wlan0、flock 和支持 read -t 的 shell。固定脚本随 EXE 编译，仅接受开始、保活和结束信号。用户拒绝授权或工具不可用时不影响常规输入。

查看原始状态，原本关闭则不修改。原本开启时通过接口锁避免重复接管，退出时恢复并读回。每 650 ms 保活，约 3 秒无心跳时设备端尝试恢复。强制杀死设备端 Root 进程、驱动失效、接口消失等情况无法保证恢复。可用 su -c 'iw dev wlan0 get power_save' 核实。仅当原始状态为 on 且恢复失败时，手动执行 su -c 'iw dev wlan0 set power_save on'。

已验证安装版真实切入、返回和设置显隐。独立测试验证无心跳、终止 ADB 客户端子进程、原状态 off。真机专项测试仅针对明确授权的目标，环境变量 KYNK_TEST_ADB 指向 adb.exe，KYNK_TEST_ID 为当前无线 transport ID。分别运行 cargo test -p rustinput-adb --lib power_roundtrip -- --ignored --nocapture 和 power_disconnect（要求初始状态 on）。测试时停止其他设备控制，完成后核实恢复。

## 0.3.5 无线输入与延迟

- 连接层保留单一写入顺序，周期心跳只允许一个在途请求。读取回复分片时继续发送输入，按发出时的序号校验，并沿用 900 ms 截止时间。激活仍需确认。
- 仅在已有积压时合并最多 32 条同按钮、无滚轮、各轴不反向且不溢出的相邻位移。不会为等待合并额外延时。
- 控制台按既有 800 ms 轮询读取选中设备的最近通道 RTT。每 650 ms 探测一次，断开或超过 1.5 s 显示 —。仅连接 ADB 时不主动建立输入通道。
- 真机复测需设置 RI_TEST_TRANSPORT 并确认目标空闲。运行 cargo test -p rustinput-connection wireless_motion -- --ignored --nocapture 会创建虚拟键鼠并在约 15 秒内小幅往返移动，不点击。发送队列容量为 1 以测量消费等待，实际报告频率受 Windows 定时精度影响。
- 单次无线对照每轮 992 条。旧版出队等待 P95 / 最大值为 122 / 5647 µs，新版为 127 / 200 µs。超过 4 ms 的次数由 5 降到 0。新版 23 次心跳中位数 3.463 ms，最大 7.122 ms。此测试未测物理鼠标到屏幕端到端延迟，不能代表高回报率实机表现。

## 0.3.4

切换默认值由 Shortcuts::default 统一提供。首次运行与恢复默认使用 Ctrl + Alt + S，读取配置时保留已保存的绑定。

# Kynk 开发指南

## 0.3.3 中英文切换

入口在「设置 → 常规 → 显示语言」。启动时通过 GetUserDefaultUILanguage 读取当前用户的显示语言。english 为 null 时跟随系统，主语言 ID 4 使用简体中文，其余使用英文。显式 true 和 false 分别固定英文和中文。旧配置缺少该字段时保留中文。写入成功后更新 React 上下文、原生托盘和控制条。前端文案由 en.ts 和 i18n.ts 管理，设备名、序列号、地址及用户输入保持原样。新增诊断文案应同时检查英文映射。安装和卸载向导独立跟随 Windows 显示语言。

本机通过 UI 自动化切换 English、重启、检查五个主页面与四个设置分类，随后恢复简体中文。Rust 测试覆盖偏好持久化及其他设置保留。

## 0.3.3

卸载确认后由维护程序核对托盘进程的实际路径，向当前安装的 Kynk 请求正常退出，等进程关闭后再释放内置 ADB。静默卸载和默认交互卸载保留用户数据。勾选清理只处理当前用户 Local 和 Roaming 下的 dev.kynk.desktop，拒绝重解析点根目录。安装时已移除 RustInput 旧设置自动导入。

运行中实测确认页默认关闭清理，卸载后程序退出、安装目录 消失、settings.json 哈希不变，重装后恢复跟踪。清理分支使用 isolated_cleanup 隔离测试。控制条预览纵坐标从 0 递增至 24 像素。菜单使用系统弹出菜单和自绘菜单项，高对比度回退到系统绘制。界面动画仅作用于 .page，article 保持滚动位置容器身份。

## 0.3.2 ADB 服务和卸载

设备管理中的服务开关以本次进程为限。暂停时取消监控任务，阻止无线恢复与发现，等待预连接清理。通过本地 ADB 连接确认对端进程路径，只在匹配安装目录内的 platform-tools/adb.exe 时向同一连接发送退出请求并等待进程结束。

NSIS 使用临时解压的 kynk-maintenance.exe，在覆盖安装和卸载前执行同样的检查。仅删除安装清单中的文件，遇到占用允许重试。构建请执行 scripts/package.ps1，必须同时生成两个 Windows 可执行文件。

实机回归在 安装目录 完成。停止后 6 秒内置 ADB 为 0，启动后实时跟踪恢复。卸载前内置 ADB 进程为 1，卸载后目录和卸载注册项均消失，配置哈希未变。原路径重装成功。

## 0.3.2 界面动效

动效集中在 apps/windows/ui/src/motion.css。仅当 Windows 允许动画且「设置 → 外观 → 界面动画」开启时应用。选中条随导航与分类移动，控制示意图根据 Rust 返回的控制状态变化。仅在无线发现和配对、连接请求等待期间循环显示进度条。不要将设备轮询结果作为页面动画的 key。

用 Edge 打开 tests/motion.html，分别在普通模式和减少动态效果下检查 PASS。该页面测试 CSS、滑块和导航对齐，不调用 ADB。桌面端另需实测设备切换、主题和高 DPI。

## 0.3.2 图标与品牌

应用和 NSIS 安装、卸载程序使用 apps/windows/icons/kynk.ico。icon.ico 保留同一文件供默认路径使用。托盘从 EXE 的 Tauri 图标资源按系统小图标尺寸加载，使用结束后释放句柄。更新图标时同步这两个文件，检查 16、32、48、64、128、256 像素资源。侧栏仅显示 Kynk 文字。

## 0.3.0 修订版

- ADB 恢复与输入通道分开处理。前者继续按已记录的设备身份恢复，后者按设备、传输 ID 和用户操作计数限制预连接，已建立通道优先复用。中断不再无限重试。新的 ADB 传输 ID 代表另一次设备上线。
- 旧配置首次读取时关闭快速切换。仅整套导航键匹配旧默认时对调 F1/F3。保存后以 experimental_quick_switch 记录用户选择。
- 激活探测只做 ping。控制条取得焦点、Raw Input 就绪后才发送 Wake。切换组合的前导修饰键暂存到普通按键或鼠标按钮触发，避免 Ctrl 和 Alt 单独传到 Android。返回时仅清空输入状态。需要单独按下修饰键触发功能的应用可能受影响。
- 测试设备 B 无线实测，实验模式切入和返回复用 同一 TCP 通道，之后六次采样不变。关闭后转发已清理，ADB 保持在线。通过 cmd power sleep 验证休眠。按需模式一次复测在切入前和返回后均意外亮屏，原因未确认。随后两轮在返回前、返回后两秒和五秒均为 Asleep。
- 界面仍由 Tauri WebView2 渲染。原生 WinUI 3 需要 Windows App SDK 宿主和 UI 线程调度，现有 windows-sys 负责 Win32 边界。本机 dotnet --list-sdks 无结果。迁移时先分离 tauri::State、命令与业务对象，再验证窗口重建、托盘生命周期及原生控件绑定。

## 0.3.0 当前实现（下文旧版本记录仅供追溯）

构建使用 scripts/verify.ps1 和 scripts/package.ps1。Android 只保留 wire 与 server，Windows 包携带 Server，由已授权 ADB 启动，无需安装手机应用。旧版独立应用保留在 dist/backup-0.2.7 的源码包中。

link.rs 仅为选中的在线设备预建输入通道。设置 → 控制可关闭快速切换，改为按需建链。预连接会让虚拟键鼠保持连接，可能影响软键盘显示及耗电。控制前按设置发送 HID System Wake Up 并确认链路响应，不解锁。退出控制时按队列顺序清空按键和鼠标状态。窗口激活最多等待 150 ms，若其他窗口已取得焦点则取消。只在控制条位于前台时捕获。

托盘驻留销毁主 WebView，登录后台启动也按需创建窗口。托盘原生窗口维持消息循环和复制粘贴功能。验收需分别检查关闭后 WebView2 子进程退出、热键往返不会打开主窗口、托盘恢复后设置可读。

本机 测试设备 A 无线 ADB，Ctrl+Alt+S 触发到控制条成为前台，约 5 ms 轮询。0.2.7 两次为 1098、1012 ms。0.3.0 首轮预连接后为 82、30、14、15 ms，首轮手机从 Asleep 变为 Awake。冷建链单独测得约 1043 ms。这些数据不代表按键到手机画面变化的延迟。托盘下 Kynk 与其 WebView2 子进程合计专用字节快照从 274.4 MiB 降到 9.5 MiB，不含 ADB。主窗口打开时仍使用 WebView2。

焦点调整前曾连续三次未检测到前台控制条，原因未完全定位。最终安装包复测前台 70 ms，托盘 77、29、126、15、62 ms，六次返回电脑均成功，托盘期间未创建主窗口。后续需扩大样本。

## 模块边界

- apps/windows 使用 Tauri 2 嵌入 ui/dist。React 通过 protocol_version 和 reconnect 调用 Rust。先执行 npm ci 和 npm run build，再在根目录执行 cargo build --locked --workspace。前端更新后须重建静态资源和 EXE。
- crates/core 保存共享的偏好状态。config 使用 schema 1 的 JSON，同目录临时文件写入、同步再替换。调试版使用 EXE 同级 data/settings.json 和 data/WebView2，要求目录可写。发布版使用 Tauri app_config_dir 下的 settings.json 和系统默认 WebView2 目录。写入失败保留原内存值。损坏或未知版本配置会阻止启动，先备份配置文件再排查。logging 输出 INFO 到标准输出，尚未落盘。
- crates/adb 管理本机 ADB、设备跟踪与 Windows 驱动诊断。device 定义端点与授权状态。core/monitor.rs 负责 Tokio 后台监控与选择管理。connection 提供心跳超时判定。input 仅维护按键集合。clipboard 仅定义默认关闭的发送策略。输入共享会话尚未接入。
- apps/android 使用 Kotlin、Compose Material 3。app 和 server 各自依赖 JVM 模块 wire。server 没有 Launcher，dev.rustinput.server.Server.main 仅支持 --self-check。后续由已授权 shell 启动，不将 app 当作特权进程。
- Android 普通应用读取 [ADB_ENABLED](https://developer.android.com/reference/android/provider/Settings.Global#ADB_ENABLED) 会得到 0。App 的电源来源仅作诊断，真实连接状态以后由授权握手与心跳提供。

## 心跳帧 v1.0

固定 32 字节，大端。偏移 0 为 ASCII RINP，4 为主版本 1，5 为次版本 0，6 为类型 1 Ping 或 2 Pong，7 为零标志。8 与 16 分别为非零 64 位 session 和 seq。24 为四字节零载荷长度。28 为前 28 字节的 CRC32C。Kotlin Long 保留相同位模式。CRC 用于发现损坏，尚未实现认证或会话协商。禁止将该自检协议暴露为联网服务。

tests/vectors/ping.hex 是 Rust 和 Kotlin 共同读取的样本。协议变更需同时更新两端、错误路径测试及样本。Rust TCP 测试使用本机临时回环端口验证分段写入与应答。它不经过 ADB。

## 验证和排障

- 在仓库根目录使用 scripts/verify.ps1。脚本遇到非零退出码即停止。Cargo.lock 与 package-lock.json 纳入版本控制。
- Windows 验证包含 TypeScript 类型检查、Vite、rustfmt、Cargo 工作区构建与测试。-CheckAdb 在常规测试后验证真实 platform-tools、长连接与监控恢复，需要 ANDROID_HOME。若回环端口被沙箱限制，使用允许本机 TCP 的测试环境。
- Android 验证包含两个 Debug APK 和三个模块的 JVM 测试。报告在各模块 build/reports/tests 下。首次下载较慢时可用 gradlew.bat --info 查看具体依赖。Android 真机安装、权限、服务运行和跨端会话需要单独验收。
- 只提交源文件和 Gradle Wrapper。生成缓存、调试产物与本机环境位于忽略目录。每次模块变更后执行相关构建和测试，更新本页与 TODO。


## 2026-12-15 本地验收记录

本机 Windows build 26200，Rust 1.100.1 stable x64 MSVC、Windows SDK 10.0.26100、Node 24.24.0、npm 11.6.2、JDK 17.0.13、Gradle 8.11.1、AGP 8.7.3、Kotlin 2.0.21、Android SDK 34、ADB 1.0.41。专用本机工具位于忽略目录 .tools，未改系统 PATH。本机从仓库根目录使用以下命令复验，其他开发机按 README 安装工具即可。

```powershell
. ./.tools/env.ps1
./scripts/verify.ps1 -CheckAdb -Offline
```

首次构建后离线复验通过。Rust 11 项常规测试和 1 项真实 ADB 客户端版本测试通过。Android 首次成功构建执行 App 1 项、Server 2 项、Wire 1 项 JVM 测试，离线复验命中 Gradle 增量缓存。两个 APK 均经 apksigner 验证 v2 调试签名。Gradle 8 提示存在面向 Gradle 9 的弃用项，升级前需排查。

Windows 默认用户目录启动曾出现系统错误 5 和 WebView2 0x8000FFFF。调试版隔离目录后验证窗口标题 RustInput、消息响应、前端调用 protocol_version 和正常关闭。未确定原目录失败的根本原因，发布版路径未验证。未在设备上安装 APK、执行 shell Server 或测试键鼠共享，未触发远端 CI。


## ADB 设备管理 · 2026-12-15

### 运行方式

1. 优先查找 EXE 同级 platform-tools/adb.exe，然后读取配置目录 adb-path.txt 的绝对路径，再依次查找 ANDROID_HOME、ANDROID_SDK_ROOT、LocalAppData/Android/Sdk 与 PATH。显式配置错误会显示提示。当前调试构建已在 target/debug/data 写入本机 SDK 路径，该文件不进 Git，清理 target 后需重新配置或设置 ANDROID_HOME。未随包再分发 SDK。
2. Rust 运行 adb version 与 devices -l，官方客户端按需启动服务。只使用本机默认 5037，禁用子进程对远端 ADB 地址与默认目标环境变量的继承。命令超时 6 秒，超时取消子进程，不调用 kill-server。Windows PnP 模块在启动、重新检测、列表变化和重建监控时只读取在场 USB 接口的错误码，不安装或修改驱动。
3. host:track-devices-l 使用回环 TCP 和四位十六进制帧长。读取初始列表后等候变化。跟踪握手不可用时，每 3 秒查询一次列表，约 15 秒后重试跟踪。服务失败清空不可用目标，5 秒后重试。UI 每 800 ms 从 Rust 读取内存快照，刷新不会逐次调用 ADB。IPC 为 adb_status、adb_refresh、adb_select。
4. 仅对在线端点读取厂商、型号、Android release 和 SDK。使用 -t transport_id 定向，无 ID 时使用 -s serial。USB 依据 usb: 标记、get-devpath 或唯一 -d get-serialno 的匹配结果确认。无法确认时显示链路待确认。已存在的网络端点可列出，暂不负责无线配对。相同手机经不同链路连接会显示多行，后续按 App 身份归并。
5. 端点身份为传输 ID 与序列号。状态变更时丢弃旧批次属性任务，移除、离线或授权失效会清除选择。服务异常不会累计为物理拔线。UI 中断开计数指从 ADB 列表移除的端点数。取消选择不影响其他客户端。ADB 授权不等于应用层许可。
6. 设备管理器 Code 10 表示该接口无法启动。先确认数据线、端口和 USB 调试状态，再核对设备型号对应的 OEM 驱动。不能单凭这一错误判断哪台手机已连接。参考 [Microsoft Code 10](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/cm-prob-failed-start) 与 [Android OEM 驱动指南](https://developer.android.com/studio/run/oem-usb)。

### 验收记录

- 双端离线验证通过。Rust 16 项默认测试与 2 项真实 ADB 集成测试通过。后者验证命令行和跟踪流列表一致、错误路径修正后恢复跟踪及 PnP 读取。Android Gradle 84 项任务命中增量缓存。Windows EXE 窗口响应、协议 IPC 及 tracking 日志已确认。
- 真实 ADB 37.0.3 返回 0 个端点。Windows 报告 Xiaomi 厂商的 Android ADB Interface 启动失败，程序通过 SetupAPI 同样读到 Code 10。未改动驱动。下列独立 USB 硬件测试已执行并失败，原因是没有检测到已授权 USB 端点。未使用模拟设备。

```powershell
. ./.tools/env.ps1
./scripts/verify.ps1 -Offline -CheckAdb
cargo test --locked --offline -p rustinput-adb --test usb -- --ignored
```

后续真机复测需确认首次授权前后状态变化、双机选择、拔出选中设备后清空目标、重新插入后不自动选中。稳定连接时执行自动化测试，避免两次取样间插拔。

### USB 真机复验与误报修复

2026-12-15 后续接入 Android Device，USB 已授权，Android 17 / API 37。此前的 Code 10 属于同名 ROOT 节点，手机 USB 节点为 CM_PROB_NONE。SetupAPI 现使用 USB 枚举器过滤，系统级提示与每台设备的状态分开显示。不修改驱动。

Windows 离线验证 18 项测试通过，额外 authorized_usb 测试通过。真实监控返回 tracking、1 个端点、0 个 USB 诊断问题。选择及取消选择通过。更新后窗口响应正常，前端 IPC 与后台跟踪启动成功。

## USB 前台输入控制 0.1 · 2026-12-15

桌面控制台使用 Windows 系统字体、Fluent 图标与系统明暗主题。主入口 start_usb 验证当前在线 USB 端点和 transport_id。USB 单流阶段不依赖手机 App，独立手机授权和管理流待开发。全量构建或 Android 构建负责将 Server APK 放在调试版 EXE 旁边。Windows 单端构建不会更新该文件。

- crates/adb/tunnel 通过随机名称将 Server 放入 /data/local/tmp，以非交互式 ADB shell 启动 app_process，标准输入传入随机令牌。使用 tcp:0 到 localabstract 的临时转发，Android 校验本地对端 UID 和令牌。此机制用于本机 USB 开发，不能替代正式的应用身份验证和加密。正常停止时移除本次转发和临时文件。突然拔线或进程被强杀时清理可能不完整。
- crates/connection 使用 TCP_NODELAY、128 条有界报告队列和 400 ms 心跳。协议延用 RINP 大端头，CRC32C 覆盖头部前 28 字节和载荷。类型 3 为 7 字节鼠标报告，按键位图、两个小端有符号 16 位相对轴、两个 8 位滚轮。类型 4 为标准 8 字节键盘报告，含六键槽。类型 5 无载荷并结束会话。Pong 回显 Ping 序号。Android 看门狗在运行期约 2 秒无有效消息时终止进程。
- crates/input 仅处理前台专用窗口的 Raw Input。合并目标 1 ms，键鼠状态变化前刷新。Esc、Ctrl + Alt + 空格、失焦及通道关闭会退出。当前没有桌面全局热键、后台捕获、Windows IME 组合文字或全局系统快捷键独占。控制期间光标限制在控制窗口，正常退出恢复原位置。
- 全量验证脚本通过 20 项 Rust 测试和 Android 三模块 Gradle 验证，4 项 JVM 测试结果正常。另行运行真实 USB probe，Android 17 的 dumpsys input 同时列出 RustInput Mouse 和 RustInput Keyboard。发送 +12 和 -12 横向位移报告，未发送点击和文字。测试结束检查未发现本项目转发、临时文件和虚拟设备。当前结果不能证明屏幕实际位移或 Windows 全链路交互体验。
- 真机移动验收需用户明确允许，先确认当前 transport_id，设置 RI_TEST_TRANSPORT 后运行 cargo test -p rustinput-connection probe -- --ignored --nocapture。该测试会创建键鼠和移动鼠标，不纳入常规 CI。

## 无线 ADB、托盘与可配置快捷键

- crates/adb/src/wireless.rs 调用官方 adb mdns services、pair、connect 和针对单个端点的 disconnect。配对码经标准输入发送，使用后清空，不写配置和日志。mDNS 服务只用于展示，不发起自动连接。优先使用无线调试 TLS。传统 ADB 传输不提供产品级加密。
- apps/windows/src/control.rs 为 UI、托盘和全局快捷键共用的控制入口。仅在线且具有传输 ID 的 USB 和无线端点可用。既有 usb::run 名称保留，底层定向 ADB 转发可复用。仅一个可选端点时允许直接启动，多端点须先选择。托盘控制不改变主窗口可见性。关闭窗口会取消控制。退出菜单等待活动会话清理。
- Windows RegisterHotKey 使用专用消息线程及 MOD_NOREPEAT，默认 Ctrl + Alt + F9。切换配置时先注册新组合，再写入配置并释放旧注册，冲突时保留旧组合。Esc 是控制窗口内的默认返回键，按 Raw Input 虚拟键与左右修饰键归一化匹配。返回键不在系统全局注册，部分系统组合仍可能被 Windows 拦截。旧 schema 1 配置缺少 shortcuts 时自动使用默认值。
- 本机 Ctrl + Alt + Space 已被占用，改用 Ctrl + Alt + F9，最终窗口未报告注册冲突。验证关闭主窗口后进程存活、窗口隐藏并可恢复。25 项 Rust 常规及 ADB 测试通过，Android Gradle 增量验证通过。另行运行无线专项测试，通过测试端点验证设备身份、心跳、虚拟键鼠创建及释放，全程未发送键鼠输入。正式界面的 mDNS 发现、连接、已授权状态和断开操作均已在真机验证。
- 真机专项测试需明确指定本人授权的 RI_WIRELESS 和 RI_SERIAL，再运行 cargo test -p rustinput-connection wireless_session -- --ignored --nocapture。该测试会启动临时 Server，结束时断开本次新建连接。六位码首次配对、托盘菜单真实点击、跨应用热键与无线连续输入仍需单独验收。

## 单键往返与控制条更新

此节取代前面的双快捷键说明。只使用 shortcuts.device。旧版 computer 字段在反序列化时忽略，下一次保存删除。全局热键在空闲时启动，活动时请求停止；Raw Input 识别同一组合并终止当前采集，避免将主键传给手机。全局切换键只有一项，首次默认 Ctrl + Alt + F9。失焦仍可释放。

原生控制条使用按需 GDI 绘制、DWM 圆角和显示器工作区定位，显示设备名和实际快捷键。运行 cargo test -p rustinput-input overlay::preview -- --ignored 可仅预览约 3 秒，预览不注册输入、不移动鼠标。实际控制仍需在已授权设备上手动验收。

Win32 独立通知窗口负责图标、Explorer 重启时重新注册、左键恢复与右键菜单。关闭窗口前确认 Shell 已接受图标更新，再从任务栏隐藏。若 Shell 拒绝则保留任务栏入口。低完整性测试实例实测 Windows 返回错误 5，不能将窗口已隐藏当成通知图标已注册。请从常规用户桌面启动。Windows 离线验证含 25 项 Rust 测试，另行通过控制条预览。

### 2026-12-16 桌面安装复验

项目目录下的调试 EXE 继承了低完整性标签。从资源管理器直接运行该副本也会出现 Shell 通知图标注册失败。未改变工作区权限。将 GUI EXE、rustinput-server.apk 和 data 中的 settings.json、adb-path.txt 部署至当前用户的 %LOCALAPPDATA%\Programs\RustInput 后运行。后续更新注意保留安装目录下的 data 配置。当前调试程序也使用 Windows GUI 子系统，不再附带控制台。

双端离线验证通过，25 项 Rust 测试通过，Android Gradle 84 项任务命中增量缓存。Shell_NotifyIconGetRect 返回成功。关闭主窗口后 Windows 隐藏图标面板中查到 RustInput · 键鼠共享，实际调用图标后主窗口恢复，控制台显示唯一的 Ctrl + Alt + S，重新关闭后留在托盘。未在此轮接管用户的物理键鼠。

## 0.2.0 · xuan_

仅控制条持有前台时接收键鼠 Raw Input。两类设备同时注册 RIDEV_NOLEGACY，过滤传统键盘消息，失焦结束。释放时仅在控制条仍处于前台时尝试还原原窗口。连接期间仍是本机输入，不能保证屏蔽系统保留快捷键或其他应用的后台输入监听。

全局 device 双向切换。back、home、recent 仅在会话内匹配，默认 F1、F2、F3。旧配置若全局键占用其中一个，迁移时对应导航键加 Ctrl。主键按下后维持路由至松开，修饰键仍按物理状态发送。

v1 新增类型 6，单字节 1、2、3 对应 Android 4、3、187。仅低频导航使用设备端 cmd input keyevent，最多等待 600 ms，失败终止会话。普通键鼠走 UHID。部分 ROM 可能限制 shell 输入。需配套部署 Server。

真机测试需明确允许改变页面，选择 adb devices -l 中的 transport_id 作为 RI_TEST_TRANSPORT 后运行 cargo test -p rustinput-connection navigation_session -- --ignored --nocapture。测试发送主页、多任务、返回，核对窗口信息是否存在。桌面和最近任务可能共用 Launcher，仍需目视确认。

## 0.2.1

替代 0.2.0 的 cmd input 路径。测试设备 B 上 shell 返回 INJECT_EVENTS 权限错误，原 check 使服务退出。保留类型 6 和原动作编号，单独创建 Consumer Control 设备，按位发送 0x224、0x223、0x29F，随后发送零报告。导航 I/O 异常与普通键鼠分离。系统键位表 Generic.kl 将 0x0c029F 映射到 RECENT_APPS。该机上 0x1A2 未打开最近任务。

仅在已授权的小米桌面测试时额外设置 RI_CHECK_RECENTS=1。navigation_session 分别断言 workspace、clearAnimView、workspace。其他启动器请省略该环境变量。Windows 11 使用 DWM 标题栏背景和文本属性，WebView 使用同一明暗状态及 CSS 变量。主题和强调色存于 localStorage。

## 0.2.5

复制粘贴使用独立的 ADB forward、随机令牌和临时 Server。认证后 R 表示原有 RINP 帧，C 加版本字节 1 表示文本通道。服务端返回 1，随后以大端 i32 表示 UTF-8 字节数。客户端 0 轮询、正数写入、-1 关闭。响应为 0 或新文本长度及内容。上限 262144 字节。无自动粘贴或持久化文本。

Windows 只在序列号变化时尝试读取 Unicode 文本，成功关闭写入句柄后记录序号。Android shell 进程按 ClipDescription 时间戳检测变化，只在新复制时读取一项文本。接口依赖系统 IClipboard，当前面向主用户。旧系统、工作资料和厂商权限限制需逐机验证。双方同时更新时本轮优先处理电脑新复制的文字，收到回复前若本地序号有变化则放弃覆盖。轮询间隔 300 ms，快速连续复制只保证处理最新一项。连接清理独立于键鼠。

测试会覆盖两端当前复制内容。明确同意后指定 RI_COPY_TRANSPORT 为目标 adb transport_id，运行 cargo test -p rustinput-clipboard --test copy -- --ignored。第二条真机通道作为 Android 读写端，核对双向文字和无回传。不得用生产隐私数据进行测试。

close_to_tray 按 schema 1 兼容旧配置，缺省为 true。Windows 强调色每 3 秒重新读取，仅跟随开启时工作。旧版自动保存了默认蓝色，首次升级把该值迁移为橙色，其他自定义颜色保留。

## 0.2.6

last_wireless 缺省为空，存储设备序列号、型号、最近地址、服务实例和连接类型，不记录配对码。restore.rs 独立于 ADB tracker，检测断线并按 2、4、8、16、30 秒封顶退避。匹配同类型设备服务并排除配对服务，无法发现时使用上次地址。选择前验证 ro.serialno 和 transport_id，保留现有人工选择。关闭重连后不发起新尝试。无线调试已授权状态仍由 ADB 管理。

托盘图标由独立窗口注册，响应 TaskbarCreated，注册失败时通过计时器重试。关闭时在工作线程有界检查注册结果并在主线程隐藏，恢复操作使旧隐藏请求失效。通知区域不可用时保留可操作窗口。

测试设备 B 在传统 TCP 连接 上实测。关闭后 IsWindowVisible 和 IsIconic 均为 false，Shell_NotifyIconGetRect 返回成功，托盘回调可恢复。外部定向断开后自动复连，关闭开关后未复连，开启后复连。进程完全退出并断开设备，再启动自动恢复并选中目标。第二台设备的 transport_id 保持不变。

### 0.2.6 退出修复

关闭窗口时，仅在已启用托盘驻留且 Windows 确认图标注册时隐藏窗口。注册重试失败转为退出。侧栏和托盘退出共用 quit_app，幂等设置退出状态，后台线程最多等待 4 秒清理键鼠及文本通道，托盘清理消息最多等待 500 ms，再请求 Tauri 退出。原工作区低完整性路径实测托盘注册失败时，点 × 能结束进程。

### 0.2.6 驻留修正（取代前一节的关闭策略）

删除侧栏退出入口。驻留开启时，先按 HWND 和图标 ID 查询 Shell_NotifyIconGetRect，已注册则直接隐藏；缺失时重新注册并重试。无法注册时让用户决定是否退出。驻留关闭仍按原方式退出。当前调试版和安装版数据目录各自独立。工作区继承低完整性标签，重新生成调试 EXE 可能重新继承低完整性并导致 Windows 通知区域拒绝注册。日常使用推荐当前用户安装目录。

两份 EXE 分别验证两次关闭与恢复。每次关闭进程存活，窗口既不可见也未最小化，Shell_NotifyIconGetRect 返回 0，发送托盘左键回调后窗口恢复。

## Kynk 0.2.7 · Windows x64

Windows 产品、安装程序、托盘、控制条、应用名称和 HID 名称使用 Kynk。保留内部 Rust 库与 Android 类路径，兼容原有 app_process 入口。版本来源为 Cargo workspace、Tauri、npm 和 Android Gradle 配置。发行程序使用 dev.kynk.desktop 配置目录。调试程序仍在可执行文件旁独立存储配置。

在 Windows x64 使用 NSIS 3.11 Unicode，运行 scripts/package.ps1 -MakeNsis 指定 makensis.exe。需要 ANDROID_HOME 或 ANDROID_SDK_ROOT。离线构建还需要提前缓存 Android Release lint 依赖。脚本先验证前端、Rust 和 Android 模块，生成 Windows Release、Server Release，再从本地 platform-tools 取 ADB、DLL 和 NOTICE，输出 dist 下的安装包及 SHA-256。Server 是 DEX 容器，不作为独立 APK 分发安装。开发用 Android 诊断应用与安装包分开构建。

安装程序使用当前用户权限。卸载项和快捷方式以 Kynk 命名。卸载保留用户配置。首次安装仅在新配置不存在时从旧用户安装目录复制 settings.json，不覆盖已有配置。卸载或升级前需退出托盘程序。安装包未签名，公开发布前需检查分发许可、签名和干净环境兼容性。对继承低完整性标签的工作区，请将安装包复制到普通用户下载目录并校验后运行。

### 登录启动

设置页读取当前用户的 Windows 登录启动项。开关仅管理 Kynk 自身带引号的完整程序路径和 --autostart 参数，避免覆盖其他路径的同名项。卸载时只清理与安装路径相符的记录。系统设置中独立禁用启动项仍由 Windows 管理。

登录启动时创建隐藏主窗口，检查托盘就绪，若 Explorer 长时间无法注册图标则显示窗口。已存在托盘窗口时，手动启动唤回已有窗口，登录启动不会重复显示。关闭到托盘选项与登录启动互相独立。
