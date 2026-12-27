# Rust 动效对照

原版取自 `685f09aa1b38f182c466334b336433b8598eb067`。下列实验都使用合成输入、768 × 900 透明画布和 1 倍显示比例。原版截图、虚拟时钟与 Rust 渲染均不代表真实屏幕的逐次呈现。

## 逐帧参数

`timings.json` 记录对 `../parity/seek` 采集的 8 组原版动画与独立编译的 `motion.rs` 的比较。探针依次把同一时间戳和输入送入 `Motion::update`，记录返回的 `Frame` 与 `Frame::origin`。未向 Rust 输入参考截图、轮廓或弹簧位置。2354 帧的主轮廓宽高、水平和竖直位置、两轴速度、主内容透明度与模糊半径、纵向位移、缩放、外层淡出、卫星分裂进度、连接颈、当前内容面、几何落定状态与动效模式均符合 `check.mjs` 的精度。浏览器只输出四位小数的参数按四位比较，DOMRect 左上角容许 0.00005 DIP 的浮点差。早一次探针 `probe.json` 保留撤销时三个不匹配的样本，修复后收起前 40 ms 继续上一层淡出。

这些参数不覆盖文字、图标、子元素和投影像素，也不检验卫星按钮另有的颜色透明度过渡。完整逐像素比较以 `../parity` 下逐帧 RGBA 检查为准。若需在新的采集上复核，可使用原有比较脚本生成的 `geometry.json` 目录。原始临时数据在忽略目录中。

```powershell
node scripts/rust-parity.mjs capture <新采集目录>
node scripts/rust-parity.mjs compare <新采集目录> <含qa功能的exe>
node evidence/rust-island-20261213/animation/check.mjs <新采集目录> <新采集目录>/temp/<run目录名> <未使用的报告文件名>
```

## 外壳抗锯齿实验

透明度专项实验在 `../parity/final` 的 timer、lab、dock、activity 轨道用相同弹簧位置比较三种覆盖率算法。排除卫星、滑动、消失、带外描边的帧，跳过相邻采样中重复的宽高，共 880 帧。只渲染空白外壳，比较参考截图与外壳的 Alpha 通道，纵向范围为从画布顶部到向上取整的壳高加 12 像素。参考内容边缘可能影响该指标。此处的阈值统计用于观察明显亮边，所有非零差均另计。

| 方案 | Alpha 不同的像素总数 | Alpha 绝对误差之和 | 单通道最大误差 | 绝对误差超过 32 的像素数 |
| --- | ---: | ---: | ---: | ---: |
| tiny-skia 直接画曲线 | 203847 | 8180331 | 181 | 96996 |
| 仅对齐 SVG 左边界 | 153274 | 2545293 | 98 | 28041 |
| 布局量化、等比视口和逐行面积积分 | 95355 | 980450 | 92 | 3875 |
| 布局量化、等比视口和三角形边缘覆盖 | 7392 | 78019 | 64 | 511 |
| 三角形边缘覆盖，修正宽连接处的半值舍入 | 6935 | 77559 | 64 | 511 |

最后一种方案的分项如下。

| 轨道 | 帧数 | Alpha 不同的像素总数 | Alpha 绝对误差之和 | 单通道最大误差 | 绝对误差超过 32 的像素数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| timer | 262 | 667 | 1357 | 16 | 0 |
| lab | 376 | 5048 | 51334 | 61 | 169 |
| dock | 70 | 141 | 1611 | 62 | 21 |
| activity | 172 | 1079 | 23257 | 64 | 321 |

同一个 S0 SVG 在本机 Chrome 默认的 Intel Iris Xe / ANGLE D3D11 环境中，左耳首行的前五个 Alpha 值为 41、83、124、165、247。在独立的 `--disable-gpu-rasterization` 诊断进程中则为 16、48、96、169、255。软件栅格实验采用[逐行覆盖面积](https://github.com/google/skia/blob/main/src/core/SkScan_AAAPath.cpp#L31-L82)，在默认环境的 S0 上 Alpha 绝对误差之和仍有 577。

最终的 `silhouette.rs` 对三次曲线做有限细分，在四分之一物理像素网格生成顶点，并在轮廓两侧各半像素宽的带内通过三角形重心坐标插值覆盖率。算法背景见 [Wang 三次曲线细分上限](https://github.com/google/skia/blob/main/src/gpu/tessellate/WangsFormula.h#L164-L198)、[屏幕坐标量化](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrTriangulator.cpp#L125-L128)及 [Skia 边缘带](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrAATriangulator.cpp#L401-L445)。这段 Rust 光栅代码专用于透明底上的黑色主轮廓，退化轮廓回退到 tiny-skia。没有在程序中嵌入截图或按场景预制的掩码。

在 `../parity/seek/temp/timer/reference/0000-idle.png` 的无描边贴顶静止 S0 样本上，完整的 768 × 900 × 4 RGBA 字节均一致。解码数据从左上到右下按行排列，SHA-256 为 `5e19537025c75114029c2344ea4a4095ea7f525a51ee0479d7edef6729416390`。Rust 单测 `idle_rgba_matches_browser_s0_at_reference_scale` 使用同一字节序列的 FNV-1a 64 位校验值，测试代码不进入发布程序。其他状态、GPU、缩放和动效帧仍需分别比较，不据此声称全量逐像素一致。

## 静态轮廓专项

在相同的 Chrome 配置下，另用原版 `geometry.ts` 和 `lab-reader/geometry.ts` 生成贴顶 SVG，独立渲染 8 个无内容、无描边、无阴影的静态形状。Rust 调用 `Motion::default().update` 生成起始帧，使用正式 `silhouette::paint` 画在透明画布上。两侧的 PNG 解码为 RGBA，逐通道比较并记录 SHA-256。

`static.json` 保存较早一轮结果，Alert 和 LabRead 共 6 个像素的 Alpha 各差 1。对齐覆盖带中点的舍入后，`static-final.json` 中的 Idle、Compact、Alert、Rich、Stack、LabSum、LabRead、LabDone 各自 2764800 字节均一致。这项结果只覆盖壳体底色，不包括各面板内容，也不覆盖悬浮、移动、读屏、混合 DPI 或其他设备。
