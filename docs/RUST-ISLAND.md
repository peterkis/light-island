# Windows 原生灵动岛

[快速启动](../README.md) · [应用边界](APP-SPLIT-20261014.md) · [业务宿主](RUST-HYBRID.md) · [演进方向](ROADMAP.md)

## 运行边界

默认 `samewave-island.exe` 是 `native-island/` 的 Windows Rust 程序。Win32 窗口、GPUI 硬件后端和 CPU 后端使用同一个动效时钟和同一条矢量轮廓。DirectWrite 和 Direct2D 负责字体，tiny-skia 与 Rust 计算图标、字形和路径覆盖率。原项目的 Lucide 0.468.0 图标路径保留在 `icons.json`，授权见 [LUCIDE-LICENSE](../native-island/LUCIDE-LICENSE)。

| 启动方式 | 行为 |
| --- | --- |
| 双击 | 默认使用 CPU 主岛。只有用户打开业务窗口时才创建[共享的 GPUI Kit 宿主](RUST-HYBRID.md) |
| `--renderer=auto` | 主岛优先 GPUI，图形设备错误时在同一 HWND 切换到 CPU |
| `--renderer=cpu` | 跳过 GPU 会话创建，直接使用软件滤镜与分层窗口 |
| `--renderer=gpu` | 强制硬件，用于验证。创建或提交失败会返回错误，避免把回退当成硬件结果 |
| `--effects=standard` | 默认开启拖出、停放、拉桥和松手归并。减弱动效时仍能拖动与停放，取消弹簧、放大和液桥 |
| `--effects=liquid` | 在默认交互上增加内缘高光和紧凑态双层阴影。减弱动效时停用附加光效 |
| `--effects=classic` | 旧版独立小圆和自动分合，仅用于原版对比或恢复原有操作 |

切换启动参数前先退出已有实例。个人工具、通知、按键、报告清除和应用的动效选项由两种后端共用。`auto` 遇到图形故障时用当前帧的原始图层在同一窗口重试，保持计时截止点与焦点。强制 `gpu` 时报告错误。硬件输出使用三缓冲透明 DirectComposition 交换链。只有测试构建的离屏入口把呈现目标读回内存。独立来源窗口与透明阴影仍走既有 Win32 路径。

桌面岛不启动 WebView2，不加载网页，不执行 JavaScript。独立工作台仍使用 Tauri 与 WebView2。浏览器的 `clinical.html` 和工作台独立预览沿用原组件，供对照和既有浏览器回归。历史 `--legacy` 实验由单独的 Tauri 参考程序负责，不加入正常岛的构建依赖。

原型只接受本机合成来源，默认地址为 `ws://127.0.0.1:17322/events`。服务离线时，个人番茄钟仍可使用。来源读取、查看完整对象、跟踪、静音和忽略预览不会写入临床状态。工作台拥有预览和模拟服务，桌面岛拥有桌面计时、偏好与阅读窗口。唯一主动写入的用户设置是应用配置目录内的 `motion-preference.json`。

