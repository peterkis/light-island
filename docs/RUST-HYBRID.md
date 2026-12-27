# Windows 混合架构与业务窗口

[文档索引](README.md) · [词汇表](../GLOSSARY.md) · [架构决策](adr/0001-resident-island-on-demand-windows.md) · [原生岛动效](RUST-ISLAND.md) · [本轮实测](../evidence/rust-hybrid-20261226/README.md)

## 先体验

[本地 main 基线](../evidence/main-baseline-20261227/README.md)沿用第 37 轮的主岛、业务宿主和独立工作台。完整构建的三个程序放在 `dist/desktop/`。若从源码检出，请先按[构建说明](#运行和构建)生成它们。

本轮 Windows x64 独立包为 `dist/samewave-island-hybrid37-windows-x64.zip`。解压到同一目录，双击 `samewave-island.exe`。保留旁边的 `samewave-business.exe`，无需手动启动它。主岛、个人计时、问答与本地样例检索均可脱离工作台使用。只在 Windows 合成环境中演示，请勿输入真实资料。

| 操作 | 效果 |
| --- | --- |
| Ctrl+Alt+Space | 打开原有岛内入口 |
| Ctrl+Alt+Q | 打开 AI 问答，输入“如何拖出计时器”后按 Enter |
| Ctrl+Alt+L | 打开检验报告检索。未连接过来源时试搜“血常规”或“DEMO-1200” |
| 中键点击主岛，或右键点击系统托盘图标 | 从菜单打开同一窗口，查看快捷键冲突、主岛后端和助手状态 |
| ↑ / ↓、Page Up / Page Down | 在检索输入框内移动列表定位，按 Enter 读取。也可点击结果 |
| Ctrl+L | 回到输入框 |
| Esc | 停止当前输出、取消读取或清除详情。没有进行中的操作时关闭窗口 |
| Ctrl+W、标题栏关闭按钮 | 关闭当前业务窗口。主岛及另一窗口继续工作 |

重复唤醒同一工具会把输入焦点带回原窗口，保留草稿和本次进度。关窗后重新打开会得到空白会话。两个业务快捷键和原来的主岛快捷键分别注册。已被其他程序占用的组合会显示“不可用”，其余入口继续使用。新通知不主动抢键盘焦点。要退出整个灵动岛，用托盘菜单退出或在主岛获得焦点后按 Ctrl+Q。

**保温期间没有旧业务窗口。** 关窗会销毁旧 HWND 及其视图、输入框、撤销缓冲和阅读任务。最后一扇业务窗口关闭后，助手可为刚关闭的工具各准备一个新的不可见空白窗口，最多两个。GPUI 在明确唤醒时才把新会话和输入框装入新的绘制目标。兼容版使用没有文字和历史的原生输入、列表及按钮。两条路径都只使用这些资源一次。新的唤醒先于第二项后台准备，助手到期退出时所有空白窗口一起释放。

在本机测试中，[新版测量](../evidence/rust-hybrid-20261226/performance/README.md)与[优化前](../evidence/rust-hybrid-20261226/performance36/README.md)使用同一个主岛文件。保温提高重开速度，也会延长图形设备和运行时占用。希望最后一扇窗口关闭后立即释放助手时，用 `--business-idle-ms=0`。该参数不改变报告的阅读预算。

主岛订阅当前 Windows 会话的锁定和断开事件。收到锁定事件时结束两扇业务窗口及其宿主，解除锁定不会自动重开，个人计时截止点不变。若系统暂时无法注册通知，原有前台和显示状态检查仍然有效。Windows 接口见 [WTSRegisterSessionNotification](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/nf-wtsapi32-wtsregistersessionnotification) 与 [WM_WTSSESSION_CHANGE](https://learn.microsoft.com/en-us/windows/win32/termserv/wm-wtssession-change)。

[液态交互](https://island.nodelane.net/#liquid)沿用第 35 轮的主岛行为。打开番茄钟并收起，拖出紧凑计时器，松手停放。再次抓取并拖近主岛，有液桥时松手归并。减弱动效允许拖放和归并，关闭弹簧、放大和液桥。主岛的右键设置、托盘归位、计时截止点、独立来源窗口和授权清理路径保留。工作台未迁入 Rust 岛，不增加阅后即焚的火焰和烧蚀绘制。

## 数据从哪里来

**AI 问答**显示“本地检索演示”。[回答来源](../business-host/src/assistant.rs)只接收输入问题，从内置使用说明里找相关条目，按片输出。没有联网、模型推理、读取检验数据或诊疗建议。停止输出会丢弃未发片段。提交新问题会结束上一轮，清空或关闭会结束本次会话。`AnswerSource` 约束了替换接口，引入实际模型仍需另外明确网络、权限、数据和取消策略。

**检验报告检索**使用[合成夹具](../shared/lab-fixtures.json)生成 1,200 条本地演示记录。可按编号、标题、项目缩写、日期和机构组合搜索，也可按来源标记筛选。连接后只显示当前获准的来源条目，可搜编号、标题、院区。来源目录为空时保持零条，重新打开或按 Enter 也不会恢复本地样例。切换目录时不混排数据。检索仅在当前允许的摘要中进行，选中后才申请详情。切换查询、切换筛选或选择其他报告会取消前一阅读。报告只读，标记和数值沿用合成来源。没有确认、写回或诊疗操作。

收到过来源会话后断线、重新握手尚未完成、授权受限或捕获保护失败时，旧内容不得作为演示样例恢复。来源报告的身份、版本、权限、连接和新鲜度由主岛判断。打开新读取时重新核验。回复要同时匹配来源会话、请求、目录版本、对象、报告 ID 和当前窗口。主岛收到失效事件会放弃请求、隐藏对应窗口并要求宿主销毁它。迟到结果不会自动重开。独立来源窗口按已打开快照及同版本活动各自的同步时间判断新鲜度。任一方超出 30 分钟时关闭窗口并清除报告，即使主岛已切换到计时器。工作台和预览分别保留自己的生命周期。

只读详情的上限为 60 秒，按单调时钟计算，重复唤醒与保温均不续期。窗口失焦或闲置 8 秒时移除展示的详情行。按 Enter 再次选择同一报告，或点击“继续阅读”才能恢复，计时在遮挡期间继续。报告正文不提供复制到剪贴板的操作。关窗时撤销任务并释放该视图持有的内容。授权目录先启用 Windows 窗口捕获保护再显示。保护只适用于系统支持的采集路径。此处清除指程序中的引用、任务和可见内容，不承诺物理内存擦除、防拍摄或临床可用性。

## 运行和构建

普通 Windows 发行版包含两款应用、三个可执行文件。只体验灵动岛需要前两个。工作台模拟源沿用 `ws://127.0.0.1:17322/events`，仅供本机合成数据。启动 `start-prototype.cmd` 默认同时打开两款应用。仅灵动岛可用 `scripts/start-prototype.ps1 -IslandOnly`。

| 文件 | 角色与默认生命周期 |
| --- | --- |
| `samewave-island.exe` | CPU 常驻。唯一拥有个人状态、当前来源连接、主 HWND、原有来源阅读器、全局快捷键和入口调度 |
| `samewave-business.exe` | 首次主动打开工具时加载，共用一个 GPUI Kit 运行时。最后一扇业务窗口关闭后默认保温 30 秒，主岛退出时一起退出 |
| `samewave-workbench.exe` | 独立的 Tauri / WebView2 模拟工作台，不属于岛的子进程树。可先启动、后启动、单独关闭和重启 |

| 启动参数 | 启动脚本参数 | 范围 |
| --- | --- | --- |
| `--renderer=cpu` | `-Renderer cpu` | 主岛默认 CPU。`auto` 优先硬件且保留同 HWND 回退，`gpu` 强制硬件用于核验 |
| `--business-renderer=auto` | `-BusinessRenderer auto` | 两个业务窗口优先 GPUI Kit，初始化不可用时尝试系统原生控件。`cpu` 直接使用 Win32 兼容窗口 |
| `--business-idle-ms=30000` | `-BusinessIdleMs 30000` | 0 到 300000 毫秒，0 表示最后一扇业务窗口关闭就退出。只影响运行时 |
| `--effects=standard` | 直接传给主岛 | 默认液态拖放。`liquid` 加内缘高光和紧凑阴影，`classic` 用于旧圆环对照 |

变更参数前先退出已有实例。业务窗口的 GPU 选项与主岛独立。助手缺失不影响个人工具，托盘会显示失败原因。修复文件后可再次唤醒。发生不可恢复的图形故障时只重试尚未完成的打开请求，最多一次。已关闭或中断的会话不会自动回放。兼容窗口显示“CPU 兼容模式”，使用系统编辑框、按钮和列表，视觉与 Kit 不同。

构建需要 Windows MSVC、带 `fxc.exe` 的 Windows SDK、Rustup 与 Rust 1.101.0。两个原生目录均固定工具链和 Cargo.lock。首次构建图形依赖较耗内存，脚本默认单任务。已准备依赖时可使用 Cargo 离线模式。

```powershell
npm ci
npm run desktop:build:island
.\scripts\start-prototype.ps1 -IslandOnly
```

`npm run desktop:build` 同时打包工作台。`npm run desktop:dev:island` 先编译助手再运行主岛。`npm run desktop:build:business` 可单独更新助手。历史 WebView2 岛使用 `npm run desktop:build:legacy` 和 `-Legacy`。纯 Cargo 构建见[原生岛指南](RUST-ISLAND.md#构建和操作)。

## 主岛与业务宿主

```mermaid
flowchart LR
  User[快捷键或菜单] --> Island[CPU 常驻岛]
  Island --> Personal[个人计时与岛内动效]
  Source[本机合成来源] <-->|独立连接| Island
  Island <-->|私有管道| Host[按需共享宿主]
  Host --> Ask[AI 问答]
  Host --> Reports[检验报告检索]
  Source <-->|预览连接| Preview[工作台独立预览]
```

| 代码 | 责任 |
| --- | --- |
| [桌面入口](../native-island/src/window/desktop.rs) · [主消息循环](../native-island/src/main.rs) | 逐个注册快捷键，菜单走同一模块路由。通知和业务唤醒分开处理 |
| [调度器](../native-island/src/business.rs) · [进程连接](../native-island/src/business/process.rs) | 单个子进程，合并重复打开请求，启动、回收、失败处理。启动和管道读写在工作线程，主岛不会等待 GPUI 初始化 |
| [内部消息](../shared/business_wire.rs) | 版本、枚举、窗口标识、目录代次和票据。启动器只查相邻助手或本工程的对应开发输出，不通过 PATH 查找 |
| [目录](../native-island/src/state/catalog.rs) · [来源验证](../native-island/src/state/contract.rs) | 复用现有来源契约，不改变主岛正在查看的对象。界面仅拿到展示字段，选择使用受限槽号 |
| [业务宿主](../business-host/src/ui.rs) · [新空白窗口](../business-host/src/ui/standby.rs) · [交互](../business-host/src/ui/pane.rs) | 共享图形应用。首帧安装输入处理，分开管理活动窗口与空白目标，用弱引用取消定时任务。虚拟列表只绘制可见区 |
| [会话](../business-host/src/model.rs) · [检索](../business-host/src/reports.rs) · [软件路径](../business-host/src/software.rs) | 每个视图独占状态、阅读时限和取消。软件控件使用相同的模型 |

Win32 兼容路径使用[无数据列表框](https://learn.microsoft.com/en-us/windows/win32/controls/list-box-styles)。控制器负责合成目录，系统控件只接收条数，通过可见行下标取展示文本。不会在输入每个字符时把所有报告行重复拷进控件。只读详情在失焦、遮挡、失效或结束阅读时移除系统控件中对应的正文行。

[GPUI Kit 1.1.0](https://github.com/longbridge/gpui-kit) 通过 `gpui-pre` 使用 [GPUI](https://github.com/zed-industries/gpui) 0.3.0，启用组件和本地资源。业务程序使用完整应用、窗口、输入法、列表与控件运行时，Windows 后端为 Direct3D 11。主岛沿用原有轻量绘制与可选的 [GPUI D3D11 子包](../native-island/vendor/gpui_renderer_d3d11/README.md)，不链接业务控件框架。上游说明见 [GPUI Kit 文档](https://gpui-kit.com/)。版本以[助手清单](../business-host/Cargo.toml)和[锁文件](../business-host/Cargo.lock)为准。

## 复测

每次实机运行使用新证据目录、隔离的合成端口和空闲交互桌面。先退出自己启动的旧版本。测试脚本只向核实过的自有进程和合成背景发送有限输入。原始记录含 PID、创建时间、哈希、窗口与后端。图形故障注入仅在显式 QA 模式生效。

```powershell
$env:CARGO_BUILD_JOBS = '1'
foreach ($crate in 'native-island','business-host') {
  $manifest = "$crate/Cargo.toml"
  cargo +1.101.0 fmt --manifest-path $manifest --check
  cargo +1.101.0 test --manifest-path $manifest --all-features --locked
  cargo +1.101.0 clippy --manifest-path $manifest --all-targets --all-features --locked -- -D warnings -D clippy::perf
}
npm run check
npm run desktop:build
$dir = 'evidence/hybrid-' + (Get-Date -Format yyyyMMdd-HHmmss)
$island = 'dist/desktop/samewave-island.exe'
$business = 'dist/desktop/samewave-business.exe'
$hash = (Get-FileHash $island).Hash
$helper = (Get-FileHash $business).Hash
uv run scripts/qa-native-rust.py --renderer default --output "$dir/native"
foreach ($suite in 'functional','readers','workbench','faults','expiry','latency','resources') {
  uv run scripts/qa-hybrid.py --island-sha $hash --business-sha $helper --suite $suite --output "$dir/$suite"
  if ($LASTEXITCODE) { throw "Hybrid QA failed for $suite" }
}
```

问答与检索交互、合成来源失效、到期和性能测试可另用 `--backend cpu` 核验兼容窗口。`workbench` 用发行版工作台测试两处阅读和连接归属。`faults` 专用于从硬件启动后注入不可用、丢失和进程中断，并向自有 HWND 注入锁定通知。测试不改变 Windows 会话状态。无 PDH 采样时测快捷键到输入框收到首个中文字符，区分冷启动、保温新窗口、首个同伴窗口和已有窗口复用。资源测量另跑一次，记录整个进程树、CPU 时间、工作集、私有提交和 WDDM 计数。`--smoke` 只用于调试。

下列回归使用本地保存的历史可执行文件、时序及像素，不随普通源码或发行包分发。先保留第 35 轮源文件和 EXE，再更新 `dist/desktop`。只比较四版共有动作。观察器和 QA 二进制不进发行包。

```powershell
$previous = 'evidence/rust-hybrid-20261226/temp/previous/dist/desktop/samewave-island.exe'
$reference = 'evidence/rust-island-alignment-20261213/performance/temp/original/samewave-island.exe'
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --release --locked --example motion_trace
uv run scripts/compare-island-performance.py --reference $reference --baseline-rust $previous --candidate $island --candidate-sha $hash --output "$dir/common" --desktop-motion
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --release --features qa --locked
$qa = 'native-island/target/release/samewave-island.exe'
node scripts/rust-parity/verify-hybrid.mjs $qa "$dir/frames" (Get-FileHash $qa).Hash
```

[原版对照](RUST-ISLAND.md#复现对比)以记录的 React 画面为准。[混合版回归](../scripts/rust-parity/verify-hybrid.mjs)逐一复放第 35 轮两种外观及七条独立轨迹，核验两个后端的完整透明画布、几何和实际渲染路径。与第 35 轮相同的帧仍可能与 WebView2 有差异。离屏核验、桌面观测与跨设备验收各自独立。

[两轮复测步骤](../evidence/rust-hybrid-20261226/REPRODUCE.md)包含空白窗口检查、故障模式、四版对照、离线查看页和样本汇总。完整逐帧查看页和性能图表与应用分别交付。
