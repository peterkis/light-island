# Windows 原生灵动岛 release14 实测

本轮使用同一份无 QA 编译特性的 release EXE。构建目录、交付目录和单文件部署的 SHA256 都为 `ba49ea5fdc3f25d4341b1009545bdf63e11b93e1a6e4a840a1e9554f1acc3e3c`。系统为 Windows build 26300、1920 × 1080、96 DPI。

[20 项自有窗口检查](results.json) 均通过。在完整和减弱模式分别有限采样 17、18 次窗口区域，未遗漏区域读取。实测还包括点击穿透、计时独立、通知不抢焦点、两个检验阅读流程、撤权清除、工作台退出和强制崩溃后的重连、端口占用和版本冲突。所有数据合成，测试后无残留进程或监听。

本机存在非自有全屏覆盖，因此始终只向新启动且验证归属的岛 HWND 请求 `PrintWindow(PW_RENDERFULLCONTENT)`。透明区呈黑色。实测 `GetWindowRgn` 的宽度包含输入余量。桌面像素、暗色底板对比、实际透明度和 DWM 逐帧送达未验收。

## 反向中断

[旧版浏览器的真实时间样本](../reverse/real2.json) 点击间隔为 241 ms 和 115.6 ms，重开后右移 186 DIP，点击启动按钮后计时仍为空闲。此次原生版实际连续点击间隔为 255.17 ms 和 290.58 ms，诊断确认重入恢复。用户点击中心相对位置 (+86,128) 后成功启动计时，再次点击暂停。两次程序化中断后的指针和键盘接管也均从状态 2 恢复到 3，实际点击、Tab 三次后 Space 都能启动。两次测试的点击间隔不完全相同。

| 未交互 | 鼠标进入 | 键盘接管 |
| --- | --- | --- |
| ![未交互](reverse-hover-before.png) | ![指针](reverse-hover-after.png) | ![键盘](reverse-keyboard-after.png) |

[自有窗口 RGB 对比](all-reference-diff.json) 用 [真实点击重开](reverse-click.png) 为参考。三张恢复后截图彼此完全相同，与减弱模式终态相同。与定时采样的 [完整模式截图](full-rich.png) 在 104,920 像素中有 124 像素不同，最大通道差 53。未交互的两张图分别有 8,619 像素不同。

## 独立部署

[standalone-04](../standalone-04/results.json) 在临时目录内只放置被测 EXE。无参数，QA 关闭，无浏览器模块、子进程和监听。实际点击自有启动器以取得前台后，再次启动同一 EXE。第二实例退出码 0，原窗口被激活，使用真实 Ctrl+Q 正常退出。

```powershell
uv run --offline scripts/qa-native-rust.py --output evidence/rust-island-pixel-20261213/native-08 --owned-hwnd --port 17323
uv run --offline evidence/rust-island-pixel-20261213/standalone.py 04 ba49ea5fdc3f25d4341b1009545bdf63e11b93e1a6e4a840a1e9554f1acc3e3c --foreground-launcher
```

以上为当次命令。复测应使用未占用的新输出编号。
