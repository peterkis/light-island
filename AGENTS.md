# Samewave Island · Windows 合成原型

本仓库只交付灵动岛。默认构建两个 Rust 程序，日常启动只运行主岛。模拟服务和验证工具只供开发测试。先读 [文档索引](docs/README.md) 中与任务相关的部分。

## 工作边界

- `native-island/` 负责常驻主窗口、计时截止点、快捷键、通知、授权、岛内快览和来源窗口。默认 CPU，保持 GPU 可选及同窗回退。
- `business-host/` 只由用户主动打开工具时按需启动。两个工具共享一个 GPUI Kit 宿主，保留原生兼容路径。关窗即销毁旧会话，保温只保留空白资源。
- `mock-source/` 只提供本机合成数据。只读查看端不能改场景或授权。不得接入医院端点，写回确认，使用真实资料或宣称临床可用。
- 保留原始设计、历史证据和无关改动。新结果写入独立的 `evidence/<任务>-<日期>/`。发布和清理限定在用户授权内。

## 改动和验证

使用根目录的 Rust 工具链和锁文件。可以自行运行和重试相关本地合成检查。报告失败、跳过和设备限制。

| 改动 | 首选检查 |
| --- | --- |
| 文档、资源或构建入口 | `cargo xtask verify`，参考[文档维护](docs/agents/guidance.md) |
| 来源、权限或阅读 | 按[生命周期](docs/agents/architecture.md)核查所有查看位置，运行 `cargo test --locked --workspace --all-features` |
| 动效、输入和窗口 | 阅读[窗口规则](docs/agents/ui-native.md)，运行相关单测、逐帧回放和 Windows 实机检查 |
| 打包与退出 | `cargo xtask package` 和[原生验收](docs/agents/validation.md)，只操作本次拥有的进程 |
| 发布或清理 | [范围与记录](docs/agents/publication-cleanup.md) |

## Code Review Rules

检查撤权、修订、删除、断线、超期和迟到响应是否清掉全部旧内容。在线空目录必须保持空。检查通知抢焦点、主 HWND 重建、命中区域交接、动效减弱、宿主提前启动与敏感会话复用。离线帧、窗口消息和实际输入分开记录。其余约定见[开发规范](CODING_STANDARDS.md)。
