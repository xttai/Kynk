# RustInput 技术研究与架构提案 0.1

状态为待确认。以下为源码审阅与工程设计，未编译、未连接设备、未进行性能实测。Windows 11 x64 与 Android 11+ 为建议首批验证范围，USB 向下兼容性另测。

## 1 · 参考实现与取舍

* [InputShare 7a63a08 的启动器](https://github.com/InputShare/InputShare/blob/7a63a08/server/scrcpy_receiver.py) 推送 JAR，使用 shell 下的 app_process 启动 scrcpy 2.7，关闭音视频。[端口设置](https://github.com/InputShare/InputShare/blob/7a63a08/server/__init__.py) 分别转发控制与 reporter。[回调](https://github.com/InputShare/InputShare/blob/7a63a08/input/callbacks.py) 维护修饰键和按键集合，部分发送路径逐次创建异步运行环境并交给线程池。[HID 编码](https://github.com/InputShare/InputShare/blob/7a63a08/scrcpy_client/hid_event.py) 使用大端序，标准键盘报告仅容纳六个普通键。保留纯控制、物理键与状态报告思路。Rust 用单写者排序、显式会话与有界队列替代回调内网络操作。六键以上必须测试，不能静默截断。
* [scrcpy 开发说明](https://github.com/Genymobile/scrcpy/blob/master/doc/develop.md)、[Controller](https://github.com/Genymobile/scrcpy/blob/master/server/src/main/java/com/genymobile/scrcpy/control/Controller.java) 和 [UHID 管理](https://github.com/Genymobile/scrcpy/blob/master/server/src/main/java/com/genymobile/scrcpy/control/UhidManager.java) 展示了控制消息分发、虚拟设备生命周期、剪贴板回写保护与确认。参考分支会变化。先用固定版本上游纯控制模式作真机对照，再构建独立 DEX Server，按需移植并保留许可证与变更说明。上游协议与自有协议不能直接互通。不要让普通 APK 加载 DEX 后就假定拥有 shell 身份。
* 指定 RustyFile 地址匿名 API 返回 404。由[官网](https://rustyfile.io/)定位到 [3f3a54a 主题](https://github.com/zaakirio/RustyFile/blob/3f3a54a/frontend/tailwind.css)、[导航](https://github.com/zaakirio/RustyFile/blob/3f3a54a/frontend/src/components/Sidebar.tsx)和[路由](https://github.com/zaakirio/RustyFile/blob/3f3a54a/frontend/src/App.tsx)。其 [React 前端由 Rust 嵌入分发](https://rustyfile.io/architecture/frontend/)，用懒加载拆页。借鉴主题变量、分组导航、等宽元数据、路由边界。桌面端改用 Tauri IPC 和本地静态资源，避免为管理界面另外开放 HTTP 服务。

## 2 · 模块与信任边界

```mermaid
flowchart LR
  UI[React / WebView2] <-->|命令与状态快照| Core[Rust 会话状态机]
  Tray[托盘 / 热键] --> Core
  Core --> ADB[ADB 设备与隧道]
  ADB -->|授权后启动| S[Android shell Server]
  Core -->|控制权| W[Windows 输入线程]
  W --> Q[合并与顺序编码]
  Q -->|forward 输入流| S
  Core <-->|forward 管理流| S
  Clip[Windows 剪贴板] <--> Core
  S <-->|本机认证通道| App[Compose / 前台服务]
  S --> HID[UHID 键鼠]
  S <--> AC[系统剪贴板适配器]
```

* apps/windows 放 Tauri 2、React + TS、Vite、CSS、托盘和安装资源。仅暴露类型化命令，例如选择设备、配对、停止、修改设置。前端不得执行任意 shell 命令或接收原始按键。窗口关闭与退出分开，退出必须回收会话。
* crates/core 作为唯一控制权仲裁者。device 管理设备快照，adb 封装进程与跟踪，connection 管理隧道和重连，protocol 只处理字节与类型，input 分离 Win32 与纯映射，clipboard 管理来源与冲突，config 和 logging 处理持久化和脱敏。协议与映射不依赖 Tauri。稳定 Rust 2024，windows、Tokio、bytes、Serde、thiserror、tracing、tracing-subscriber。配置用带 schema 版本的 JSON，临时文件写完再原子替换，密钥进入 Windows 系统凭据存储。
* apps/android/app 用 Kotlin、Compose Material 3、ViewModel、协程、DataStore、Keystore。设备页显示电脑指纹、授权期限、ADB 实际通道、心跳、共享方向、权限引导、撤销、版本和更新说明。用户在可见页面启动服务，常驻通知提供停止操作。按 [Android 前台服务类型要求](https://developer.android.com/develop/background-work/services/fgs/service-types) 核实 connectedDevice 前提，单有 ADB 不保证符合条件。前提不满足先限制为前台使用，不能虚报服务类型。
* apps/android/server 单独构建 DEX，shell 启动，负责协议、输入、能力探测、失联释放。android/wire 共享 Kotlin 编解码及测试向量。暂不引入 JNI。App 通过本地 LocalSocket 与 Server 通信，校验对端 UID 和会话挑战，Server 核验安装包 UID 与发布签名。需实测 SELinux 与多用户差异。失败时评估独立 ADB 转发至 App，由桌面中继签名许可。App 退出或许可失效即停止共享。

## 3 · 连接与授权

1. 优先使用受控目录的 platform-tools，其次显式配置路径与 PATH。检查 adb version、server 状态与实际 devices -l 结果，区分二进制缺失、版本冲突、5037 不可用、驱动、unauthorized、offline、无设备。按需 start-server，避免杀掉 Android Studio 共用的服务。随包分发前审查 [SDK 条款](https://developer.android.com/studio/terms)，未明确许可时提供官方安装引导。
2. 使用持续设备跟踪触发 devices -l 刷新，跟踪失败退至低频轮询。USB 插入后等待手机确认调试。在线后按 transport_id 定向查询型号、厂商、系统版本、SDK 和可用名称，缺失回退型号。重新枚举后刷新 ID。USB 的“断开”结束本应用会话，保留系统 ADB。
3. [无线调试](https://developer.android.com/tools/adb) 先输入配对地址和一次性码，通过 adb pair 标准输入提交，随后用 mDNS 或手动输入连接地址执行 adb connect。区分配对端口和连接端口。禁止记录配对码。无线断开仅针对指定地址。已获系统授权的旧式 TCP 端点单独标记风险，不自动开放 5555。
4. Transport 保存 serial、transportId、kind、adbState、endpoint。Device 保存 appKeyId、alias、model、release、sdk、transports。首次握手前按端点展示，授权后按 App 公钥归并。不能凭型号或 IP 合并。USB 优先，活动会话中不抢切。App 重装导致身份变化时重新确认。
5. 校验本地 Server 构件摘要，定向推送、启动，采用每会话随机 socket 名和 adb forward tcp:0 到 localabstract。仅使用回环连接并检查监听范围。首选 forward，Windows 主动连接便于管理多设备。reverse 可供设备主动回连，但需管理 PC 监听与端口归属。直连 TCP 要另做发现、防火墙及加密，首版不开放。两条转发仍共享底层 ADB 带宽。
6. ADB 授权与产品授权分开。首次显示双方指纹和短认证码，由手机确认电脑公钥，可选仅本次或记住。建议采用成熟 TLS 1.3 实现与证书固定，验证 shell 运行时支持和双通道绑定后定案。App 签发绑定会话、临时服务公钥、电脑身份、能力、期限和随机挑战的许可。两路均验证后才接受输入。撤销时关闭通道、销毁虚拟设备、清理本会话转发。产品撤销无法撤销已有系统调试权，需引导用户到开发者选项另行撤销。
7. 状态按发现、等待调试授权、在线、建隧道、待手机许可、就绪、共享、恢复、停止区分。手机以真实握手和心跳判断可达，连接类型由桌面报告，开发者选项开关仅为提示。连接超时初值 5 秒，用户确认独立计时。心跳初值 500 ms，连续三次失联释放，写阻塞与输入积压另设更短保护。重连按 0.5、1、2、4 至 30 秒加抖动，拔线、休眠、ADB 重启均重新枚举。主动停止、拒绝授权或身份变化禁止自动重试。恢复默认回到就绪，控制权留在 PC。

## 4 · 协议 v1 草案

两路长连接。输入流承载有序按键、相对位移、按钮、滚轮、ReleaseAll 与处理进度。管理流承载 Hello、Capabilities、Consent、State、Ping/Pong、Clipboard、Ack、Error、Stop。大端固定头 32 字节，依次为 magic[4]、major u8、minor u8、type u8、flags u8、sessionId u64、seq u64、payloadLen u32、crc32c u32。CRC 覆盖前 28 字节与载荷，仅用于损坏诊断，认证由安全通道承担。

每方向每流从 1 递增。先验头和长度再分配，输入帧上限 4 KiB，管理帧 64 KiB，剪贴板按 16 KiB 分块，总计上限默认 256 KiB。拒绝错误会话、跳号、非法 UTF-8、越界及未知必需类型。主版本不符拒连，次版本协商能力交集。断线后新建会话，不重放输入。管理流 Stop 即刻废止旧控制代次，迟到输入丢弃。

|消息|载荷要点|
|---|---|
|Hello / Ready|版本范围、角色、随机数、设备身份、能力位、最大帧、控制代次|
|Key|代次 u32、HID usagePage 与 usage 各 u16、动作 u8、修饰位 u8|
|Pointer|代次、dx/dy 各 i32、按钮位图 u16、水平和垂直滚动各 i32，120 单位一格|
|ReleaseAll / Ack|代次、原因、已处理序号、后端执行结果|
|Clipboard|来源、变更 ID、基准修订号、分块序号、总长、UTF-8 内容摘要与数据|
|State / Error|后端能力、授权状态、错误码、是否可重试，禁止携带输入内容|

Rust 与 Kotlin 使用相同二进制样本做双向测试，覆盖拆包、粘包、截断、溢出、重连旧帧及撤销竞态。处理确认只表示后端已接收，屏幕响应需要独立测量。

## 5 · 输入、切换和失效保护

* Android 首选 [UHID 键盘](https://github.com/Genymobile/scrcpy/blob/master/doc/keyboard.md) 与 [相对鼠标](https://github.com/Genymobile/scrcpy/blob/master/doc/mouse.md)。启动时分别探测创建、写入、系统识别和销毁，真机确认焦点应用实际响应。内核、SELinux、厂商调试策略均可影响能力。禁止假定普通应用可获 INJECT_EVENTS。失败后按权限探测 shell InputManager，绝对坐标模式另处理屏幕旋转、缩放和多显示器，隐藏 API 按系统版本隔离。无障碍服务仅可选支持用户开启后的手势、全局动作和部分文本框，不能承诺完整物理键盘、悬停或后台剪贴板。AOA 可作为 USB 专项实验，无法覆盖无线。
* Windows 独立消息线程。[Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input) 用于相对运动和设备来源，批量读取需正确处理当前 WM_INPUT 与剩余缓冲。[低级鼠标钩子](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc)和键盘钩子用于共享期间本机抑制，回调仅判断状态与入队。Raw Input 本身不提供全局独占。第一项实测是拦截后原始位移是否连续、是否出现重复与本机泄漏。若不成立，评估全屏捕获窗口和鼠标回中，标明精度损失，达不到要求则阻止发布。钩子超时可能被静默移除。明确排除安全桌面、Ctrl+Alt+Del，测试提升权限窗口与 UIPI，默认不提权。无需常规 SendInput 回放。
* 扫描码含 E0/E1 映射 HID，区分左右修饰、Win、AltGr、功能键、导航、数字区、锁定键与特殊键。按下集合去重，由 Android 处理长按。测试 Pause、PrintScreen、六键以上和组合键释放。物理布局由 Android 设置，中文优先手机 IME。Windows 中文组合文本另设显式输入框，在 compositionend 后通过已许可文本通道粘贴，必要时评估自有 IME。不得把逐键映射宣传为全局中文输入法同步。
* 输入线程按观察顺序生成事件，连续位移累加，按钮、键盘、滚轮、切换前刷新。禁止跨拖拽边界合并。使用预分配有界队列、单写者、TCP_NODELAY，初试 1 ms 聚合，并比较 0.5/2/4 ms。保留速度缩放小数余量，按 HID 描述符范围拆分，水平滚动和侧键独立验证。队列溢出或消费停顿立即终止共享并归零。避免每事件唤醒 UI、创建任务或写日志。DPI 影响屏幕边界，原始计数独立处理。
* 热键优先 RegisterHotKey 加 MOD_NOREPEAT，注册失败保留旧绑定。实测钩子抑制下仍能退出，另设本地紧急退出组合与托盘停止。进入前等待既有按键和按钮松开，切换快捷键本身不转发。右边缘可配置停留与回滞，仅外屏边界且未拖动时触发。UHID 相对移动没有可靠的远端绝对位置，返回先用热键，双向边缘需独立验证光标反馈。
* 切回、换机、锁屏、退出时停止接收新远端输入，发送全零键鼠报告，限时等待确认，恢复本地光标并过滤残余释放事件。紧急退出直接恢复本地。Server 独立看门狗处理 EOF、超时和 App 撤销，清空状态并关闭 UHID。新设备必须从空状态启动。

## 6 · 剪贴板

Windows AddClipboardFormatListener 接收变化，序列号去重，剪贴板忙时有限重试。Android 由 shell 适配器监听及写入，按版本探测读写与监听三项能力。[Android 10 起的后台读取限制](https://developer.android.com/about/versions/10/privacy/changes) 使普通前台服务无法保证全局读取。失败时支持 App 获焦后用户手动发送，界面明确标出可用方向。

默认关闭，按设备和方向授权，仅传纯文本。来源 ID 与短时内容摘要抑制回声，远端写前检查本地版本。桌面串行分配修订号，双方并发修改则暂停覆盖并提示选择。断线清空未提交内容，首次连接不自动发送旧内容。锁屏暂停，敏感标记可识别时跳过，无法可靠识别所有密码。禁存正文、摘要和按键日志。测试中文、emoji、换行、空文本、超限与双端同时复制。

## 7 · 界面系统

固定左栏 216 CSS px、顶部 64、8 px 间距基准、控件高 36、1 px 实线分隔、零圆角。背景 #090909，面板 #141414，次级 #201F1F，悬停 #353534，边界 #2C2C2C，操作 #E45301，焦点 #FFB599，正文 #F2F2F2，非必要元数据 #7A7A7A。主按钮深色字，重要次要信息提高对比度。Space Grotesk 配 Segoe UI 与微软雅黑，数据 JetBrains Mono。统一矩形按钮、表格、状态条、错误提示和焦点环。状态用文字和符号双编码。测 100% 到 250% 缩放、跨屏移动、键盘导航与减少动画。

|页面|主体和动作|
|---|---|
|概览|品牌、运行状态、设置入口。当前设备与连接方式、控制权、唯一主按钮。下方键盘、鼠标、剪贴板、ADB 状态条和最近日志|
|设备|按身份分组的型号、系统、端点、信任、配对、连接、断开与撤销|
|连接|USB 引导、无线配对与连接分步表单、ADB 路径版本、自动连接和重试|
|输入设置|物理布局、IME、鼠标速度、滚动、边缘与后端能力|
|剪贴板|方向、大小限制、隐私、冲突与暂停|
|快捷键|录制、冲突、恢复默认、紧急退出提示|
|外观|密度、字体、动效，独立应用行为区管理开机启动与托盘|
|日志|时间、模块、错误码、过滤及脱敏导出|
|关于|双端版本、协议兼容性、更新说明、许可证|

未授权时主操作改为查看授权步骤。共享时常显退出组合。重连时显示原因与取消。前端只订阅状态变化与低频统计。Android 沿用色彩和层级，遵循 Material 3 触控尺寸。

## 8 · 开发与验收清单

每项都需代码审查、受影响模块编译、单测和集成测试、记录复现环境、更新文档和 TODO。没有真机数据的项保留未验收状态。

- [ ] 确认方案后初始化 Workspace、双端项目、配置日志、协议样本、Windows 与 Android CI。锁定依赖与上游对照版本。
- [ ] ADB 检测 → USB → 无线配对。用真实设备覆盖未授权、离线、双端点、多设备、端口变化和 Server 重启。
- [ ] 双端握手 → App 授权 → shell Server。验证撤销、身份不符、进程回收、锁屏、前台服务资格和双通道断开。
- [ ] 键盘 → 鼠标 → 控制权。先验证 UHID 与 Windows 抑制兼容性，再扩展映射。测试断线时按住 Ctrl、拖动、切机、睡眠恢复和紧急退出。
- [ ] 剪贴板 → 自定义热键 → 自动重连 → 全部页面 → 托盘。验证隐私开关、冲突和不自动夺回控制权。
- [ ] Windows NSIS、签名 APK、Server 校验、升级回滚、依赖许可审查、README、安装说明、开发指南、LICENSE 与 CONTRIBUTING。项目许可待定。
- [ ] 独立性能工具记录真实 125/500/1000/2000/4000/8000 Hz 鼠标，分别测 USB、无线、空闲、拖动、滚动与剪贴板并发。每组预热后测 60 秒三轮，另做 8 小时稳定性测试。记录实际报告率、合并率、位移总量、队列水位、CPU、内存、句柄、RTT、丢失与乱序。以 Windows QPC 记录采集到写入的 p50/p95/p99，Android 单独测接收到提交。跨端不用未校准时钟相减，用高速相机验证动作到屏显。初拟本机排队 p99 ≤ 2 ms、离散事件零丢失、零粘键，均为目标。性能回放仅用于算法回归，不代替实机。
