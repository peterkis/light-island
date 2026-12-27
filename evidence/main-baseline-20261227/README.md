# 2026-12-27 · 本地 main 基线

[使用说明](../../README.md) · [文档索引](../../docs/README.md) · [架构决策](../../docs/adr/0001-resident-island-on-demand-windows.md) · [第 37 轮实测](../rust-hybrid-20261226/README.md)

将 CPU 常驻的 Rust 岛与按需业务宿主设为本地桌面基线。原项目目录为 `D:\Projects\island-protype`。工作台保留独立模拟和预览职责。旧 WebView2 桌面程序退出常规交付目录，按需构建的历史参照、工作台需要的共享资源和既有证据保留。

## 合并起点

Git for Windows 无法将历史文件 `evidence/rust-island-gpu-20261226/tether/com1.json` 放入索引。保留原始内容和内部标签，在本目录收录[可跨平台检出的副本](tether-com1.json)，SHA-256 为 `143e8cb71f8fbdafd16ecd54b923d976a035b897325b9afc572594f9eeda4d7b`。没有关闭 Git 的路径保护。

[起点清单](before.json)记录了本地分支、远端只读查询、未提交范围、媒体摘要、两个目录中的产物和原始校验值。两个工作树起点同为 `685f09a`。本地和远端 main 从 `b57c8f1` 起步。主目录未跟踪的媒体目录不纳入合并。未发布远端 PR，未修改远端分支或触发远端 CI。

合并前重新校验了[源文件与交付物清单](../rust-hybrid-20261226/hybrid37-tree.json)的 132 条记录、[验收回执](../rust-hybrid-20261226/verification37.json)中的 55 个摘要以及交付包和三份程序。性能和动效数字来自同一版[历史测量](../rust-hybrid-20261226/performance/README.md)，本次不作为新的性能测量。先前严格像素比较仍有差异。

2026-12-13 的只读证据保留文件末空行和两份旧脚本中的行尾空格。其原始补丁也按证据保存。常规源码仍执行 Git 空白检查。首次导入保留测量脚本字节，随后单独规范化四个脚本的文件末尾。

## 候选验证

| 检查 | 本机结果 |
| --- | --- |
| `npm run check` | 261 个测试、95 个来源案例、类型检查、两套前端构建和资源边界通过。生成文件核对内容后保留初始换行 |
| 逐帧比较器 | 两个测试文件共 4 项通过 |
| [隔离 Chrome 回归](chrome01/playwright-results.json) | 一次完整运行，109 项通过，跳过、重试后通过和失败均为 0 |
| 纯 Rust 岛与业务宿主 | Rust 1.101.0。主岛 188 个单测和 1 个集成测试通过，另跑两个默认忽略的 D3D11 硬件测试通过。助手 11 项通过。两者 fmt、Clippy 通过 |
| 工作台及 WebView2 参照 | Rust 1.94.0。工作台 15 项、历史岛 21 项通过，Clippy 通过。增量缓存硬链接回退到复制有编译器告警 |
| [CPU 兼容窗口](functional-cpu/results.json) | 发行版通过输入、取消、检索、失焦遮挡、双窗隔离、重开与回收检查 |

本次沿用核验过的 release EXE。三个构建目录内的主程序与 `dist/desktop` 逐项同哈希。本次没有重新链接发布包。原始测速脚本的尾空行、少数混合换行和已验证文件在本机 `temp/hybrid37-inputs/` 留存。首个本地导入提交为 `eb9295e`。

## 保留范围

[本地原始数据清单](preserve.json)按相对路径、文件数、逻辑字节、修改时间记录迁移对象。原始帧与本地日志受 Git 忽略，不能从单独的源码克隆恢复。[旧交付物清单](history.json)记录 122 份文件的归档回读结果。旧版对照页、视频、说明与相应程序保存为本机 `temp/historical-viewers.tar.zst`。可用 Python 3.14 的 `tarfile` 读取。19 份旧安装压缩包所含 EXE 均有相同 SHA-256 的保留副本。当前便携包留在 `dist/`。
