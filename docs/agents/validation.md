# Windows 构建与验收

## 环境

在 Windows x64 上安装 Rustup、Visual Studio C++ 生成工具和 Windows SDK。使用 [Rust 1.101.0](../../rust-toolchain.toml) 和[统一锁文件](../../Cargo.lock)。应用依赖 Windows 的 Win32、字体、图像和图形接口。便携运行环境另见[导入组件](../PORTABLE.md#运行环境)。开发机需要 MSVC 链接器、资源编译器和系统着色器编译支持。可用 `$env:CARGO_BUILD_JOBS='1'` 降低编译并发。首次联网获取依赖后可设置 `$env:CARGO_NET_OFFLINE='true'` 离线验证。

在根目录按需运行以下检查。测试工具通过 [Cargo 别名](../../.cargo/config.toml) 调用。

```powershell
cargo fetch --locked --target x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo xtask verify
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings -D clippy::perf
cargo build --locked --release
cargo xtask package
```

默认成员只有主岛和业务宿主。开发工具和模拟服务显式选择。用 `cargo tree --locked --workspace --all-features --target x86_64-pc-windows-msvc` 检查实际依赖。跨平台锁文件还保存其他平台的条件依赖。例如 `gpui-fast-apple` 和 `gpui_platform_apple` 引用的 `notify-rust` 条目列出 `tauri-winrt-notification`。这条路径没有进入本项目的 Windows 编译图。

## 必须在本机单独运行的测试

```powershell
cargo test --locked --workspace --all-features -- --ignored --test-threads=1
cargo xtask smoke
cargo xtask smoke --messages
cargo xtask smoke --input
```

第一行运行需要真实 D3D11 设备的测试。离线逐帧比对另见[渲染与回放](../RUST-ISLAND.md)。请在空闲、已解锁的交互式会话中进行桌面检查，提前退出本应用的其他实例。桌面验证不能与其他输入测试并行。

- [窗口测试](../../xtask/src/desktop.rs)核对本次主岛和助手的 PID、窗口归属和后端，通过菜单命令验证 CPU、GPU、模拟设备不可用、出帧后设备丢失、业务宿主异常重启、重复唤醒、双工具共用、保温与回收。使用独立随机端口检查在线空目录、撤权、修订、撤回、删除、断线和个人计时。仅发送到本次拥有的窗口。对已解压的本机可信包，可运行 `cargo xtask smoke-pair <产品目录> <模拟程序目录>`，后者指向包含 `samewave-mock.exe` 的目录。检查两份程序摘要和已加载模块。
- `--messages` 仅向本次自有窗口和聚焦的编辑控件投递字符、按键与热键消息。它可以检验界面路由、中文输入处理、流式输出、取消与详情，不能证明全局按键已由系统捕获。
- `--input` 最多等待 80 秒，桌面连续空闲至少 60 秒后才启用。可选的 [输入测试](../../xtask/src/desktop/input.rs)先核对前台归属、热键注册、焦点和遮挡，再通过 Windows 输入队列验证中文问答、取消、快捷键和报告检索。发现遮挡或无法确认目标时必须分开报告跳过或失败。合成按键不能证明真实输入法候选和手工鼠标操作。
- 人工补测 Ctrl+Alt+Space、快捷键冲突、真实中文输入法、跨屏拖放、减弱动效、窗口命中、读屏、悬停、通知焦点和实际屏幕连续性。不要向其他应用发送测试输入或采集屏幕里的无关内容。

## 记录

新结果放在新建的 `evidence/<任务>-<日期>/` 下。标明构建、系统、缩放、显卡、实际渲染器、配置、样本量、失败和未测项。性能对照用相同设备与负载，统计完整进程树。分开报告空闲、首次可输入、热唤醒、流式展示、滚动、关窗后保温与退出。历史基线见[历史索引](../ARCHIVE.md)。
