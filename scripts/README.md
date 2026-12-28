# 开发、构建和验证入口

[命令定义](../package.json) · [两款应用](../docs/APP-SPLIT-20261014.md) · [验证指南](../docs/agents/validation.md) · [业务窗口与快捷键](../docs/RUST-HYBRID.md)

## 桌面应用

| 需要 | 入口 |
| --- | --- |
| 构建当前桌面版 | `npm run desktop:build` 在 `dist/desktop/` 生成 `samewave-island.exe`、`samewave-business.exe`、`samewave-workbench.exe`。不生成安装包或性能报告 |
| 构建单项 | `npm run desktop:build:island` 包含助手。`npm run desktop:build:business` 只更新助手。`npm run desktop:build:workbench` 构建独立工作台 |
| 开发 | `npm run desktop:dev` 和 `npm run desktop:dev:island` 先构建助手再启动主岛。`npm run desktop:dev:workbench` 开发工作台，内置模拟服务 |
| 启动发行版 | `.\start-prototype.cmd` 启动两款应用。[启动脚本](start-prototype.ps1)的 `-IslandOnly`、`-WorkbenchOnly` 二选一。`-SourcePort` 指定同一合成来源端口 |
| 选择后端 | 主岛 `-Renderer cpu/auto/gpu` 与助手 `-BusinessRenderer auto/cpu` 独立。`-BusinessIdleMs` 只影响助手保温。完整命令与取值见[运行和构建](../docs/RUST-HYBRID.md#运行和构建) |
| 退出 | `.\stop-prototype.cmd` 调用[退出脚本](stop-prototype.ps1)，只请求当前会话、本目录的发行程序正常退出。助手由主岛回收，另开的 Node 服务由开发终端管理 |

## 网页与测试

| 需要 | 入口 |
| --- | --- |
| 开发工作台或网页对照 | `npm run dev:clinical` 同时开启 Vite 和 Node 合成源。访问 `http://127.0.0.1:1420/workbench.html` 或 `http://127.0.0.1:1420/clinical.html?view=island`。根路径仍是旧横向实验 |
| 已构建网页 | `npm run build` 生成 `dist/workbench`、`dist/island`。`npm run preview` 预览前者的 `/workbench.html`，模拟源可另开 `npm run clinical:server`。已运行桌面工作台时不要再占用同一来源端口 |
| 文档与设计输入 | `npm run instructions:check` 调用[导航检查](check-project-guidance.mjs)。规则见[指令维护](../docs/agents/guidance.md) |
| 常规检查 | `npm run check` 包含文档、单测、Node 协议、前端构建、类型和资源边界。`npm run test:protocol` 只检查 Node 侧。`npm run test:e2e` 使用隔离的 Chrome，证据目录变量为 `ISLAND_E2E_EVIDENCE_DIR` |
| 工作台监听与网页资源 | 构建后可单独运行 `node scripts/qa-demo-frontend.mjs` 或 `node scripts/qa-workbench-port-collision.mjs`。后者需要 Windows 工作台和空闲的 17326、9224。均默认使用全新目录，可传 `ISLAND_QA_OUTPUT=evidence/<任务>/<新轮次>`，已存在的结果目录会被拒绝 |
| 主岛窗口与输入 | [qa-native-rust.py](qa-native-rust.py) 核验稳定 HWND、命中、焦点、连接和生命周期。后端选择与故障注入见[原生复测](../docs/RUST-ISLAND.md#复现对比) |
| 业务工具与资源 | [qa-hybrid.py](qa-hybrid.py) 检查双入口、中文输入、取消、检索、失效、回收、故障和冷暖启动。使用同版主岛和助手的 SHA-256，先看[复测矩阵](../docs/RUST-HYBRID.md#复测) |
| 动效与性能对照 | [网页逐帧比较](rust-parity.mjs) · [归档 Rust 帧回归](rust-parity/verify-hybrid.mjs) · [进程树与桌面采样](compare-island-performance.py) · [GPU 计数器](island_gpu_counters.py) · [观察器](../native-island/examples/motion_trace.rs)。历史数据和 EXE 需另备 |

## 保留的比较路径

- `npm run build:island` 和 `npm run build:workbench` 分别生成网页对照与工作台资源。`npm run desktop:build:legacy` 构建可选 WebView2 参考岛，`-Legacy` 为旧横向实验。`npm run dev:all` 与 `npm run demo:server` 用于对应的浏览器对照。直接运行 `npm run tauri` 在根目录指向历史 Tauri 工程。
- `npm run profile:baseline` 只用于 2026 年 10 月 React 比较夹具，需要本地 Git 包含其历史提交。`rust-native-bench.rs` 与 `rust-performance-reference.rs` 用于共享区域和阴影算法验证，不能代替应用进程树测试。
- [退役脚本](retired/README.md)保留旧版补丁、网页岛 CDP 和定版报告的原始文本。工作台仍可显式启用 9224，当前 Rust 岛不提供 CDP。历史材料的适用版本见[历史索引](../docs/ARCHIVE.md)。
