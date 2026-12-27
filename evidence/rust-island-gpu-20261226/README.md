# 同频灵动岛 · GPUI 与液态拖放

**最新交付为[第 35 轮](RELEASE-35.md)**，可打开[含两部视频的离线汇总](../../dist/samewave-gpui35-report.html)、[Windows x64 包](../../dist/samewave-island-gpui35-windows-x64.zip)和[三版性能图表](performance/gpui35-final01/comparison.html)。本页下文保留第 33 轮的结果和原始链接。第 35 轮的旧圆环停稳帧 577 / 577 全等，完整动效与原版仍有像素差异。

## 第 33 轮历史记录

本轮在独立工作树 `codex/rust-island` 完成。基线为 `685f09aa1b38f182c466334b336433b8598eb067`。只使用合成来源与程序自有窗口。未部署、未连接医院系统、未向临床来源写入数据。历史对照与本次观测分开保存。

## 图像与时序

| 版本 | 必比帧全等 | 不同像素 / 可见像素 | 不同比例 | 尺寸差异帧 | 16 项动效属性有差异的帧 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [默认拖放](parity/run-2026-12-26T06-12-39-104Z-scope.json) | 1,573 / 2,279 | 428,792 / 119,569,265 | 0.3586% | 102 | 103 / 2,354 |
| [原版圆环](parity/run-2026-12-26T06-07-36-128Z-scope.json) | 1,647 / 2,279 | 247,937 / 119,468,288 | 0.2075% | 0 | 0 / 2,354 |

**两个模式的原版逐像素验收均为 RED**。原版圆环保留旧的分合时间线。默认模式把独立入口并入主岛。两者互相比较，有 101 帧图像不同，集中在活动的分离、合并、随后的同尺寸交接和减弱动效的分离。其余 2,253 帧的输出相同。16 项属性按原有精度检查，比较外壳速度、位置、透明度、模糊、表面交接等。[两种模式的核对明细](gpui33-modes.json)没有排除副岛相关帧。

[原版圆环](matched-gpui33.json)和[默认模式](matched-gpui33-standard.json)均为强制 CPU 与强制 GPUI 的 2,354 帧 PNG 字节及几何全等，两个硬件序列各 336 帧使用滤镜。GPUI 呈现前读回与真实屏幕采集分别验证。

按[差异分布](parity/run-2026-12-26T06-07-36-128Z-accuracy.json)，原版圆环的 247,937 个差异像素中，193,750 个仅相差一级，2,166 个相差超过 32 级，37 个相差超过 128 级。单帧差异最多为横滑撤销的 4,600 个像素。仍存在明显的局部误差。不能把平均值或视觉接近等同于逐字节匹配。

对比[第 27 轮](../rust-island-filter-20261213/RELEASE-27.md)，原版圆环模式的完全一致帧增加 374，之前完全相同的帧无一退化。差异像素下降 26.56%，误差总量下降 21.99%。仍有 23 帧的差异像素数增加、34 帧的通道绝对误差和上升，已逐帧留存。两次 Chrome 复采中有变化的 158 帧仍计入首次基准，有 112 帧与首次基准一致。

仅查看原版圆环下外壳已收敛、交互已启用且外壳时间线不再活动的帧，575 / 577 全等。其余两帧为完成勾尚在运动，合计四个像素不同。该子集未单独作为验收。全量计入入场滤镜、图标、滚动文字、报告卡片和所有按键反馈。

## 交付与测试凭据

交付程序 SHA-256 为 `0ff1166adc6adf843d35c660ebbefd0f2faba8c5b767c02bdb84f561f8185b9d`，2,811,904 字节。未签名的单文件原型。留存[交付文件哈希](gpui33-delivery.json)、[源码与资源指纹](gpui33-tree.json)、[依赖清单](dependencies.json)、[GPUI 子包比对](probes/gpui-original.json)。QA 构建另存 `temp/gpui33.exe`，用于导出 PNG。发行构建保留显式测试参数的有界窗口标记，正常启动不写这些标记。

