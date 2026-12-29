# 历史与恢复

现行入口见[文档索引](README.md)。旧界面、先前的技术栈与历史流程保留在本地 Git 提交 `6b740d39b130cafe7babd09c9e75b8888cd57a1c`。可用 `git show 6b740d3:docs/ARCHIVE.md` 查阅之前的索引，或用 `git archive -o ../samewave-before.zip 6b740d3` 将该版本导出到独立路径。请保持现行工作区不变。

当时的独立图形工作台、WebView2 参考版本、Tauri、React、TypeScript、Vite、Node.js、浏览器验证和重放脚本均已退役。保留下来的 Rust 模拟服务只在测试中显式运行。旧研究、旧命令、当时的安装包说明和时序结论仅适用于对应版本。

## 不可改写的设计原件与研究

- [Windows 灵动岛 UI UX 设计规范 v1.0](Windows%20灵动岛%20UI%20UX%20设计规范%20v1.0.md)
- [报告阅读设计原件](protype/灵动岛%20·%20检验报告阅读（阅后即焚）.html)及[开发原文](protype/灵动岛「检验报告阅读」开发文档（Agent%20可读版）.md)
- [场景蓝图](prd/Clinical-Island-Scenarios.md)、[研究](prd/Clinical-Island-Global-Research-20261002.md)、[设计续作输入](prd/Clinical-Island-Free-Plan-Continuation-20261002.md)

原件中包含的代码、流程和动效建议不用于构建或启动。原始资料和既有证据不会因当前项目边界变化而改写。

## 历史测量

[第 35 轮主岛](../evidence/rust-island-gpu-20261226/performance/gpui35-final01/BENCHMARK.md) · [第 36 轮业务宿主](../evidence/rust-hybrid-20261226/performance36/README.md) · [第 37 轮业务宿主](../evidence/rust-hybrid-20261226/performance/README.md) · [迁移前的文档与验证整理](../evidence/guidance-retirement-20261227/README.md)

这些记录保留旧版的实际范围、限制和失败尝试。旧证据中的相对源码引用应在其生成版本下阅读。当前版本的验证记录见[纯 Rust 迁移](../evidence/pure-rust-20261228/README.md)。
