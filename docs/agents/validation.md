# 按改动选择验证与证据

[命令定义](../../package.json) · [工作流](../../.github/workflows/validate.yml) · [脚本入口](../../scripts/README.md) · [阅读边界](architecture.md#每个查看位置都要验证)

## 选择检查

| 改动 | 需要核实什么 |
| --- | --- |
| 规则、说明、规划或索引 | `npm run instructions:check`。改检查器时加负例测试和类型检查。纯文档无需重建 Rust |
| TypeScript、React、Node 或综合候选 | `npm run check` 包含文档和设计输入检查、单测、Node 协议夹具、前端构建、类型及资源边界。交互另跑 `npm run test:e2e` 或列出匹配的相关用例 |
| 原生岛、业务窗口或共享消息 | 运行[两项 Rust 检查和桌面复测](../RUST-HYBRID.md#复测)。主岛硬件测试与逐帧比较器按[原生指南](../RUST-ISLAND.md#复现对比)另跑。共享协议变更同时验证两端 |
| 工作台或共享 Tauri 代码 | 对应 Cargo 测试和 Clippy。检查 `src-tauri/` 中的共享代码是否也被 Rust 主岛使用。变更协议时对照同一来源夹具，`npm run test:protocol` 只运行 Node 一侧 |
| 打包、启动和关闭 | `npm run desktop:build` 生成三个 EXE。测试两款应用单独与联合启动、次序、重复启动、正常退出、崩溃、重连、端口占用和协议不兼容。确认业务宿主按需启动并随主岛退出 |
| 性能 | 使用同机同配置、同一操作与实际后端，限定改动热路径。原版、Rust CPU/GPU 和新版本只比较共有动作。业务窗口单列 |

当前 Windows CI 有三个任务。`check` 运行 `npm run check`、逐帧比较器测试和生成 token 的 Git 差异检查。`native-island`、`business-host` 分别运行格式、测试、Clippy 与 Release 构建。浏览器交互、两项 Tauri 检查、完整打包、真实 GPU 与桌面验收按需另跑。CI 文件存在不证明某次远端运行成功。

工作台与可选 WebView2 参考岛分别使用下面的清单。先构建对应网页资源，按实际影响选择一项或两项。

```powershell
cargo test --manifest-path workbench/src-tauri/Cargo.toml --lib --release --locked
cargo clippy --manifest-path workbench/src-tauri/Cargo.toml --all-targets --all-features --locked -- -D warnings -D clippy::perf
cargo test --manifest-path src-tauri/Cargo.toml --lib --release --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features --locked -- -D warnings -D clippy::perf
```

构建内存不足时保存失败日志，检查系统提交量与本次任务并发，必要时用 `CARGO_BUILD_JOBS=1` 串行重试。不要停止无关进程或改全局设置。

## 浏览器与夹具

- [Playwright](../../playwright.config.ts)使用安装的 Chrome 与隔离配置，默认不复用服务。用 `ISLAND_TEST_SOURCE_PORT`、`ISLAND_TEST_LEGACY_PORT`、`ISLAND_TEST_WEB_PORT` 隔离测试端口。`ISLAND_E2E_EVIDENCE_DIR` 指向新目录。
- 测试与会写 token 或源码的构建串行执行，避免 Vite 热重载污染时序。虚拟时钟在初始化前安装，等到连接和场景真正就绪后推进时间。验证短延迟时，用[受控悬停测试](../../tests/hover-regression.spec.ts)的真实鼠标事件和明确时钟边界，避免把跨进程调度时间算作悬停时长。报告场景用专用重播或 variant，普通 S04 未必创建阅读会话。
- 筛选用例前先用 `node node_modules/@playwright/test/cli.js test --list` 核实匹配。报告实际数量，分段通过和一次全量通过分别记录。保留失败与旧断言的处理依据。
- 浏览器中模拟出的桌面实验目标只证明协议与隔离。工作台的预览帧回调、网页几何与 Chrome 截图不能代替 Win32 窗口和桌面合成证据。

## 自有原生 QA

| 被测对象 | 入口与约束 |
| --- | --- |
| Rust 主岛 | [qa-native-rust.py](../../scripts/qa-native-rust.py) 用显式 `--qa-native` 数值诊断及自有合成工作台。主岛无 CDP。验证默认 CPU、实际 GPU、同窗回退、焦点、命中、来源窗口可见与计时 |
| 按需业务宿主 | [qa-hybrid.py](../../scripts/qa-hybrid.py) 先核对主岛与助手哈希。`functional`、`readers`、`expiry`、`latency`、`resources` 可指定 `--backend gpu` 或 `--backend cpu`。`workbench`、`faults` 从 GPU 路径启动 |
| 原型工作台 | `--qa-control` 才开启 HTTP 测试接口。`--qa-cdp` 仅在需要调试工作台网页时使用 9224。[端口冲突测试](../../scripts/qa-workbench-port-collision.mjs)验证拒绝连接其他本地服务和拒绝错误启动 |
| 历史参考岛 | 单独构建的旧 WebView2 程序可显式启用 9223。仅在原版对照时使用。[旧脚本](../../scripts/retired/README.md)已归档，不能用来启动或验收当前主岛 |

- 先查 EXE 路径和哈希、PID、启动时间、父子关系与端口归属。只操作本次任务的测试窗口、合成背景和隔离配置。端口被占用时停止该项准备或改用允许的空闲端口，不关闭未知程序。
- 真实键鼠和屏幕取样须在已解锁且空闲的交互桌面上执行，确认[会话状态](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/ns-wtsapi32-wtsinfoex_level1_w)与实际前台归属。通知测试中禁止重新聚焦来掩盖问题。离屏对照可独立运行。见[既往准备失败与复测](../../evidence/main-baseline-20261227/README.md#主工作树验收)。
- 检查灰色底板残留、边缘亮线和空 S0 悬停时，分别核实合成背景、真实窗口样式、抗锯齿余量与命中区域。记录生效动效和实际后端。有限截图不能证明连续呈现。
- 结束后核实自有程序、助手、背景和监听已释放。强制退出不等于正常清理。首次失败、复测和未运行项分别保留。

## 性能与证据

每轮使用全新 `evidence/<任务>-<日期>/`，记录环境、候选、构建和 EXE 哈希、命令及结果。仅本机的编译缓存、临时配置与大体积中间数据放在该轮 `temp/`。历史输入、截图、日志与失败记录不改写。

- 常驻先核实助手尚未启动。按需阶段统计灵动岛及助手进程树，工作台和它的 WebView2 子进程另计。列出采样时长、CPU 时间、工作集、私有提交和实际图形路径。历史可执行文件和原始帧并不随源码检出分发。
- 区分冷启动、保温期间新开、已有窗口复用及第二扇窗口。首次可输入以首个字符进入编辑框为准，不能用进程启动、创建窗口或获得焦点代替。输出、长列表、关窗和保温结束分别采样。
- 只将符合断言的已执行项目记为 PASS。区分准备失败、真实失败、修复后通过、部分覆盖、跳过和未运行。单机结果不外推 Windows 10、多屏热插拔、物理混合 DPI、触摸、Narrator、120 Hz 或逐帧 DWM 验收。合成检查不能证明真实临床可用性。
