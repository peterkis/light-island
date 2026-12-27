# 复采原版灵动岛

同一台机器、Chrome 158.0.8127.109、相同的 React 组件、768 × 900 透明画布和 1 倍像素比。初次采集之后，又分别启动两个新浏览器进程。三次都使用固定时钟，逐次调用原始组件。八条时间线的哈希相同。统计沿用主报告的范围，只有两段共 75 帧的焚毁特效可以出现像素差异。

| 与初次原版采集对比 | 其余 2,279 帧全等 | 有变化的帧 | 差异像素 | Alpha 差异 | 备注 |
| --- | ---: | ---: | ---: | ---: | --- |
| [第一次复采](../repeat/summary.json) | 2,175 | 104 | 18,079 | 0 | 一个生成的 JSON 文件仅换行符不同，校验两种字节哈希 |
| [第二次复采](summary.json) | 2,152 | 127 | 61,437 | 0 | 源码、配置和内容指纹全部相同 |

第二次复采的差异中，有 47 帧位于跑马灯阶段，记录到的组件子动效属性不同。其余 80 帧的对照字段相同，图像存在不同的 RGB 像素。两个独立复采均在计时器从展开至按键抬起期间出现 66 帧差异，均在开始翻页时消失。独立 SVG 试验中，画布与页面、透明与黑色背景、整圈与起点有微小偏移的圆环都无法同时匹配原版这几种栅格结果。

这些结果只说明原版采集存在波动。没有从原版与 Rust 的差异数中减去这些像素，也没有改用更接近 Rust 的一组原版截图。主验收仍使用[最初基准](../parity/capture.json)。[复采比较脚本](../repeat.mjs)仅在录制结束后运行，未改变任一端的输入。统计中的 candidate 字段指第 22 轮 Rust 与该次复采的比较。

## 复现

在仓库根目录运行以下 PowerShell 命令。需要保留第一次采集和第 22 轮的逐帧目录。已经存在的原始结果应保持不变。

```powershell
$base = 'evidence/rust-island-raster-20261213'
$dir = "$base/new-" + (Get-Date -Format 'yyyyMMdd-HHmmss')
$tracks = (Get-Content "$base/parity/capture.json" -Raw -Encoding utf8 | ConvertFrom-Json).tracks.name
$run = (Get-Content "$base/RESULTS-22.json" -Raw -Encoding utf8 | ConvertFrom-Json).reference.latestRun
node scripts/rust-parity.mjs capture $dir @tracks
node "$base/repeat.mjs" "$base/parity" $dir $run "$dir/summary.json"
```
