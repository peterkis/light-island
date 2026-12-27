# 2026-12-27 · 本地 main 基线

[使用说明](../../README.md) · [文档索引](../../docs/README.md) · [架构决策](../../docs/adr/0001-resident-island-on-demand-windows.md) · [第 37 轮实测](../rust-hybrid-20261226/README.md)

将 CPU 常驻的 Rust 岛与按需业务宿主设为本地桌面基线。原项目目录为 `D:\Projects\island-protype`。工作台保留独立模拟和预览职责。旧 WebView2 桌面程序退出常规交付目录，按需构建的历史参照、工作台需要的共享资源和既有证据保留。

## 合并起点

Git for Windows 无法将历史文件 `evidence/rust-island-gpu-20261226/tether/com1.json` 放入索引。保留原始内容和内部标签，在本目录收录[可跨平台检出的副本](tether-com1.json)，SHA-256 为 `143e8cb71f8fbdafd16ecd54b923d976a035b897325b9afc572594f9eeda4d7b`。没有关闭 Git 的路径保护。

[起点清单](before.json)记录了本地分支、远端只读查询、未提交范围、媒体摘要、两个目录中的产物和原始校验值。两个工作树起点同为 `685f09a`。本地和远端 main 从 `b57c8f1` 起步。主目录未跟踪的媒体目录不纳入合并。未发布远端 PR，未修改远端分支或触发远端 CI。

合并前重新校验了[源文件与交付物清单](../rust-hybrid-20261226/hybrid37-tree.json)的 132 条记录、[验收回执](../rust-hybrid-20261226/verification37.json)中的 55 个摘要以及交付包和三份程序。性能和动效数字来自同一版[历史测量](../rust-hybrid-20261226/performance/README.md)，本次不作为新的性能测量。先前严格像素比较仍有差异。

2026-12-13 的只读证据保留文件末空行和两份旧脚本中的行尾空格。其原始补丁也按证据保存。常规源码仍执行 Git 空白检查。首次导入保留测量脚本字节，随后单独规范化四个脚本的文件末尾。