当前主岛与按需助手由 `npm run desktop:build:island` 生成。独立工作台保留自己的技术栈。单独启动主岛后可以体验本地问答和本机样例检索，来源通知演示需要本机合成来源。历史压缩包的适用范围见[版本记录](ARCHIVE.md#桌面基线与测量)。

## 历史测量范围

[GPUI 与液态交互验收](../evidence/rust-island-gpu-20261226/README.md)分别列出默认交互、原版圆环、双后端逐帧核对、独立拖动轨迹和三版 Windows 性能实测。只有阅后即焚的 75 帧单列像素要求。新交互引起的轮廓变化仍在默认结果内。

[第 27 轮验收记录](../evidence/rust-island-filter-20261213/RELEASE-27.md)提供滤镜优化前后的逐字节核验、独立程序和同轮原版性能测量。[第 26 轮验收记录](../evidence/rust-island-filter-20261213/README.md)包含模糊取样、边缘覆盖率、缩放中心和对应版本的实机性能测试。[第 25 轮验收记录](../evidence/rust-island-compositor-20261213/README.md)包含计数和小岛分合、字形与颜色、面板转场的逐帧还原及对应的实机性能对照。[第 24 轮验收记录](../evidence/rust-island-raster-20261213/RELEASE-24.md)包含报告动效、逐帧比较和对应发行程序的 Windows 性能实测。[第 23 轮验收记录](../evidence/rust-island-raster-20261213/RELEASE-23.md)包含改进的文字间距、展开滤镜、全量比较和更新后的性能实测。[两次原版复采](../evidence/rust-island-raster-20261213/replica/README.md)单独记录浏览器自身的逐帧变化。[第 22 轮验收记录](../evidence/rust-island-raster-20261213/RELEASE-22.md)单列阅后即焚特效，按更新后的范围核对其余画面。[第 21 轮验收记录](../evidence/rust-island-raster-20261213/README.md)提供 Windows 实机性能对照、离屏逐像素差异和桌面窗口实测。[第 20 轮](../evidence/rust-island-alignment-20261213/README.md)记录了上一版计时器的 CPU 和画面差异。[第 18 轮](../evidence/rust-island-refine-20261213/README.md)和[第 17 轮](../evidence/rust-island-pixel-20261213/RELEASE-17.md)保留原始结果。旧版便携包、对比视频和回放仅属于相应轮次，部分已移入[本地保留档案](../evidence/main-baseline-20261227/README.md#保留范围)。构建桌面应用不会生成或依赖这些对比材料。

## 构建和操作

使用 Windows MSVC、含 `fxc.exe` 的 Windows SDK 和 Rustup。用下面的 Cargo 命令构建主岛和助手无需 npm。使用默认 Cargo 输出目录时主岛可定位配套开发产物。自定义目录请将两个同版 EXE 放在一起。`native-island/rust-toolchain.toml` 选择单独的 Rust 1.101.0。GPUI 0.3.0 使用 [Rust 1.100 稳定的 DropGuard](https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/)。项目内固定了 [GPUI D3D11 子包](../native-island/vendor/gpui_renderer_d3d11/README.md)，附带上游许可和本地修改说明。

```powershell
rustup toolchain install 1.101.0 --profile minimal --component rustfmt --component clippy
cargo +1.101.0 build --release --locked -j 1 --manifest-path business-host/Cargo.toml
cargo +1.101.0 build --release --locked --manifest-path native-island/Cargo.toml
.\native-island\target\release\samewave-island.exe
```

打包到统一目录时，使用 `npm ci` 后执行 `npm run desktop:build`。仅构建岛用 `npm run desktop:build:island`。启动用 `start-prototype.cmd` 或 `scripts/start-prototype.ps1 -IslandOnly`。可选 WebView2 参考程序与旧横向通知实验见[兼容入口](ARCHIVE.md#兼容入口)。常规构建跳过该程序。

- 左键打开，右键进入设置。按 Ctrl+Alt+Space 唤出，按 Esc 返回，托盘菜单或岛获得焦点时按 Ctrl+Q 退出。
- Ctrl+Alt+Q 打开 AI 问答，Ctrl+Alt+L 打开检验报告检索。中键点击主岛或右键点击托盘图标使用相同入口。复用窗口不续签阅读时长。
- 右键托盘图标可以查看当前硬件、软件或自动回退状态。“内缘高光与紧凑阴影”开关仅作用于本次运行，减弱动效优先。
- 单击空岛，在个人番茄钟点播放后收起。按住紧凑计时器拖动，位移达到 4 DIP 时脱离。只有计时器时主岛缩回待机尺寸。若同时有合成活动，拖动右侧计时器，活动仍留在原岛。仅有多条活动时，右侧匿名图标或数量也可拖出。独立单元不会显示来源正文或报告。
- 在主屏工作区内松手即可停放。重新抓取，靠近主岛至出现液桥再松手，或用托盘“悬浮单元归位”。拖动中按 Esc 或捕获丢失，恢复原位置。单击计时器仍打开主岛已有的控制面板。结束计时清除停放位置。位置不会写入用户配置。
- 新通知不主动获取键盘焦点。只有用户操作可主动打开来源窗口。来源丢失或授权变化立即清理相应报告和读取请求。
- 完整、系统、减弱沿用原配置。系统模式依赖 Windows 动画查询成功且允许动画，应用内减弱开关优先。桌面运行时无浏览器媒体查询。

## 代码定位

`src-tauri/` 仍包含当前原生代码依赖的[区域计算](../src-tauri/src/clinical_region.rs)、[平台动效查询](../src-tauri/src/platform_motion.rs)、[阴影栅格](../src-tauri/src/shadow_raster.rs)和[图标](../src-tauri/icons/)。主岛通过 Rust 模块和编译期资源复用，不启动旧 Tauri 程序。工作台也复用[动效枚举读写](../src-tauri/src/motion_preferences.rs)。

| 入口 | 责任 |
| --- | --- |
| [main.rs](../native-island/src/main.rs)、[input.rs](../native-island/src/input.rs) | 主消息循环接线、偏好、输入识别与按需唤醒 |
| [motion.rs](../native-island/src/motion.rs)、[scene.rs](../native-island/src/scene.rs) | 弹簧、内容交接、错峰、透明度及单个矢量轮廓的所有权 |
| [content.rs](../native-island/src/content.rs)、[draw.rs](../native-island/src/draw.rs)、[typeface.rs](../native-island/src/typeface.rs) | 表面与命中布局、图形、文字、分组和局部模糊 |
| [state.rs](../native-island/src/state.rs)、[network.rs](../native-island/src/network.rs) | 个人截止点、单调阅读预算、撤销和 v2 消息处理 |
| [window.rs](../native-island/src/window.rs)、[reader_window.rs](../native-island/src/reader_window.rs) | 稳定 HWND、轮廓交接、独立非激活阴影与只读来源窗口 |
| [silhouette.rs](../native-island/src/silhouette.rs)、[strokes.rs](../native-island/src/strokes.rs)、[arc_length.rs](../native-island/src/strokes/arc_length.rs) | 外壳轮廓的亚像素覆盖率、矢量描边和圆环路径测量 |
| [glyphs.rs](../native-island/src/typeface/glyphs.rs)、[blur.rs](../native-island/src/blur.rs) | DirectWrite 字形位置、字体平滑和局部高斯滤镜 |
| [present.rs](../native-island/src/gpu/present.rs)、[gpu.rs](../native-island/src/gpu.rs) | GPUI Scene 绘制主体，D3D11 同一目标合成文字、边缘与图层，按授权代际退役整条交换链 |
| [filter.rs](../native-island/src/gpu/filter.rs)、[island.hlsl](../native-island/src/gpu/island.hlsl) | 紧凑卷积、分离高斯滤镜、双线性采样与最后一次透明混合 |
| [surface.rs](../native-island/src/window/surface.rs)、[lighting.rs](../native-island/src/lighting.rs) | 后端故障回退、区域交接、可选液态样式的 CPU 高光 |
| [tether.rs](../native-island/src/tether.rs)、[bridge.rs](../native-island/src/tether/bridge.rs)、[companion.rs](../native-island/src/window/surface/companion.rs) | 手势识别、连通轮廓和小胶囊越过画布边界时的同设备窗口交接 |
| [技术选择和外部参考](../evidence/rust-island-gpu-20261226/BACKEND.md) | GPUI 原生接口、NodeLane 分合和阴影设计的适用范围 |

普通形变仅更新图层。UI 线程同步安装前后帧并集、呈现 GPU 目标或提交软件位图、再收敛到当前轮廓，不使用异步 IPC。输入区域保留两个物理像素的抗锯齿余量，过渡并集和这圈余量可能拦截透明像素的点击。只在有限动画期间请求连续刷新，静止时由输入、网络、必要的计时截止点和允许的低频亮度采样唤醒。

## 时钟与局部绘制

连续动画使用[一次性定时器的唤醒计划](../native-island/src/window/cadence.rs)。同一屏幕刷新周期内，轻微迟到的唤醒沿上一次的目标时刻往后安排，避免每一帧都多等一段调度时间。迟到超过四分之一周期、提前输入、刷新率改变或更早的业务期限都会重新计时。弹簧按实际经过时间计算。静止状态不保留周期性绘制任务。[主岛时钟](../native-island/src/window.rs)将动画与阅读耗时交给单调时间，用系统时间核对个人计时截止点和来源同步时间。[状态更新](../native-island/src/state.rs)分别处理这两种时间。

原生窗口和 DIB 保持设备像素尺寸不变。无滤镜时只绘制顶部需要的行，包含外壳、离场布局、独立小岛和抗锯齿余量。收起或权限变化后，提交前先清空旧帧占用的尾部行。隐藏时清空完整 DIB。较大的滤镜仍保留完整的取样空间。

时钟使用有上限的单字符遮罩缓存，字符集只有 0 至 9 及冒号。字形键包含字号和局部亚像素位置，按帧计算颜色、透明度、裁剪及滚动位置。普通文本和检验数据不使用该缓存。检查使用 [完整重绘对照](../evidence/rust-island-raster-20261213/probes/twins.json)，另有独立的原版 Chrome 逐字节核对。

## 文字缩放和图层边界

DirectWrite 根据连续缩放后的字号计算字形位置。绘制单个字形时才将字号对齐到 1/16 物理像素，防止左侧字形的取整误差在长行末端累积。带省略号的标签始终裁剪字形外延。内容沿纵向位移时，先在设备坐标中计算滤镜覆盖区与外壳裁剪边界，换回图层坐标时扣除合成器已经处理的整数行。原生窗口和输入区域继续使用同一轮廓。

动效选择框使用与原版相同的尖角、平头 V 形标记，参考 [Chromium 菜单箭头的几何规则](https://github.com/chromium/chromium/blob/main/ui/native_theme/native_theme_base.cc)。边框内的深色填充不会透出圆角。控件由 Rust 路径绘制，不需要浏览器或截图。

检验摘要中的渐变图标、标签底板和按钮保留图层小于一个物理像素的纵向余量。文字基线和点击矩形继续对齐布局行。进入动画的裁剪区域随标签换行计算，结束时不保留额外位移。完整和减弱模式共用相同的清除行为。

## 文字、滑动与子图层

文字优先用 [DirectWrite 字形分析](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritefactory-createglyphrunanalysis)直接取[三通道覆盖率](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwriteglyphrunanalysis-createalphatexture)。同一布局中有[二值字形](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwriteglyphrunanalysis-getalphatexturebounds)或任一步失败时，丢弃整次分析结果，交给原 Direct2D 和 WIC 路径重画。两者使用相同的字形位置和字体平滑策略。普通文字的临时分色掩码随当前调用释放。计时器已有的数字和冒号缓存仍受数量与尺寸限制。

计时器下方的图形按钮、活动图形和检验入口先在子层的像素网格内一起绘制，最后做一次双线性插值并合入整体透明度。文字的基线仍按原布局对齐。计数单位紧跟实际数字槽，详情字段的网格列宽向下取到 1/64 DIP。报告卡片只记住入场时水平方向的亚像素位置，缩放、撤权、清除、隐藏或换成其他内容后不会复用旧位置。未引入报告图像缓存。

缩放时的滚动视口按矩形与物理像素的交叠面积裁剪。横滑时，底板保留矩形和曲线两层边界，标题左侧允许部分覆盖。模糊图层的水平取样中心使用拖动后覆盖的首末像素边界。直线与细分曲线分别按端点和局部切线计算斜率，参见 [Skia 的解析边](https://github.com/google/skia/blob/main/src/core/SkAnalyticEdge.cpp#L151-L246)。这些取整不改变可点击区域、拖动物理参数或个人计时截止点。

阴影沿用同一组接触阴影与环境阴影参数。对两个圆角距离场都只受上下边约束的中间一段，每行计算一次并填入相同的预乘黑色。左右边缘与不对称边界仍分别按原数学计算。内置测试逐像素对照冻结的参考函数。

## 动效图层与合成

内容变换按原前端 CSSPlugin 的四位小数输出精度绘制，弹簧与打断继续使用完整精度。缩放中的按钮和图标先在本地布局坐标对齐，再应用父层变换。滚动标签和交错出现的子元素保留独立的透明度合成步骤。计数出现时使用单独的文字原点，缩放中的数字裁剪保留边缘覆盖率，结束后回到行内布局。原版对照模式的小岛宽高随弹簧变化，中央图标保持 16 DIP。输入轮廓仍取自动画形状。

半透明底板先预乘笔刷颜色，再叠加边缘覆盖率。字形和图形在合成阶段都保持预乘 RGBA。完整报告按钮中的斜箭头保留两条独立的 Lucide 路径，每一笔在实际按钮底色上合成。资源生成只在开发时运行，桌面不读取浏览器截图、时间线或差异图。

## 滤镜与轮廓取整

沿单一坐标轴的高斯滤镜将相邻权重配对，按 1/256 像素的插值位置保留每一对的总权重。奇数半径由两侧平分中心权重。单次缩小的独立图层如果最后一个 256 行区块完全透明且上方还有一行透明边界，取样范围会在该区块前结束。完整位图、窗口区域和点击位置不裁减。缩放中的面板绕画布中心定位，位移、打断和静止时的布局规则独立保留。数学和校验依据见 [Skia 的滤镜实现](https://github.com/google/skia/blob/main/src/core/SkBlurEngine.cpp)、[缩放实现](https://github.com/google/skia/blob/main/src/core/SkImageFilterTypes.cpp)和[本机实验](../evidence/rust-island-filter-20261213/probes/README.md)。

外壳边缘覆盖率由 Rust 的三角形光栅化计算。反向扫描或接合宽度不足一个像素时，个别斜边内部的采样点恰好有一半覆盖。4 KiB 的 `triangle-coverage.bin` 只记录独立合成三角形在参考设备上得到 127 或 128 的量化选择，没有场景、时间、屏幕坐标或图片。超出网格的边、端点和其他覆盖率继续走解析计算。参考设备使用 Intel Iris Xe 和 ANGLE D3D11，其他硬件的舍入可能不同。

共享边的归属另外使用独立生成的三角形覆盖率表。四分之一像素扫描线在弧线的纵向极值处分段，按梯形累积覆盖率。紧凑模糊核保留 24 位定点权重，滤镜和组透明度在写回时量化，避免两次八位舍入。图标遮罩和斜箭头的重叠笔画独立合成。

开发验证可运行 `node scripts/generate-native-coverage.mjs <新文件.bin>`，脚本用离线 WebGL 2 绘制独立三角形，检查三种平移和两种顶点顺序。正式构建直接嵌入已校验的数值表，用户侧不依赖 JavaScript、浏览器或 WebGL。脚本不会覆盖已有文件。

在新文件名后附加 `--shared` 生成相邻三角形的共享边表。活动图标底板按 [Blink 的四次超椭圆近似](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/platform/geometry/path_builder.cc)绘制。笔画与卡片按[曲线扫描线](https://github.com/google/skia/blob/21dc7d41d8e010f4cee892b8d38c4e311c440bd2/src/core/SkAnalyticEdge.cpp)和[梯形覆盖率](https://github.com/google/skia/blob/21dc7d41d8e010f4cee892b8d38c4e311c440bd2/src/core/SkScan_AAAPath.cpp)处理。交叉边在四分之一行分段。图层着色前保留原点和覆盖率，卡片的透明度与部分覆盖行合并取整。

小半径滤镜最多复用五行水平采样结果。每次复用先清空上一轮写入的范围，再将已经读完的行写回原位。两次一维滤镜之间用同一颜色量化函数算出 255 个舍入分界值。双线性缩放用定点表示两个方向的 8 位插值位置。原始四通道和语义时间轴均在独立测试中核对。

## 复现对比

```powershell
npm ci
npm run check
cargo +1.101.0 test --manifest-path native-island/Cargo.toml --locked --all-features
cargo +1.101.0 test --manifest-path native-island/Cargo.toml --locked --all-features -- --ignored
cargo +1.101.0 clippy --manifest-path native-island/Cargo.toml --locked --all-features --all-targets -- -D warnings -D clippy::perf
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --locked --features qa --release
$run = 'evidence/rust-compare-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
node scripts/rust-parity.mjs capture $run
node scripts/rust-parity.mjs compare $run native-island/target/release/samewave-island.exe --renderer=cpu
node scripts/rust-parity.mjs compare $run native-island/target/release/samewave-island.exe --renderer=gpu
node scripts/rust-parity.mjs compare $run native-island/target/release/samewave-island.exe --renderer=cpu --effects=classic
node scripts/rust-parity.mjs compare $run native-island/target/release/samewave-island.exe --renderer=gpu --effects=classic
```

原版脚本在隔离 Chrome 环境挂载原 `ClinicalIsland`，向两端注入同一批合成输入。Rust 离线模式与桌面程序共享绘制函数。原图、DOM 测量、原版轮廓和差异图均不作为 Rust 的渲染输入。仅 QA 构建支持离线 `--render-parity`。比较程序逐帧遍历完整透明画布的 RGBA，任一通道不同即为差异像素，差异非零返回失败。并排图从左到右为原版、Rust 版、差异，裁边仅用于展示。几何时间轴按原组件公开精度单列核对。比较不含另一个 HWND 上的桌面阴影。 硬件验证需要真实 D3D11 设备。每条轨道另存 `renderer.json`，说明适配器和实际渲染帧数。GPU 离屏测试创建不显示的临时 HWND，经和桌面相同的 GPUI 渲染路径绘制后读取呈现前的像素。PNG 编码会把预乘值转换为直通 RGBA，所有有效通道均测试过往返不丢失原字节。

每次对照仍保存全量结果。以下命令另外生成按验收范围划分的结果和可交互的逐帧对照。若存在差异，`compare` 和 `scope` 分别返回 1。原版 `lab/burn` 70 帧和 `reduced/burn` 5 帧仅允许像素不同。预览、遮罩、重新显示、完成勾选、收起和其他动作继续逐字节核对。所有帧的尺寸与动效检查始终保留。离线对照将清除阶段停留到原版时间轴的下一步，实机只停留 50 ms。

```powershell
$id = (Get-ChildItem $run -Filter 'run-*Z.json' | Sort-Object Name | Select-Object -Last 1).BaseName
node scripts/rust-parity.mjs scope $run $id
node scripts/rust-parity.mjs viewer $run $id
node scripts/rust-parity.mjs review $run $id
node --test scripts/rust-parity/compare.test.mjs scripts/rust-parity/scope.test.mjs
```

正式构建与 Windows 验证独立进行。

```powershell
npm run desktop:build
uv run scripts/qa-native-rust.py --output ($run + '/desktop')
uv run scripts/qa-native-rust.py --output ($run + '/software') --renderer cpu
uv run scripts/qa-native-rust.py --output ($run + '/unavailable') --renderer no-device
uv run scripts/qa-native-rust.py --output ($run + '/device-loss') --renderer device-loss
uv run scripts/qa-native-rust.py --output ($run + '/liquid') --liquid
```

桌面脚本需 Python 3.11+、Pillow、psutil 和可交互的桌面。使用独立配置和本机端口，预先检查进程归属。脚本会有限地移动光标、点击自有窗口并验证焦点。显式 `--qa-native` 只在自有 HWND 上提供数值型状态，不启用浏览器调试端口。默认采屏在有外部窗口遮挡时停止。此时可另选全新输出目录并加 `--owned-hwnd`，此选项仅支持 CPU，直接用 PrintWindow 仅采集程序自己的 RGB 和输入区域，屏幕透明度、阴影与 DWM 合成仍属未验证。屏幕截图、浏览器虚拟时钟和数学轨迹分别说明各自的实测范围，不能推断所有 DPI、刷新率或桌面合成帧表现。


比较结束后，`run-*Z.json` 文件名中去掉扩展名的部分为运行编号。可生成能逐帧查看、支持慢放的本地页面。`portable.mjs` 把所有比较帧嵌入单独的 HTML，方便移动到原始证据目录以外的位置。`verify-portable.mjs` 在离线 Chrome 中抽检各轨道。该页面与浏览器基准均为开发工具，不随原生岛运行。

```powershell
$id = (Get-ChildItem -Path $run -Filter 'run-*Z.json' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).BaseName
node scripts/rust-parity.mjs viewer $run $id
node scripts/rust-parity.mjs review $run $id
node scripts/rust-parity/portable.mjs $run $id "$run/compare.html"
node scripts/rust-parity/verify-portable.mjs "$run/compare.html" "$run/portable-check.json"
```

## 混合架构与性能

[验证命令](RUST-HYBRID.md#复测)和[历史测量](../evidence/rust-hybrid-20261226/README.md)区分 WebView2 原版、第 35 轮 CPU / GPU 和混合候选。独立列出业务窗口首次可输入、复用、输出、滚动和回收。下列三版与两版命令用于复跑历史对照方法。

## 三版实机性能对照

完整交付采样还会检查输入活动、采样覆盖和每次观察器的身份，见[实测命令和统计说明](../evidence/rust-island-gpu-20261226/performance/README.md)。下面是用于直接运行仓库驱动的基本命令。

同一候选 EXE 分别强制 CPU 与硬件，原版使用已核验 SHA-256 的历史 EXE。下面的三版和两版复测均需额外的本机原版文件，普通源码检出不包含该文件。使用一个未被其他顶层窗口遮挡的主屏，保持键盘和鼠标空闲。观察器需单独构建，并仅用于受控的合成场景。

```powershell
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --release --locked --example motion_trace
$ref = 'evidence/rust-island-alignment-20261213/performance/temp/original/samewave-island.exe'
$exe = 'dist/desktop/samewave-island.exe'
$dir = 'evidence/rust-island-gpu-20261226/performance'
$out = 'evidence/three-way-' + (Get-Date -Format yyyyMMdd-HHmmss)
uv run scripts/compare-island-performance.py --reference $ref --candidate $exe --candidate-sha (Get-FileHash $exe).Hash --output $out --three-way --desktop-motion
if ($LASTEXITCODE) { throw 'Performance run failed' }
node "$dir/analyze.mjs" $out
node "$dir/check.mjs" $out
```

三种模式的全部六种启动顺序各跑一遍，计数整个应用进程树。设备资源采样、窗口区域变化、DXGI 画面观察使用不同的操作时段。桌面采集仅比较自有底板上岛体区域的帧间变化，保存时间、宽度和合并更新数。对应 [DXGI 桌面更新说明](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_outdupl_frame_info)。`--smoke` 仅验证流程，不用于发布性能数字。

## 两版实机性能对照

在 Windows 上使用同一台机器和同一本机合成来源。新构建完成后，先结束本轮的其他性能密集任务。以下命令使用仓库原 Windows 客户端的留存副本，要求其 SHA256 与 [2026-10-16 的复测记录](../evidence/retro-20261016/RESULTS.json)一致。原客户端沿用正常的 clinical 路径，未启用旧实验室。源程序与原版副本不在交付包中。

```powershell
$base = 'evidence/rust-island-alignment-20261213/performance'
$run = 'evidence/two-way-' + (Get-Date -Format yyyyMMdd-HHmmss)
$exe = 'dist/desktop/samewave-island.exe'
$hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
uv run --offline scripts/compare-island-performance.py --reference "$base/temp/original/samewave-island.exe" --candidate $exe --candidate-sha $hash --output $run
if ($LASTEXITCODE) { throw 'Performance run failed' }
node "$base/analyze.mjs" $run
```

复测用干净的桌面会话，要求当前没有同频程序、9223 和试验来源端口空闲，原版生效动效为完整。临时目录和 Python 依赖缓存在本机。脚本不会写入现有应用偏好。它先检查进程身份及端口归属，启动合成服务，原版与 Rust 按 ABBA 顺序运行两轮。旧版的 QA 端口仅用于检查已启动的自有窗口和请求正常退出，资源采样期间调试客户端已断开。Rust 的数值诊断仅对本轮启动生效。

运行后保留 `results.json`，用 `analyze.mjs` 重算进程树和窗口区域变化，生成 `summary.json` 与 `comparison.html`。采样使用同样的源指令和窗口区域读取，未设置对显示器实际帧率的判定。具体机器、程序哈希、各轮原始记录、漏采及限制见验收记录。

## 实现与参考

- [GPUI](https://github.com/zed-industries/gpui) 的 Direct3D 11 后端用于主岛可选硬件路径。完整 [GPUI Kit](https://github.com/longbridge/gpui-kit) 运行时属于[按需业务宿主](RUST-HYBRID.md#主岛与业务宿主)。[NodeLane Island](https://github.com/Wy2926/nodelane-island) 提供[液态交互](https://island.nodelane.net/#liquid)参照，主岛实际拖放以本地状态和命中实现为准。
- [Fev991/dynamic](https://github.com/Fev991/dynamic) 和 [Windows Dynamic Notch](https://github.com/nabildzr/windows-dynamic-notch) 提供了 Windows 原生分层绘制和按需调度的对照。本项目保留已有轮廓交接、收敛与独立阴影规则。动画运行期间根据主屏刷新率安排下一次唤醒，积分以实际时间为准。
- 文字采用 Windows 系统字体。参照 [Skia 的 DirectWrite 字形处理](https://github.com/google/skia/blob/main/src/ports/SkScalerContext_win_dw.cpp) 校准覆盖率。先在进程内的黑底草稿层取得三个子像素的覆盖量，求单通道覆盖率，再按墨色处理 sRGB 和透明混合。普通标签与等宽计数使用不同的数字排版，滚动字形的起点与位移分别对齐到物理像素。
- [图标生成脚本](../scripts/generate-native-icons.mjs) 从固定版本 Lucide、原版两种圆环的 SVG 几何参数及来源标识的圆角和颜色定义导出透明图标，保存在 [assets](../native-island/assets/) 中。只有重新生成资源时需要离线 Chrome 和 npm 依赖。生成器没有加载应用页面、测试时间轴或截图。Rust 运行时根据实际路径测量判断弧线闭合，部分进度由 Rust 按弦长定位端点，缩放和非预设颜色保留矢量路径。
- 检验阅读在两种模式下都立即丢弃报告和离场快照，50 ms 交接期间仅保留不含数据的空卡背景。完成勾选保留 1,700 ms。清除按钮保留，火焰和烧蚀效果不在 Rust 版范围内。失权、断连、对象撤回或身份变化时立即失效，不保留旧内容。快速反向重开时，原版可能发生半个面板宽度的偏移。Rust 在指针或焦点进入时恢复居中，偏移期间不暴露错位按钮。
- [第一轮证据](../evidence/rust-island-20261213/) 和 [进一步逐帧对照](../evidence/rust-island-pixel-20261213/) 分别记录两轮的程序哈希、测量与限制。固定底板上的空岛一致不能替代其他画面的逐像素比较。
