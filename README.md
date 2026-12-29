# 同频灵动岛

同频是一款 Windows x64 桌面原型。常驻主岛负责计时和通知，第一次打开 AI 问答或检验报告检索时才启动业务宿主。两个业务窗口可以同时使用。所有场景使用虚构资料，问答是本地检索演示。

## 运行

使用便携包时，完整解压后双击 `samewave-island.exe`，保持 `samewave-business.exe` 在同一目录。使用源码时，在 Windows 安装 Rustup、MSVC C++ 构建工具和 Windows SDK，进入仓库根目录运行以下命令。

```powershell
cargo xtask start
```

| 操作 | 结果 |
| --- | --- |
| Ctrl+Alt+Space | 打开消息中心 |
| Ctrl+Alt+Q | 打开 AI 问答，试问“如何拖出计时器” |
| Ctrl+Alt+L | 打开检验报告检索，试搜“血常规”或“DEMO-1200” |
| 中键点击主岛或右键点击托盘图标 | 打开菜单，快捷键冲突时仍可从菜单进入 |
| 在紧凑状态拖动计时器 | 拖离后停放，再靠近主岛，看到液桥时松手归并 |
| 托盘菜单中的“退出同频” | 退出主岛和它启动的业务宿主 |

主岛默认用 CPU。运行 `cargo xtask start --renderer=auto` 可在下一次启动时优先使用 GPU。业务窗口独立选择 GPU 或 Win32 兼容后端。完整操作和参数见[便携使用指南](docs/PORTABLE.md)。

## 开发

| 命令 | 用途 |
| --- | --- |
| `cargo build --locked --release` | 构建主岛和按需宿主 |
| `cargo xtask stop` | 只退出当前工作区 Release 路径下的主岛 |
| `cargo run --locked -p samewave-mock` | 显式启动[无界面模拟服务](docs/MOCK-SOURCE.md)，不随产品启动或分发 |
| `cargo test --locked --workspace --all-features` | 验证四个工作区成员 |
| `cargo xtask verify` | 核对 Windows 依赖、文档入口、设计输入和回放夹具 |
| `cargo xtask package` | 在 `dist/` 生成带校验清单和许可说明的便携目录与 ZIP |

根目录固定 Rust 1.101.0。首次构建需要获取锁定的依赖，内存紧张时可先执行 `$env:CARGO_BUILD_JOBS='1'`。运行便携包无需安装开发工具，需要 Windows 系统组件和 Visual C++ x64 运行库。仓库中的原始设计文件和历史证据不参与产品构建。

[文档索引](docs/README.md) · [规划](docs/ROADMAP.md) · [术语](GLOSSARY.md) · [验证](docs/agents/validation.md) · [迁移记录](docs/ARCHIVE.md)
