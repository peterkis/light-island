# 同频灵动岛文档

从[项目首页](../README.md)进入。当前产品是一款应用，提供主岛、来源窗口和两种业务窗口。开发者可另外启动无界面模拟服务。

| 需要解决的问题 | 入口 |
| --- | --- |
| 如何使用、启动、退出 | [便携使用指南](PORTABLE.md) |
| 当前目标与范围 | [路线规划](ROADMAP.md) · [领域术语](../GLOSSARY.md) |
| 主岛、按需宿主与故障恢复 | [架构](RUST-HYBRID.md) · [常驻和保温决策](adr/0001-resident-island-on-demand-windows.md) · [统一 Rust 的决策](adr/0002-rust-only.md) |
| 来源、模拟和授权 | [模拟服务](MOCK-SOURCE.md) · [状态归属和阅读失效](agents/architecture.md) |
| 动效、几何和帧对照 | [渲染与回放](RUST-ISLAND.md) · [原生窗口约束](agents/ui-native.md) |
| 开发与检查 | [协作指引](../AGENTS.md) · [开发规范](../CODING_STANDARDS.md) · [验收指南](agents/validation.md) |
| 文档、清理和历史 | [文档维护](agents/guidance.md) · [发布与清理](agents/publication-cleanup.md) · [历史索引](ARCHIVE.md) |
