# 历史索引与退役范围

[回到现行文档](README.md) · [演进方向](ROADMAP.md) · [启动与构建](../README.md)

这里的研究、一次性交付说明和阶段报告只描述各自当时的版本。原始路径、内容、失败记录和未测项保留。正文中的“当前”“下一步”“默认”和旧命令仅在对应历史上下文有效。原 README 的旧体验步骤可用 `git show 6c8157f:README.md` 查阅。

## 已退役的计划与实现说明

| 历史文件 | 保留用途 | 现行依据 |
| --- | --- | --- |
| [候选研究](01-research.md)、[最初验收与下一步](02-validation.md) | 早期胶囊、主题、回执实验与选型 | [演进方向](ROADMAP.md) |
| [旧 UI 规范](Dynamic-Island-UI-Spec.md)、[U 形刘海](NOTCH-MOTION-UPDATE.md)、[悬停修复](HOVER-STABILITY-FIX.md)、[展开与关闭修复](CLICK-FLICKER-FIX.md) | 160×34、540 ms、横向通知和旧版画布事故 | [当前 UI 与窗口约束](agents/ui-native.md) |
| [场景蓝图](prd/Clinical-Island-Scenarios.md)、[增补研究](prd/Clinical-Island-Global-Research-20261002.md)、[Figma 续作清单](prd/Clinical-Island-Free-Plan-Continuation-20261002.md) | 场景由来与设计研究。保留输入原文，不将研究建议、医院接入或设计稿续作视为开发排期 | [当前范围](ROADMAP.md) |
| [早期临床实现](CLINICAL-IMPLEMENTATION.md)、[早期动效恢复](CLINICAL-MOTION-RESTORE.md) | Tauri 岛的静态回退、旧几何与试验台形态 | [应用边界](APP-SPLIT-20261014.md) |
| [UI/UX 首次适配](UIUX-V1-IMPLEMENTATION.md)、[接续记录](UIUX-V1-CONTINUATION.md)、[视觉修复](UIUX-REFINEMENT-20261013.md)、[动效恢复](MOTION-RESTORE-20261013.md) | 网页与 WebView2 的动画策略、截图和已知限制 | [设计输入](README.md#设计输入与当前适配) · [原生实现](RUST-ISLAND.md) |
| [检验阅读早期实现](LAB-READER-IMPLEMENTATION.md)、[PR 1 修复记录](PR1-REVIEW-20261011.md) | 网页阅读器、焚毁效果和当时的失效案例 | [各阅读位置](agents/architecture.md#每个查看位置都要验证) |
| [TypeScript 与 React 优化](TYPESCRIPT-REACT-OPTIMIZATION.md)、[Rust 内核优化](RUST-PERFORMANCE-OPTIMIZATION.md) | 早期网页和局部算法测量，结果只适用于对应基线 | [验证与性能口径](agents/validation.md) |

## 桌面基线与测量

| 时间与版本 | 可查依据 | 解释范围 |
| --- | --- | --- |
| 2026-10 初次拆分 | [拆分记录](../evidence/app-split-20261013/RESULTS.json) · [复盘与迁移](retrospectives/README.md) | 旧双 WebView2 程序。角色分离保留，原生岛调试方法已更换 |
| 第 35 轮 | [主岛与液态交互](../evidence/rust-island-gpu-20261226/README.md) · [后端取舍](../evidence/rust-island-gpu-20261226/BACKEND.md) | 主岛 CPU 和 GPU 两条路径。该版没有当前业务宿主 |
| 第 36 至 37 轮 | [混合版测量](../evidence/rust-hybrid-20261226/README.md) · [性能数据](../evidence/rust-hybrid-20261226/performance/README.md) · [复测条件](../evidence/rust-hybrid-20261226/REPRODUCE.md) | 同机共有动作与业务窗口独有动作分开。原版像素差异保留。`dist/samewave-island-hybrid37-windows-x64.zip` 和 `dist/samewave-island-hybrid37/` 仅用于本机历史回看 |
| 2026-12-27 本地整合 | [主工作树核验](../evidence/main-baseline-20261227/README.md#主工作树验收) · [清理记录](../evidence/main-baseline-20261227/README.md#清理与核验) | 记录发布前的本地状态，报告中的分支、哈希和未推送状态只对当时有效 |
| 合并基线 `6c8157f` | [PR 3](https://github.com/peterkis/light-island/pull/3) · [检索目录](../native-island/src/state/catalog.rs) · [来源窗口](../native-island/src/reader_window.rs) | 已包含空来源目录、独立快照过期和隐藏启动后显式打开来源窗口的修复。旧第 37 轮 ZIP 不含这批修复 |

## 兼容入口

- `src-tauri/` 中的 WebView2 参考岛退出常规交付。`npm run desktop:build:legacy` 另建 `samewave-island-legacy.exe`，不带参数运行时使用历史临床入口。`-Legacy` 经主岛转交该参考程序并启用横向通知实验，需要已构建的主岛、参考程序及对应的旧版工作台模式。旧实验默认 17321，当前来源默认 17322。
- 历史岛显式 `--qa-cdp` 使用 9223。`--hover-diagnostics`、逐帧区域 IPC、旧 studio 和横向模拟回执只在各自的参考路径解释。当前 Rust 主岛使用 `--qa-native` 诊断，无 CDP。
- `npm run dev:all`、`npm run demo:server` 和网页 `index.html` 支持旧横向实验。`clinical.html` 仍用于视觉和协议对照，`workbench.html` 是工作台入口。原型工作台与历史参考的保留范围见[脚本索引](../scripts/README.md)。
- [历史脚本归档](../scripts/retired/README.md)保存一次性补丁、旧 WebView2 实验和定版报表的原始内容。仍用于本机工作台与网页资源校验的脚本已保留在[现行入口](../scripts/README.md)。
