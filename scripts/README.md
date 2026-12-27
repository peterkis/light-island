# 开发、验证与 QA 脚本入口

命令定义以 [package.json](../package.json) 为准；职责见 [两应用拆分](../docs/APP-SPLIT-20261014.md)，按改动选择检查见 [验证指南](../docs/agents/validation.md)。

| 需要 | 入口 |
| --- | --- |
| 浏览器临床工作台/岛预览 | `npm run dev:clinical`，在 1420 打开对应 HTML；开发模拟源为 Node 适配器 |
| 独立原生开发 | `npm run desktop:dev:island`、`npm run desktop:dev:workbench`；工作台内置来源服务，岛不再创建 studio |
| 发布产物 | `npm run desktop:build` 将主岛、按需助手和工作台放到 `dist/desktop`。`npm run desktop:build:island` 包含助手，`npm run desktop:build:business` 可单独重建助手 |
| 已构建程序启动 | `start-prototype.cmd` 或 `scripts/start-prototype.ps1`，支持 IslandOnly / WorkbenchOnly / Legacy / SourcePort / Renderer / BusinessRenderer / BusinessIdleMs |
| 整套退出 | `stop-prototype.cmd` 调用[退出脚本](stop-prototype.ps1)，对当前会话、本目录发行程序请求正常关闭。按需助手随主岛退出。单独退出使用各应用自己的退出入口 |
| Rust 原生岛 | [原生构建、动效对照和桌面 QA](../docs/RUST-ISLAND.md) · `npm run desktop:build:island` |
| 业务窗口、进程回收、性能 | [操作和复测](../docs/RUST-HYBRID.md) · [窗口实测脚本](qa-hybrid.py) · [四组对照](compare-island-performance.py) · [逐帧回归](rust-parity/verify-hybrid.mjs) |
| 液态拖放核验 | [固定输入轨迹](../evidence/rust-island-gpu-20261226/probes/tether.cjs) · [Windows 拖放与双窗口回退](../evidence/rust-island-gpu-20261226/probes/tether_native.py) · [比较范围与复现命令](../evidence/rust-island-gpu-20261226/README.md) |
| Windows 三版性能对照 | [采样和验证](../docs/RUST-ISLAND.md#三版实机性能对照) · [进程树与输入区域](compare-island-performance.py) · [GPU 计数器](island_gpu_counters.py) · [受控桌面测量](../native-island/examples/motion_trace.rs) |
| 原版对照 | [rust-parity.mjs](rust-parity.mjs) 采集与比较，历史 Tauri EXE 由 `npm run desktop:build:legacy` 独立构建 |
| 轻量导航/输入校验 | [项目指令维护](../docs/agents/guidance.md) · `npm run instructions:check` → [check-project-guidance.mjs](check-project-guidance.mjs) |
| 已接线的前端检查 | `npm run check`；Windows [CI](../.github/workflows/validate.yml) 使用同一命令 |
| 浏览器回归 | `npm run test:e2e`；新的 `ISLAND_E2E_EVIDENCE_DIR` 输出，不能改写历史结果 |
| 来源协议、包依赖 | `npm run test:protocol`、`npm run bundle:check`；协议 Node 夹具不替代 Rust test |
| 自有原生进程管理 | [optimization-qa.ps1](optimization-qa.ps1)；按 PID、启动时间、EXE/端口归属管理 |
| 视觉、屏幕、点击/焦点 | [qa-uiux-visual-native.mjs](qa-uiux-visual-native.mjs)、[qa-click-native.mjs](qa-click-native.mjs)、[qa-reader-focus.ps1](qa-reader-focus.ps1) |
| 拆分应用与生命周期 | [qa-app-split-native.mjs](qa-app-split-native.mjs)；参数和证据字段以脚本及 [split 说明](../docs/APP-SPLIT-20261014.md) 为准 |

当前原生岛无 CDP 端口。表中旧的 CDP 脚本供历史 WebView 版本使用。正常 EXE 运行不需要 Node。`dev:all`/`demo:server` 是 legacy 浏览器对照命令，不能作为当前两 EXE 的运行依赖。QA 端点显式开启且仅连接自有隔离 profile；脚本运行前确认当前参数和输出目录，不批量执行历史一次性补丁脚本。

本项目仅为合成只读原型；真实身份、医院接入、持久交付和完整 Windows/设备验收不由这些脚本证明。