| 检查 | 实际结果 |
| --- | --- |
| 指引、实现、协议与浏览器 | `npm run check` 通过 260 个测试、95 个合成协议样例、两套前端和打包边界。比较器另有 4 个测试。Chrome 全量 109 项通过，后续未修改前端与浏览器用例 |
| 原生与历史参考 | 当前岛 171 个单元测试与 1 个独立进程测试通过，含实际硬件回读。旧岛与工作台的发布测试分别通过 20、15 项。3 个 Rust 工程 Clippy 通过 |
| [独立程序](standalone-1/results.json) | 仅 EXE，在临时配置目录中启动。第二次启动激活原窗口，Ctrl+Q 正常退出，无浏览器模块、子进程或监听端口 |
| [GPUI](release33-gpu/results.json)、[CPU](release33-cpu/results.json)、[绘制中回退](release33-fallback/results.json) | 21、20、21 项实机检查。覆盖浅深背景、空闲悬停、实际鼠标和键盘、焦点保持、撤权与立即清除、断线重连、端口冲突和正常退出 |
| [拖放实屏 GPUI](tether33-auto/results.json)、[CPU](tether33-cpu/results.json)、[小窗先失效](tether33-pill/results.json)、[主窗先失效](tether33-host/results.json) | 四轮均用真实指针、合成底板和稳定主窗口，验证断桥的点击穿透、停放、二次抓取、归并、托盘归位及计时截止点 |
| [停稳后的屏幕](still33/pairs.json) | CPU、GPUI 和运行时回退分别重复展开 3 次。每次等到程序报告收敛后才留取 488 × 215 画面。同次重复和 9 次之间的 36 个配对均为 0 个差异像素，包含独立阴影。此前的 [gpui32](still32/pairs.json) 未通过 |
| [发行校验](gpui33-verification.json) | 对照应用哈希、15 组有界原生测试、七条 264 帧拖放轨迹、两套完整对照，共 6,556 对 CPU / GPUI 离屏画面相同。包含 100%、125%、150%、200% 模拟缩放。225% 另有几何与输入单测 |

实屏验证设备是 Windows 11、1920 × 1080、96 DPI、60 Hz、Intel Iris Xe。模拟缩放不能代替物理高分屏。未验证真实热拔插、多物理显示器、其他显卡、触摸、屏幕阅读器和生产就绪程度。所有设备失效测试均为应用内注入。没有远端发布、合并或部署。

[液态拖放视频凭据](movie30/drag-gpui33.json)有 528 帧，带坐标图示和独立阴影，8.8 秒。[原版圆环并排视频凭据](movie30/movie-gpui33.json)按最近时间点采到 60 Hz，共 2,194 帧，约 36.57 秒。视频为预览。逐像素依据是全部原始 PNG，包含同时刻不同事件。两种逐帧单文件和七章概览均通过无网络验证。

以[两色底板分析](gpui33-matte.json)独立检查每个不同像素。用直通 RGBA 分别合成至 RGB (219,229,232) 和 (0,16,9)，原版圆环模式仍有 247,630 和 245,215 个像素不同。它只解释透明边缘对显示颜色的影响，不替代严格核对或真实桌面测试。

### 复核入口

- [默认模式的时序](parity/run-2026-12-26T06-12-39-104Z-motion.json)、[原版圆环的时序](parity/run-2026-12-26T06-07-36-128Z-motion.json)、[原版圆环的误差分布](parity/run-2026-12-26T06-07-36-128Z-histogram.json)
- [默认逐帧文件检查](gpui33-standard-portable.json)、[原版圆环逐帧文件检查](gpui33-portable.json)、[七章回放检查](gpui33-effects-check.json)
- [真实拉桥画面](tether33-host/05-bridge.png)、[合并后](tether33-auto/06-merged.png)、[单独停放](tether33-cpu/04-parked.png)

正式发行构建在 `npm run desktop:build` 后对岛单独重建，工作台二进制未再变化。仅本地合成测试，不包含远端 CI。受控重连测试会故意终止一份测试进程，其余退出路径单独验证。

## GPUI 33 实机性能

[可交互图表](performance/gpui33-final05/comparison.html) · [三版同负载数据](performance/gpui33-final05/BENCHMARK.md) · [六种顺序与波动](performance/gpui33-final05/VARIATION.md) · [采样方法和复测命令](performance/README.md)

同一台 Win11 设备，WebView2 159.0.4402.78 与 Rust 发行程序按六种可能的顺序启动。每版各 6 次。下面为整机 CPU 时间占比、整个应用进程树的私有提交和可见响应。启动计到首次可见且带有效区域的 HWND。开合各有 12 次 DXGI 观测，P95 是每个方向操作后前 500 毫秒内所有相邻宽度变化的间隔。窗口区域的变化另列。

| 程序 | 启动 ms | 连续开合 CPU | 开合私有 MiB | 开合最忙 GPU 引擎 | 展开首动 ms | 展开 P95 ms | 收起 P95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 原版 Tauri | 1303.52 | 8.344% | 225.84 | 3.464% | 65.02 | 20.63 | 32.12 |
| Rust CPU | 104.43 | 2.690% | 11.52 | 0.773% | 37.66 | 34.17 | 20.68 |
| Rust GPUI | 166.72 | 2.568% | 69.68 | 2.864% | 38.27 | 31.27 | 18.52 |

