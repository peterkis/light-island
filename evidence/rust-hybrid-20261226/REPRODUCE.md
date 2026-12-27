# 复现第 36 轮桌面验收

[结果与边界](README.md) · [构建与操作](../../docs/RUST-HYBRID.md) · [测试入口](../../scripts/README.md)

在仓库根目录使用 Windows 上的 PowerShell 7。先安装项目工具链、依赖、Chrome 和 uv。主岛和助手在各自目录固定 Rust 1.101.0，Tauri 参考和工作台沿用 Rust 1.94.0。桌面测试要求本机合成数据、无同名运行实例、端口未占用、显示器解锁并允许交互。等待连续 60 秒空闲再发送输入，不接触其他应用的控件。按顺序运行实机任务。同一目录不作第二轮写入。程序意外终止后的重试使用新的输出名。

## 快速验证

```powershell
npm ci
npm run check
node --test scripts/rust-parity/compare.test.mjs scripts/rust-parity/scope.test.mjs
$ev = 'evidence/rust-hybrid-20261226'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:ISLAND_E2E_EVIDENCE_DIR = [IO.Path]::GetFullPath("$ev/browser-$stamp")
$env:ISLAND_TEST_SOURCE_PORT = '17327'
$env:ISLAND_TEST_LEGACY_PORT = '17328'
$env:ISLAND_TEST_WEB_PORT = '1426'
npm run test:e2e
```

原生构建应使用相同的生成输入。生成器在 Windows 可能改变三份 token 文件的行尾。本轮在生成前保存副本，仅当规范化行尾后内容相同时才恢复原始字节。

```powershell
$env:CARGO_BUILD_JOBS = '1'
foreach ($app in 'business-host','native-island') {
  $m = "$app/Cargo.toml"
  cargo +1.101.0 fmt --manifest-path $m --check
  cargo +1.101.0 test --all-features --locked --manifest-path $m
  cargo +1.101.0 clippy --all-targets --all-features --locked --manifest-path $m -- -D warnings -D clippy::perf
}
cargo +1.101.0 test --all-features --locked --manifest-path native-island/Cargo.toml -- --ignored --test-threads=1
npm run desktop:build
```

工作台和 Tauri 参考测试命令见[工程验证](../../docs/agents/validation.md)。本轮 Tauri 两个工程临时共用 `workbench/src-tauri/target`，未修改全局 Cargo 配置。以下命令均为本机运行方式，远端 CI 未执行。

## 窗口、动效和故障

```powershell
$island = 'dist/desktop/samewave-island.exe'
$business = 'dist/desktop/samewave-business.exe'
$ih = (Get-FileHash $island).Hash
$bh = (Get-FileHash $business).Hash
foreach ($backend in 'gpu','cpu') {
  foreach ($suite in 'functional','readers','expiry') {
    uv run scripts/qa-hybrid.py --island-sha $ih --business-sha $bh --backend $backend --suite $suite --output "$ev/$suite-$backend-$stamp"
    if ($LASTEXITCODE) { throw "$suite $backend" }
  }
}
foreach ($suite in 'faults','workbench') {
  uv run scripts/qa-hybrid.py --island-sha $ih --business-sha $bh --suite $suite --output "$ev/$suite-$stamp"
  if ($LASTEXITCODE) { throw $suite }
}
foreach ($mode in 'default','gpu','drag-cpu','drag-gpu','drag-host-loss','drag-pill-loss','paths','still') {
  uv run --with psutil --with pillow python "$ev/probes/quiet-start.py" $mode "$mode-$stamp"
  if ($LASTEXITCODE) { throw $mode }
}
uv run --with psutil --with pillow python "$ev/probes/portable.py" hybrid37 "portable-$stamp"
uv run --with psutil --with pillow python "$ev/probes/blank-gpu.py" installed "blank-gpu-$stamp"
uv run --with psutil --with pillow python "$ev/probes/blank-controls.py" installed "blank-cpu-$stamp"
uv run --with psutil --with pillow python "$ev/probes/compat-mouse.py" installed "mouse-cpu-$stamp"
```

[窗口驱动](../../scripts/qa-hybrid.py)只记录 QA 标志、数值和进程归属。使用独立来源夹具延迟报告回复，另用真实发行工作台验证双方独立状态。[前台与拖放驱动](probes/quiet-start.py)复用项目的原生测试、保留的后端与静帧测试，以及本轮带底板焦点检查的拖放测试。工作台控制口只在测试启动时开启。

## 离屏与原版像素

需要本机[第 35 轮](../rust-island-gpu-20261226/RELEASE-35.md)的完整时序和原始 PNG。旧证据保持只读。`original` 中的参考图由 [frozen.mjs](probes/frozen.mjs)按捕获清单逐张校验复制。普通源码和应用压缩包没有这些大量临时输入。

