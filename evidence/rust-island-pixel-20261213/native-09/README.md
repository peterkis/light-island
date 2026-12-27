# Windows 原生灵动岛 release17 实测

在 Windows build 26300、1920 × 1080、96 DPI 下，[自有窗口检查](results.json) 20 项均通过，[单文件部署](../standalone-05/results.json) 通过。本轮使用合成数据和隔离目录。工作台只提供现有的合成消息。运行结束后，测试进程和监听均已退出。

构建目录 `native-island/target/release` 和交付目录 `dist/desktop`、`dist/samewave-island-verified` 中的 `samewave-island.exe` 与独立目录中的测试副本 SHA-256 一致，均为 `1b9a6221e5ddd18d7782bd4a986f0ba7f8fca7b4abb13fe894c3dd18669cc089`。单独编译的离屏对照程序 `qa17.exe` 的 SHA-256 为 `538d2d1936d68bba1754abf5cddf953fac92ebc5dfc04094ba7036b50c6ff469`。

## 窗口与交互

完整动效和减弱动效均保持同一 HWND。两次过渡分别读取了 26 次和 27 次窗口区域，没有区域读取失败的记录。窗口区域宽度包括输入余量。测试还覆盖真实点击穿透、紧凑态悬停回退、个人计时器独立性、通知不抢焦点、来源阅读和撤权后清除、工作台正常退出或崩溃后的重连、端口占用及版本冲突。

本轮只对自有窗口调用 `PrintWindow(PW_RENDERFULLCONTENT)` 并读取 `GetWindowRgn`。透明区在图片中呈黑色。以下对比仅限自有窗口的 RGB 采样，未读取桌面画面。桌面底板对比、真实透明度、屏幕边缘像素及 DWM 逐帧送达均未验收。

## 展开中断后再展开

[旧版浏览器样本](../reverse/real2.json) 的两次点击间隔是 241 ms、115.6 ms。再次展开后内容向右偏移 186 DIP，点击开始按钮位置后计时器仍为空闲。本轮 Rust 原生窗口的实际点击间隔是 257.33 ms、137.49 ms。诊断值确认中断后重新展开，光标所在区域的控件恢复到正常位置。按与旧版相同的相对位置（屏幕水平中心右侧 86 DIP、顶部下方 128 DIP）点击，计时器启动，再次点击后暂停。新旧两次实测的点击间隔有差异。

另用程序触发两次中断重开，分别验证指针和键盘介入。两次均先观察到保留位移的状态 2，随后回到居中的状态 3。鼠标移入没有抢走键盘焦点，实际点击启动成功。键盘测试保持指针在窗口外，激活岛窗口后用 Tab 三次和 Space 启动成功。截图记录在按键之前。

| 交互前 | 鼠标移入后 | 窗口获得键盘焦点后 |
| --- | --- | --- |
| ![交互前](reverse-hover-before.png) | ![鼠标恢复](reverse-hover-after.png) | ![焦点恢复](reverse-keyboard-after.png) |

[自有窗口逐像素统计](all-reference-diff.json) 以[鼠标点击重开后的图片](reverse-click.png) 为参考，每张图 488 × 215，共 104,920 个像素。

| 对照图 | RGB 不同的像素数 | 最大通道差 |
| --- | ---: | ---: |
| [一般点击展开](click-rich.png) | 0 | 0 |
| [鼠标移入后](reverse-hover-after.png) | 0 | 0 |
| [获得键盘焦点后](reverse-keyboard-after.png) | 0 | 0 |
| [减弱模式截图](reduced-rich.png) | 0 | 0 |
| [完整模式定时采样](full-rich.png) | 124 | 53 |
| [鼠标介入前](reverse-hover-before.png) | 8,619 | 255 |
| [键盘介入前](reverse-keyboard-before.png) | 8,619 | 255 |

## 单文件部署

[standalone-05](../standalone-05/results.json) 将同一份 EXE 单独放入临时目录，无参数启动。QA 关闭，已加载的 52 个模块中未发现浏览器模块，没有子进程或监听。点击自有启动器取得前台后，再次启动相同 EXE，第二个进程以退出码 0 结束，原窗口得到激活。向前台岛窗口发送真实 Ctrl+Q 后，首个进程也以退出码 0 结束。

## 当次命令

```powershell
uv run --offline scripts/qa-native-rust.py --output evidence/rust-island-pixel-20261213/native-09 --owned-hwnd --port 17323
uv run --offline evidence/rust-island-pixel-20261213/standalone.py 05 1b9a6221e5ddd18d7782bd4a986f0ba7f8fca7b4abb13fe894c3dd18669cc089 --foreground-launcher
```

[原生执行日志](../temp/native-09.log) 和 [单文件执行日志](../temp/standalone-05.log) 保留了原始输出。再次运行请使用新的编号。
