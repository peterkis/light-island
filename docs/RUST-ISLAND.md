# 主岛渲染与动效回归

[窗口循环](../native-island/src/window.rs)负责消息、区域和提交时序。[场景](../native-island/src/scene.rs)同时向 CPU 和 GPU 提供几何、内容、命中信息和阴影计划。CPU 路径使用软件绘制与原生分层窗口。GPU 路径使用 [GPUI D3D11 适配库](../vendor/gpui_renderer_d3d11/README.md)与 DirectComposition。[构建脚本](../native-island/build.rs)将本地 HLSL 和图标编入程序。系统动效、阴影与形状代码位于 [window](../native-island/src/window/)。

## 动效

[有限时间线](../native-island/src/motion.rs)统一驱动主岛轮廓、缩放、位置、内容交接和子元素显隐。计时器按原截止时间推进。[拖放](../native-island/src/tether.rs)使用同一套主窗口坐标，按下后由一个手势持有输入，拖远可停放，靠近可拉起液桥，松手归并。移出主窗口时交给从属窗口绘制。参考[液态交互](https://island.nodelane.net/#liquid)。减弱动效保留拖放结果，省略液桥和放大。

标准外观启用融合拖放，液态高光外观增加内缘高光与紧凑阴影，经典外观保留圆环对照。报告清除检查内容销毁、勾选和收起，不绘制火焰及烧蚀。

## 可重放的输入

[15 条压缩时间线](../native-island/tests/timelines/)保存的是合成状态、时间和指针输入。它们不含目标图像。八组场景包括计时、活动、堆叠、滑动、反向过渡、停靠、报告和减弱动效，每种外观各 2354 帧。七组拖放每组 264 帧。两条后端路径各 6556 帧，总计 13112 帧。

1. 从迁移前本地提交 `6b740d3` 在独立目录构建基线。可以从 Git 导出该提交的 `native-island`、`src-tauri`、`src/clinical`、`scripts/rust-performance-reference.rs` 和 `shared`，无需运行任何旧界面。进入导出目录的 `native-island`，执行 `cargo build --release --locked --features qa`，将生成的主岛复制为独立的 `baseline-qa.exe`。以后也可选用通过验收的 Rust 提交作为基线。
2. 在当前工作区执行 `cargo xtask parity D:\QA\baseline-qa.exe parity-new-01`，提供自己构建并信任的基线程序，结果目录名必须全新。若已有两份独立保存的可信 QA 程序，使用 `cargo xtask parity-pair D:\QA\before.exe D:\QA\after.exe parity-new-02` 可直接核对这两个文件，避免重建覆盖。测试需真实 D3D11 设备，结果位于 `evidence/parity-new-01/`。
3. [比较工具](../xtask/src/parity.rs)在同机、同后端、同输入下独立渲染两份程序。核对时间线顺序、帧数、几何、实际渲染器、图层提交和 PNG 内容。文件字节不同会解码为 RGBA8，按完整画布统计不同像素。任意几何或像素变化均失败。GPU 初始化失败不会用 CPU 顶替。

离线回放覆盖图像和几何。实际显示、鼠标命中、通知焦点与快捷键需要按[实机指南](agents/validation.md)另测。历史测量不能替代当前版本的结果。

## 资源维护

[资源清单](../xtask/inputs.sha256)固定设计原件、Lucide 图集、几何参数、边缘覆盖表、场景与协议夹具、时间线。修改产品资源时需说明来源和许可，运行相关单测与逐帧验证，独立核对后再更新对应摘要。不得改写用户设计原件。区域和阴影差分测试另保留[冻结实现](../native-island/src/window/performance_reference.rs)，仅用于测试与有限基准。
