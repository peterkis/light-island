# 灵动岛并排演示

[演示视频](../../../dist/samewave-island-motion-v27.mp4) 左侧为原版 Chrome，右侧为纯 Rust 绘制结果。两边都取自合成输入的离屏 PNG。视频没有采集桌面、鼠标、声音或实际用户数据。H.264 有损压缩和透明背景合成都会改变像素，逐像素结论请查看[原始比对记录](../RELEASE-27.md)。

原版焚毁帧保留原始时长用于对照。右侧使用已清除的空白面板，实机清除后 50 毫秒进入完成动画。两侧均按原版输入转入下一步，视频里空白面板的停留时间仅用于对照。

## 时间与画面

八段依次展示活动通知、个人计时、活动托盘、横向滑动、中途反向、停靠切换、模拟报告和减少动态效果。原始时间线共 36.554 秒。每段以 60 Hz 对齐最近的事件时间，左右两边读取同一帧编号。同一时点有多次绘制时选最后一次，并保留每段的首尾画面。原始 2,354 对 PNG 因此映射为 2,194 个视频帧，没有生成补间画面。

每段分别固定裁切原点，左右画面的逻辑尺寸与原图保持 1∶1。检查全部输出帧的非透明边界。合成器遇到内容越界、输入哈希不一致或帧编号不匹配时会终止导出。

## 本机复现

使用 Windows 自带的微软雅黑、Segoe UI 字体和当前环境中的 Python、Pillow、FFmpeg 及 ffprobe。须保留该次对照的原始帧、时间线、比对清单及对应的 QA 可执行文件。在仓库根目录运行以下 PowerShell 命令。

```powershell
$movie = 'evidence/rust-island-filter-20261213/movie27'
$manifest = Get-Content "$movie/movie.json" -Raw -Encoding utf8 | ConvertFrom-Json
python "$movie/compose.py" $manifest.run --expected-exe $manifest.exe
```

脚本按比对器的哈希顺序核验原版、Rust、时间线和 QA 程序，使用 H.264 与 YUV 4∶2∶0 编码，并将视频解码后从每段抽检一帧。[movie.json](movie.json) 记录输入指纹、程序版本、输出帧范围、抽检帧编号与最终视频 SHA-256。`previewMeanRgbError` 仅描述视频相对编码前合成画面的压缩误差。



