# Windows 渲染后端选择

本轮保留稳定的主岛 HWND、现有输入路径、动效策略和独立工作台。GPUI 的 Windows 渲染器以附带许可的本地子包引入。NodeLane 用于行为和设计参考。

## GPUI 能否用在这个窗口

[GPUI Windows 渲染入口](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui_renderer_d3d11/src/gpui_renderer_d3d11.rs)允许以已有 HWND 创建 D3D11 渲染器，并能选择 DirectComposition。已有 Win32 消息循环可以保留。它有可用的设备恢复接口和离屏渲染选项。

[公开绘制入口及私有资源接口](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui_renderer_d3d11/src/directx_renderer.rs#L309-L345)和[绘制流程](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui_renderer_d3d11/src/directx_renderer.rs#L481-L516)以 GPUI 的 [Scene 图元](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/scene.rs#L660-L676)为边界。检查的版本未公开供应用插入现有滤镜的 D3D11 即时上下文或交换链渲染目标。直接复用需要重写路径与文本图元，或者先在另一个渲染器中合成图像后再交接给 GPUI。单纯传入一张 CPU 画完的贴图会保留主要的 CPU 滤镜开销。

第一批用直连 D3D11 验证滤镜与软件绘制的一致性，随后将 GPUI 作为正式后端。采用 crates.io 官方 0.3.0 包对应的[固定版本](https://github.com/zed-industries/gpui/tree/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_renderer_d3d11)。该版本的 Windows [draw_surfaces](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_renderer_d3d11/src/directx_renderer.rs#L903-L909) 直接返回，不会提交客户纹理。为保留现有滤镜，在本地 D3D11 子包中添加[末次绘制接口](../../native-island/vendor/gpui_renderer_d3d11/src/directx_renderer/interop.rs)，主 gpui 包从 crates.io 获取，未修改。保留上游 Apache-2.0 文件与变更说明。

GPUI 创建图形会话，接收稳定 HWND，负责透明交换链、Scene 内的实体轮廓批次、清屏、尺寸更新与提交。Rust 仅缓存轮廓的逐行区间，不缓存内容。相同区间合并成 GPUI Quad。独立抗锯齿边缘与文字经同设备的 D3D11 pass 合成。黑色区域不改变下层颜色，岛体与前景共享组透明度，取两者较大的 alpha 可以防止重叠处重复加深。GPU 失效时将未过滤内容和轮廓还原到同一帧的 CPU 图层。显卡测试通过同一 GPUI 入口渲染到隐藏 HWND，并在翻转前读回。

## NodeLane Island

参考其 [Windows 原生绘制决策](https://github.com/Wy2926/nodelane-island/blob/12ff9d1cd01310d4da26e59f8133cbf07cacaef4/docs/adr/0001-windows-only-native-rendering.md)、[渲染和输入窗口分离的权衡](https://github.com/Wy2926/nodelane-island/blob/12ff9d1cd01310d4da26e59f8133cbf07cacaef4/docs/adr/0006-split-render-and-input-windows.md)和[交换链实现](https://github.com/Wy2926/nodelane-island/blob/12ff9d1cd01310d4da26e59f8133cbf07cacaef4/crates/island-win/src/render/surface.rs#L466-L530)。借鉴离屏图层、预乘透明合成和静止时停止动画帧的思路。此处保留固定岛 HWND 上原有的两像素边缘、前后区域并集交接、键盘焦点和隐藏规则。影子仍由既有非激活窗口绘制。

## 桌面接口及验证边界

依据 [Microsoft 对组合交换链的要求](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgifactory2-createswapchainforcomposition)，使用 GPUI 的三缓冲 FLIP_SEQUENTIAL、BGRA8 预乘透明和单倍采样。提交时遵守 [Present 语义](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-present)。队列中的帧可能被后续帧取代，因此把 API 成功返回、窗口区域变化、离屏显卡回读和实际桌面呈现分别记录。

## 可拖动的独立单元

在[参考页](https://island.nodelane.net/#liquid)实测了从合并胶囊中拖走计时器、停放与重新靠近。参考 [NodeLane 拖放设计](https://github.com/Wy2926/nodelane-island/blob/12ff9d1cd01310d4da26e59f8133cbf07cacaef4/docs/design/visual-and-motion.md#L209-L226)的距离、跟手与滞回规则，以及[材质说明](https://github.com/Wy2926/nodelane-island/blob/12ff9d1cd01310d4da26e59f8133cbf07cacaef4/sdk/hlsl/island.hlsl)。独立编写 Rust 版手势与轮廓算法，没有引入该项目的源码、图形素材、媒体、插件或网络连接。音乐位置由同频已有的紧凑活动承担。没有播放音乐、访问系统媒体或创建独立试验台。

- 默认模式把计时器或匿名活动入口放入紧凑岛。只有计时器时可以直接拖动整个紧凑岛中的计时显示。4 DIP 起拖，轻点保留既有打开行为。抓取偏移、位置、速度和收起进度分别保存。重新抓取可中断回程。按 Esc、失去捕获或焦点时恢复先前位置。
- 主岛与计时单元之间按两个水平圆角轮廓的净距切换连接。靠近至 6.5 DIP 连上，拉开至 12 DIP 断开。在法线方向解平滑并集的两个根，配合与表面相切的椭圆过渡。连接强度受阻尼弹簧控制。两端收回时分开生成多边形，避免断开后连接线挡住鼠标。松手时相连或落入外扩 16 DIP 的回收框就归位。远处落点预留 8 DIP 工作区边缘和主岛净距。
- [手势与弹簧](../../native-island/src/tether.rs)、[共用轮廓](../../native-island/src/tether/bridge.rs)及[绘制](../../native-island/src/tether/paint.rs)只在显示线程上运行。两个后端共用向量、控制命中和时间源。普通悬浮位置以主屏工作区的归一化坐标保留在进程中，不新增持久化文件。停止计时清除对应位置。敏感场景、权限或输入对象发生变化时取消旧手势。悬浮层只接受计时器或匿名活动入口，不收到报告内容。
- 紧邻和连接时直接在稳定 HWND 绘制，轮廓与原生输入区域使用同一组点。保持前后区域并集、随后收缩及两个物理像素的抗锯齿余量。超过紧凑绘制范围后才创建[小型从属窗口](../../native-island/src/window/surface/companion.rs)，不扩大主 HWND 和透明命中区域。该窗口只转发坐标，主 HWND 始终持有拖动捕获。松手融合后销毁小窗。GPU 共享 GPUI 的 D3D11Session，保留各自的交换链。任一目标先报告设备丢失会让两者一起回退。
- 外部阴影使用现有高斯接触阴影和环境阴影，不扩展输入区域。只有位置变化时仅移动透明阴影窗口。附加的内缘高光按相邻一个物理像素的透明度计算。减弱动效保留拖动、停放和归并，跳过弹簧和液桥。动效停稳后不保留刷新循环。

`--effects=standard` 是本轮用户指定的新交互。附加光效为 `--effects=liquid`。保留 `--effects=classic` 独立验证原版圆环。两种比较分别报告，不能把旧样式的画面相同数当作默认样式的还原结果。
