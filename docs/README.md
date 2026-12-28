# 项目文档索引

桌面采用 **CPU 常驻 Rust 主岛 + 按需共享业务宿主**。工作台是另一款应用，负责本机合成来源和独立预览。按任务进入下表。旧版实现、研究计划与阶段验收统一从[历史索引](ARCHIVE.md)查阅。

## 当前入口

| 我需要做什么 | 先读 | 继续查 |
| --- | --- | --- |
| 运行、联调、关闭应用 | [快速开始](../README.md) | [启动、端口和目标](APP-SPLIT-20261014.md) · [命令与脚本](../scripts/README.md) |
| 判断功能应该放在哪里 | [演进方向](ROADMAP.md) | [术语](../GLOSSARY.md) · [ADR 0001](adr/0001-resident-island-on-demand-windows.md) |
| 修改计时、来源协议、对象授权或报告 | [状态与阅读边界](agents/architecture.md) | [两应用接口](APP-SPLIT-20261014.md) · [本机样例与在线检索](RUST-HYBRID.md#数据从哪里来) |
| 修改快捷键、业务窗口、GPU 或回退 | [混合架构与操作](RUST-HYBRID.md) | [主岛与业务宿主](RUST-HYBRID.md#主岛与业务宿主) · [复测](RUST-HYBRID.md#复测) |
| 修改主岛轮廓、交互、动效、窗口或焦点 | [UI 与原生约束](agents/ui-native.md) | [原生岛代码定位](RUST-ISLAND.md#代码定位) · [逐帧对照](RUST-ISLAND.md#复现对比) |
| 选择测试、性能对照或收集证据 | [验证指南](agents/validation.md) | [检查命令](../scripts/README.md) · [历次测量](ARCHIVE.md#桌面基线与测量) |
| 评审、发布、分支或磁盘清理 | [审查标准](../CODING_STANDARDS.md) | [发布与清理](agents/publication-cleanup.md) · [复盘主题](retrospectives/README.md) |
| 维护项目指令和文档 | [根指令](../AGENTS.md) | [维护指南](agents/guidance.md) · [本轮核对](../evidence/guidance-retirement-20261227/README.md) |

## 设计输入与当前适配

- [Windows 灵动岛 UI/UX v1.0](<Windows 灵动岛 UI UX 设计规范 v1.0.md>) 是临床视觉与网页 token 的设计输入。主岛用 Rust 绘制，新增液态拖放和减弱动效按[原生约束](agents/ui-native.md)核验。网页预览只作为对应场景的参照。
- [检验报告场景](<protype/灵动岛「检验报告阅读」开发文档（Agent 可读版）.md>)与[参考 HTML](<protype/灵动岛 · 检验报告阅读（阅后即焚）.html>)保留原貌。当前无水印，Rust 清除快览保留限时、遮挡和勾选反馈，火焰与烧蚀绘制不在迁移范围。检索窗口按自身阅读预算处理。
- 设计输入由指令检查核对原始哈希。业务规则或实现差异写在所属专题，不改写设计输入、旧报告和原始验证记录。新增现行专题加入本表，退役的文档在[历史索引](ARCHIVE.md)列出替代入口。