```powershell
cargo +1.101.0 build --release --manifest-path native-island/Cargo.toml --locked --features qa
$q = "$ev/temp/hybrid-$stamp.exe"
Copy-Item native-island/target/release/samewave-island.exe $q
cargo +1.101.0 build --release --manifest-path native-island/Cargo.toml --locked
node scripts/rust-parity/verify-hybrid.mjs $q "$ev/frames-$stamp" (Get-FileHash $q).Hash
if ($LASTEXITCODE) { throw 'New frame regression' }
& "$ev/probes/original.ps1" -Binary $q -Label $stamp
```

原版对照使用新的运行编号，保留原始 RED、scope、geometry 和 viewer 输出。完整原版对照只要存在不同像素就会返回 1，不能把生成查看页成功解读成像素相等。以下复核仅对新编号运行，避免覆盖旧派生记录。

```powershell
$base = "$ev/original"
$scopes = Get-Content "$base/scope-$stamp.json" -Raw | ConvertFrom-Json
foreach ($mode in 'classic','standard') {
  $run = $scopes.comparisons.$mode.run
  node evidence/rust-island-20261213/animation/check.mjs $base "$base/temp/$run" "$base/$run-motion.json"
  node evidence/rust-island-pixel-20261213/histogram.mjs $base $run
  node scripts/rust-parity/portable.mjs $base $run "dist/frames-$mode-$stamp.html"
  node scripts/rust-parity/verify-portable.mjs "dist/frames-$mode-$stamp.html" "$ev/portable-$mode-$stamp.json"
}
```

## 同机性能

使用单独的观察器，历史 WebView2 参考和第 35 轮纯 Rust 发行文件都必须通过哈希核验。启动顺序由[对照驱动](../../scripts/compare-island-performance.py)固定。[外层驱动](probes/ambient.py)记录整机负载、DXGI 观察器身份和外部输入。任何被排除的尝试仍留在原记录中。运行时不需要真实网络或医院系统。

```powershell
$web = 'evidence/rust-island-alignment-20261213/performance/temp/original/samewave-island.exe'
$r35 = "$ev/temp/previous/dist/desktop/samewave-island.exe"
cargo +1.101.0 build --manifest-path native-island/Cargo.toml --locked --release --example motion_trace
uv run --with psutil --with pillow python "$ev/probes/ambient.py" --reference $web --candidate $island --candidate-sha $ih --baseline-rust $r35 --port 17331 --output "$ev/common-$stamp" --desktop-motion
if ($LASTEXITCODE) { throw 'Incomplete four-way benchmark' }
foreach ($suite in 'latency','resources') {
  foreach ($backend in 'gpu','cpu') {
    uv run scripts/qa-hybrid.py --island-sha $ih --business-sha $bh --backend $backend --suite $suite --output "$ev/$suite-$backend-$stamp"
    if ($LASTEXITCODE) { throw "$suite $backend" }
  }
}
$summary = "$ev/performance-$stamp"
uv run python "$ev/probes/analyze.py" $summary "$ev/common-$stamp" "$ev/latency-gpu-$stamp" "$ev/latency-cpu-$stamp" "$ev/resources-gpu-$stamp" "$ev/resources-cpu-$stamp"
uv run python "$ev/probes/report.py" $summary
node "$ev/probes/report-check.mjs" $summary
```

业务窗口的首次输入、已有窗口、第二窗口和保温重开分别计时。PDH 资源采集另起一轮，包含常驻、回答、检索、双窗口、长列表、保温和回收。`--smoke` 不进入正式统计。测试时临时目录和浏览器资料均指向本轮新建目录，命令行中的 `--offline`、`--with psutil --with pillow` 根据本机 uv 缓存情况使用。

### 合并两轮

分别用不同目录执行两轮。应用、设备、WebView2 版本和测试条件必须匹配。第一轮业务窗口先 GPU 后 CPU，第二轮反向。两轮共计 800 次首字符观测。合并脚本验证单轮报告所引用的原始文件哈希，再重算全部分位数。资源段按每轮实测独立统计，业务窗口的两次段均值再取平均。不要在已有结果目录直接重写派生文件。

```powershell
$report = "combined-$stamp"
uv run python "$ev/probes/pool.py" performance37 performance37-repeat $report
uv run python "$ev/probes/report.py" "$ev/$report"
node "$ev/probes/report-check.mjs" "$ev/$report"
```

当前两轮结果为[首轮](performance37/README.md)和[复测](performance37-repeat/README.md)，合并见[完整报告](performance/README.md)。应用压缩包只包含交付程序、说明和许可。主岛与原版的逐帧查看页和独立性能图表单独放在本机 `dist`。

本轮用[汇总核验](probes/verify37.py)核对交付清单、二进制、测试结果和两个采样批次。另用[独立页面生成器](probes/standalone.mjs)从合并数据制作可直接复制的 HTML，用[离线检查器](probes/check-standalone.mjs)核对 1,280、390 和 350 像素视口。两份脚本按当前记录命名，复用时需指向新的输出目录，原有结果不覆盖。