两种 Rust 模式在 6 组开合中应用进程树 CPU 时间与私有提交均低于原版。GPUI 比 Rust CPU 多用 58.16 MiB 私有提交。6 组中有 4 组开合时 GPUI 用的 CPU 时间更少，倒计时时只有 2 组。GPUI 展开间隔 P95 在这 6 组均低于 Rust CPU，汇总仍高于原版。需要节省内存时可用 `--renderer=cpu`。CPU 模式的窗口系统也可能产生 WDDM 计数。强制后端、提交计数与硬件滤镜计数另行核对。

[启动顺序](performance/gpui33-final05/selection.json)的 18 次全部进入统计，无外部输入排除。[54 段采样](performance/gpui33-final05/coverage.json)共 1,512 次，72 段 DXGI 观测共记录 4 次合并更新。GPUI 的 7,033 帧主体提交中有 1,613 帧使用硬件滤镜，无回退。提交、桌面观测、窗口区域及离屏逐像素比较分开验证。观察器无法证明应用完全没有掉帧。没有给原版补造拖放，性能数字只包含三版共有动作。早期未达标的 4 组数据未混入结果，见[实验记录](LEDGER.md)。

## 交互

默认后端优先 GPUI，设备故障从未完成的同一帧回退到 CPU。主 HWND 固定。靠近时单个绘制表面统一显示主岛、两端液桥和小胶囊。拖远时可独立停放在主屏工作区。小窗使用同一个图形会话。程序只保留一个时钟、一条连接和一套输入状态。参见[实现和外部参考](BACKEND.md)、[启动说明](../../docs/RUST-ISLAND.md)和[逐轮记录](LEDGER.md)。

开源演示中的音乐位置由现有紧凑活动承担。未增加播放器、临床操作、独立试验台或数据接入。单击计时器打开已有控制面板。松手停放位置只在本进程保存，计时结束后清除。减弱动效保留拖放，不播放液桥、抬起和回程动画。

## 检验口径

- 原版图片来自冻结的 Chrome 158.0.8127.109 合成时钟，性能基线为留存的原版 Tauri 程序。二者用途不同。图片总计 2,354 帧，每帧 768 × 900。逐字节 RGBA 比较，分母是两侧非零 alpha 的并集。
- 按用户范围，只把 `lab/burn` 的 70 帧与 `reduced/burn` 的 5 帧单列像素差异。所有帧仍参与尺寸与时序核验。新交互仍在默认结果内。任一必比像素有差异时，`scope` 结果为 RED。
- `--effects=classic` 核验原版圆环与动效。`--effects=standard` 核验实际默认交互。两种外观分别在 CPU 与强制 GPUI 上运行，使用同一测试程序和原始时间线。对照程序不接收截图、差异图或原版测量几何。
- [原版复采](../rust-island-raster-20261213/replica/README.md)显示即使输入相同，重复采集仍会出现差异。统计没有扣除这些帧，也不以多次采集的最优值替代首次基准。
- 拖放的独立测试直接给 Rust 输入按下、移动与松手坐标，合成真实阴影算法。它是离屏硬件读回，与原版透明画面和 Windows 实屏取样分开。复制帧或将帧间隔视为显示器帧率均不能证明桌面送达。

## 复现实验

工程检查、独立程序构建、录制、逐像素比较和三版性能采样命令见[原生岛文档](../../docs/RUST-ISLAND.md)。本地运行会写入新的证据目录，不能使用已存在的名字。测试依赖历史原图和归档的原版程序，离屏 QA 构建与发行构建分开复制。

下面以工作树根为当前目录。真实桌面测试需要已构建的两个程序和无人操作的可交互桌面。脚本核实窗口、进程及端口归属，只在自有控件与底板操作。如果用户移动指针，停止发送后续输入。

```powershell
$task = 'evidence/rust-island-gpu-20261226'
$tag = 'local-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
$exe = "$task/temp/$tag.exe"
cargo +1.101.0 build --release --features qa --locked --manifest-path native-island/Cargo.toml
Copy-Item -LiteralPath 'native-island/target/release/samewave-island.exe' -Destination $exe
node "$task/probes/tether.cjs" $exe "$tag-drag" standard 1 pair shadows
node "$task/probes/tether.cjs" $exe "$tag-solo" standard 1 solo shadows
npm run desktop:build
uv run "$task/probes/tether_native.py" "$task/$tag-screen" --renderer auto
uv run "$task/probes/tether_native.py" "$task/$tag-loss" --renderer pill-loss
uv run "$task/probes/tether_native.py" "$task/$tag-host-loss" --renderer host-loss
```

`probes/` 包含离线测量工具。`stage.cjs` 在忽略目录内复制源文件并插入 `measure.rs`。该临时程序才会在自己完成绘制后读取参考 PNG。`glyphs.rs`、`layers.rs`、`rim.rs` 和 `alpha.rs` 是独立测量模板，不由主程序编译。正式核验只使用仓库的比较器、原始输入与 QA 构建。
