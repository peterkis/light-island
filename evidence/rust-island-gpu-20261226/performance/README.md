# Windows 三版实测的复核方法

最新为[第 35 轮](../RELEASE-35.md)的[完整三版数据](gpui35-final01/BENCHMARK.md)、[交互图表](gpui35-final01/comparison.html)和[整机负载](gpui35-final01/load.json)。测试期间整机 CPU 波动较大，699 个试验区间内的样本包含应用和观察器，整机中位数 41.2%，峰值 99.9%。没有从应用指标中减去整机活动。

从仓库根目录执行。先构建 [Windows 原生岛](../../../docs/RUST-ISLAND.md)。本机实测用归档的原版发行 EXE 与同一份 Rust 发行 EXE。CPU 和 GPUI 通过命令行强制选择。手工关闭其他原型实例，有空闲的可交互桌面时再开始。程序不会尝试结束其他实例。比较过程中不接入医院或外部系统。

## 输入与观察器

- [驱动](../../../scripts/compare-island-performance.py)校验归档原版、当前 EXE 与程序来源，创建独立临时配置文件。每次启动都设为完整动效。两版在各自自有窗口上显示，使用同一台机器、显示器、来源和视图指令。原版包含浏览器进程树，原生岛只允许一个进程。只读 Windows 信号用于区别渲染后端，任何非预期回退都算失败。
- 每轮空闲 6 秒、连续开合 8.1 秒、紧凑倒计时 6 秒。开合间隔 1.35 秒。进程树与 [WDDM 计数器](../../../scripts/island_gpu_counters.py)目标每 250 毫秒采样一次，记录实际时刻。应用 CPU 时间用每个进程在段内的末次观测减首次观测。CPU 占比用总时间除以墙钟时间和全机逻辑核心数。原版的私有提交与工作集包括 WebView2。GPU 统计按进程编号关联，仅指相应进程树的最忙引擎。无计数器按未观察到处理。没有计入工作台、DWM、外部程序和观察工具的资源。
- [桌面观察器](../../../native-island/examples/motion_trace.rs)依靠 DXGI 观察自有合成底板上方的动效，核实进程和窗口，只保存宽度变化与时刻。命令前的等待不纳入响应时间。观察窗口区域与观察屏幕像素安排在另两个阶段，均不和资源采样重叠。资源统计期间不存在 DXGI 观察器。三个指标分别反映进程开销、输入轮廓和实际桌面上可见的宽度变化。
- [空闲检测](../probes/quiet-benchmark.py)为每个指定启动位置等待至少 60 秒无外部输入。若本次 Windows 最近输入时间标记或指针位置变化，保留排除原因、采样及结果，重做同一位置。它不读取键盘内容。没有输入变化的任何失败，或任一次清理失败，均中断整轮。[观察器入口](../probes/priority-benchmark.py)只为新建的自有 DXGI 采集进程设置 ABOVE_NORMAL 并核实其 PID、父进程及可执行路径。没有修改应用调度优先级或系统设置。
- 结果按预定的六种排列分组，三个模式各独立启动六次。原版每个启动在新的浏览器资料目录中运行，Rust 版本使用新的配置目录。整组没有清空 Windows 文件缓存。启动表示首次可见且具有有效空岛输入区域的时间，受冷启动、文件缓存与调度影响。
- [启动顺序复核](selection.mjs)与[采样复核](coverage.mjs)检查外部输入、观察器归属、完整运行、每段至少 20 个样本、距离目标时长小于 0.5 秒等。[数值复核](analyze.mjs)从原始进程、采样时间、区域及桌面变化记录重算，生成单文件交互图表。[页面检查](check.mjs)离线测试两种视口、三个场景及两个方向。[主报告](report.mjs)和[按顺序分组的波动](variation.mjs)分别报告各模式汇总与组间差异。间隔使用相邻变化时间差，首动另列，观察器合并更新不能换算成应用掉帧。
- 不对原版补造拖放。可拖动计时单元直接检查悬浮、桥接、松手与计时连续性，见[实机验证](../README.md)。

## 复测

第 35 轮的 [ambient.py](../probes/ambient.py) 直接调用第 33 轮的 [priority-benchmark.py](../probes/priority-benchmark.py)。只增加一条低频监测线程，在整个测量过程中每秒记录一次整机 CPU 与可用内存，不读取其他应用的身份或内容。[load.mjs](load.mjs)按原有启动顺序复核。启动时间戳精度为整秒，整机统计使用启动记录开始后第 2 秒至结束时刻之前的点，减少前后相邻启动的影响。原有主测量时长、应用调度及选择规则未改。预检仅用于说明外部负载，未用于过滤试验结果。

需要已完成依赖安装的 Windows 开发环境及测试工具。脚本拒绝已有输出目录或与其他进程冲突的测试端口。复测前把代码与受测程序对应起来，使用新目录。示例为已经缓存 Python 依赖的环境。

```powershell
$ev = 'evidence/rust-island-gpu-20261226'
$exe = 'dist/desktop/samewave-island.exe'
$reference = 'evidence/rust-island-alignment-20261213/performance/temp/original/samewave-island.exe'
$dst = "$ev/performance/local-" + (Get-Date -Format 'yyyyMMdd-HHmmss')
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --locked --release --example motion_trace
if ($LASTEXITCODE) { throw '无法构建桌面测量程序' }
$sha = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
uv run --offline "$ev/probes/ambient.py" --reference $reference --candidate $exe --candidate-sha $sha --output $dst --port 17331 --three-way --desktop-motion
if ($LASTEXITCODE) { throw '实测中断，保留本次记录' }
foreach ($step in 'selection','load','coverage','analyze','check','report','variation') {
    node "$ev/performance/$step.mjs" $dst
    if ($LASTEXITCODE) { throw "复核未通过 $step" }
}
```

每个复核步骤要求尚未写过对应产物。完整原始记录中的状态描述应用驱动。还应查看采样复核等独立结果，不能仅以驱动通过标为合格。完整历史见[实验记录](../LEDGER.md)。
