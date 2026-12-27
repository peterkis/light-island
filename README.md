# 同频 · Samewave Island

Windows 合成数据原型。桌面灵动岛默认用 Rust 和 CPU 常驻，打开业务窗口时按需加载 GPUI Kit。独立工作台提供合成来源和独立预览。请勿输入真实患者资料。没有医院接入、临床确认或诊疗功能。

[开发文档](docs/README.md) · [术语](GLOSSARY.md) · [窗口操作与故障处理](docs/RUST-HYBRID.md) · [架构决策](docs/adr/0001-resident-island-on-demand-windows.md) · [本地基线记录](evidence/main-baseline-20261227/README.md)

## 在 Windows 上体验

本机的第 37 轮独立包为 `dist/samewave-island-hybrid37-windows-x64.zip`。解压整个目录，保留两个 EXE 同目录，双击 `samewave-island.exe`。岛和业务窗口可以离线运行。仅独立工作台和历史桌面对照使用 WebView2。

| 操作 | 结果 |
| --- | --- |
| Ctrl+Alt+Space | 唤出主岛。开始计时并收起后，可拖出计时器停放，拖近出现液桥时松手归并 |
| Ctrl+Alt+Q | 打开 AI 问答。试问“如何拖出计时器”。本地检索演示未连接模型 |
| Ctrl+Alt+L | 打开只读检验报告检索。首次离线体验可搜索“血常规” |
| 中键点击主岛或右键点击托盘 | 查看入口、快捷键冲突和渲染状态 |

两个业务窗口共用按需助手。关窗销毁视图和会话，最后一扇业务窗口关闭后默认保温 30 秒。传入 `--business-idle-ms=0` 可立即回收。GPU 不可用时助手可切换至 Win32 兼容控件。

## 构建与验证

Windows 构建依赖见[运行和构建](docs/RUST-HYBRID.md#运行和构建)。Git 仓库只提供源码和证据，`dist/` 中的本地产物不随检出分发。

```powershell
npm ci
npm run desktop:build
.\start-prototype.cmd
```

完整构建在 `dist/desktop/` 生成主岛、助手和原型工作台。只需要岛与助手时用 `npm run desktop:build:island`，再执行 `.\scripts\start-prototype.ps1 -IslandOnly`。整套退出使用 `.\stop-prototype.cmd`，单独退出主岛可使用托盘菜单。工作台关闭不影响桌面个人计时。

- [脚本入口](scripts/README.md)与[验证指南](docs/agents/validation.md)区分 `npm run check`、Chrome 交互、Cargo 和桌面验证。
- [主岛动效与可选 GPU 后端](docs/RUST-ISLAND.md)和[第 37 轮实测](evidence/rust-hybrid-20261226/README.md)记录了与原版的像素差异。新液态交互和旧圆环单独对照。
- [性能对照](evidence/rust-hybrid-20261226/performance/README.md)覆盖四版共有动作，以及混合版业务窗口唤醒与回收。本机查看页为 `dist/samewave-hybrid37-performance.html`。

<details>
<summary>2026 年 9–10 月的 WebView2 版历史说明（旧启动方式、尺寸和实验动作）</summary>

> **2026-10-06 当前视觉规范：** `docs/Windows 灵动岛 UI UX 设计规范 v1.0.md`。临床默认入口现在使用 S0/S1/S2/S4/S5/S6、Notch/Floating、数值弹簧与单一语义色；历史 160×34/540ms 说明仅用于旧版对照。解释、边界和未验收项见 `docs/UIUX-V1-IMPLEMENTATION.md`；本轮证据在 `evidence/uiux-final-20261006`。临床业务仍为只读模拟来源。

> **当前默认入口（2026-10-04）：临床协作原型。** 根据 `docs/prd` 三份文档与新 UI 规范实现个人番茄钟、8 个核心来源场景和 6 个研究扩展场景。临床状态只读，来源按钮打开经过对象/版本校验的本机模拟来源窗口，不写临床确认。
>
> 双击 `start-prototype.cmd`；开发使用 `npm run dev:clinical` 后打开本机 `http://127.0.0.1:1420/clinical.html`。临床模拟源为 17322，原有 17321 旧版源保留。`--legacy --studio` 可运行旧版对照，但需先退出当前单实例客户端。
>
> 实现、原生动效安全降级及未验收边界见 [CLINICAL-IMPLEMENTATION](docs/CLINICAL-IMPLEMENTATION.md)；本轮真实命令和证据在 `evidence/clinical-20261004/`。以下旧版说明保留作历史参考，不代表新临床模式仍有“确认收到”操作。

医院数字化协作空间的独立消息入口。**全部为模拟消息，不连接临床系统。**

## 当前版本：U 形刘海与分层动效（2026-09-30）
默认待机 160×34 DIP、悬停 170×37、通知为横向 56 DIP 高短条。始终贴主显示器顶部正中，保留上方反向小圆角。可切换“等高胶囊”对照上版体验；不是向下展开的消息面板。
GSAP 弹簧是默认外壳路径，另有 CSS 外壳对照；内容退出、替换与分层入场由统一时间线管理，文字不缩放。
详见 `docs/NOTCH-MOTION-UPDATE.md`；本轮实测以 `evidence/NOTCH-MOTION-VALIDATION.md` 及其原始 JSON/日志为准。旧 `VALIDATION.md` 和 `HORIZONTAL-UPDATE.md` 仅为历史记录。

## 直接体验
双击 `start-prototype.cmd`，启动原生消息条与可交互试验台。先把鼠标移到屏幕顶部中央观察微扩，再发送“报告就绪”“检验危急值”，或“播放一次协作场景”。
右侧可切换 GSAP/CSS 外壳、U 形刘海/等高胶囊、三种主题、减少动态、隐私及专注模式。收起不代表确认收到，确认收到不代表处置完成。
关闭试验台后消息条继续运行；托盘可重新打开、收起或退出。同项目全部停止可双击 `stop-prototype.cmd`。启动脚本不修改全局执行策略、不注册开机启动、不安装后台服务。

## 开发与测试
`npm ci` 安装锁定依赖。浏览器开发 `npm run dev:all`，入口 `http://127.0.0.1:1420`。
原生开发：一终端 `npm run demo:server`，另一个 `npm run desktop:dev`（自动启动 Vite）；已有本项目模拟源时复用，不重复绑定端口。不要同时运行 dev:all 与 desktop:dev。
`npm run build` 前端构建；`npm test` 规则/几何测试；`npm run test:e2e` 浏览器回归；`npm run desktop:build` 生成 Windows Release EXE，不打安装包。
构建输出：`src-tauri/target/release/samewave-island.exe`。重新编译之前退出正在运行的 Release 程序。Vite 排除 src-tauri/evidence/test-results 监听；Tailwind 只扫描明确的新组件，避免扫描 Rust 构建产物。

## 消息与安全边界
- 三种主题共用状态机；普通提示约 6.5 秒收起，悬停暂停；专注模式抑制普通消息自动展开，危急事件保留待确认。
- id+revision 去重、匹配版本回执；普通非确认消息按 source+groupKey 合并，不同危急事件不能合并。
- 点击确认后等待服务端回执，断线/超时保留失败状态。不会用本地动画伪造成功；关联脉络使用明确 threadId，不猜测患者关系。
- 默认隐私遮罩，主动查看的也是预先脱敏模拟数据；本地只保存外观偏好，不保存消息正文。
- Rust WebSocket→Tauri event→React；原生试验台与消息条共享一个 Rust 连接。浏览器预览使用独立适配器。
- 原生窗口动态收紧到外接范围，过渡期间使用有限的窄包围区域，结束后恢复轮廓穿透；该过渡区域不宣称逐像素穿透。
- 不轮询鼠标，不持续统计帧率，不启用全屏背景模糊。原生扩展不主动切换当前输入焦点。

## 代码入口
`src/lib/domain.ts` 消息规则；`src/hooks/useIsland.ts` 业务生命周期；`useMorph.ts` 显示状态、GSAP 与窗口调度；`src/lib/geometry.ts` 统一曲线；`NotchSurface.tsx` 外壳；`Island.tsx` 横向内容；`Studio.tsx` 按需加载的试验台；`src-tauri/src/notch_window.rs` 原生几何；`lib.rs` 消息通道与托盘；`server/demo-server.mjs` 模拟源。

## 尚未验收的生产能力
Windows 10 真机、多屏热拔插、真实 OS DPI 矩阵、锁屏/投屏隐私、WSS 鉴权证书、SSO/设备绑定、持久化补拉、临床处置升级、审计、真实 HIS/LIS/PACS 深链接、签名安装器均未作为本轮交付。
浏览器 DPR 回归不是混合 DPI 真机验收；rAF 帧节奏不是 DWM 实際呈现的完整测量。内存应统计原生进程及全部 WebView2 子进程，不只看 Rust EXE。
客户端内存队列上限 200，满载显式告警；模拟源最多保留 400 事件，重启清空。**不是可靠临床通知系统，不得输入真实患者信息或用于医疗决策。**

## QA
`--qa-cdp` 仅在显式本机验收时开放 9223，正常启动不开放。测试只能连接本项目窗口和独立浏览器配置，不能接入个人浏览器会话。
`scripts/qa-notch-native.mjs`：原生形态、抗锯齿、回执、中断及短时帧节奏；`qa-notch-windows.py`：仅合成测试窗口的真实鼠标穿透与焦点检查。
Esc 和 Ctrl+Shift+I 仅在应用窗口内生效，不是系统级全局热键。本轮没有复制候选仓库代码、推送 GitHub、修改其他项目或系统安全策略。

## Hover stability patch (2026-09-30)
Compact idle/hover now share a geometry- and DPI-derived native canvas at both begin and commit. A common canvas does not mean a rectangular hit target: finite compact morphs retain the live dilated silhouette. Stable SVG sensing survives content replacement/inert; a cancellable leave check and guarded 120ms peek preserve interaction.
See `docs/HOVER-STABILITY-FIX.md` and `evidence/hover-fix-20260930/` for this patch's baseline, evidence, commands and explicitly untested OS-DPI combinations. Earlier validation files remain historical.
Use `--qa-cdp --hover-diagnostics` only for a deliberate native audit, or `?hoverDiagnostics=1` in a browser. Normal launches disable diagnostics. New regressions: `tests/hover-geometry.test.ts`, `tests/hover-regression.spec.ts`, `scripts/qa-hover-native.mjs`, `scripts/audit-hover-evidence.py`, `scripts/qa-hover-epochs.mjs`. Existing native scripts accept `ISLAND_QA_OUTPUT` to avoid replacing historical evidence.

## 点击展开与关闭闪烁修复（2026-09-30）
当前采用从所有现有横向状态推导的薄型渲染画布，点击、关闭与 hover 不再改变 HWND 原点或尺寸。可点击区域仍跟随实际外壳轮廓，不能把画布大小理解为透明挡板。这个策略替代上文历史版本中的“结束后收紧 HWND”。
关闭中的真实 leave 不再重播内容退场；GSAP/CSS 共用轮廓准备后再呈现的原生交接。详见 `docs/CLICK-FLICKER-FIX.md` 和本轮独立的 `evidence/click-fix-20260930/`，不要用旧帧率或静态尺寸记录替代本轮中间帧验收。
新增回归：`tests/click-transition.spec.ts`；渲染采样：`scripts/qa-click-render.mjs`（本应用 DOM 激活，不是物理鼠标）；受限真实输入回归：`scripts/qa-click-native.mjs`（只允许命中本应用后点击）。


## 2026-10-04 · U 型与原生连续形变恢复

此节按用户最新选择替代临床模块的圆弧外耳形状与瞬时几何降级。默认视觉总宽高恢复为 160×34 DIP；7 DIP 耳角收在总宽内部，下方双三次曲线与旧版 U 形一致。保留 400 DIP 基线的临床可滚动详情、200% / 225% 文字适配，未将新业务内容退回旧单行通知。

展开使用旧版 ζ=.84、ω=13 归一化轻弹簧（宽度540ms，高度单调），收回340ms；内容短暂退出、按最终布局进入，不缩放文字、不加全屏模糊。隐私/权限收紧立即删除敏感 DOM，不为淡出保留患者快照。默认悬停仍不自动展开或改变外壳。

原生 HWND 画布在普通转换中保持固定。仅在有限动画期允许单在途、最新帧合并的 HRGN 交接，原生准备前/后相邻轮廓并集后才绘制，最终收敛为真实轮廓；不是将整个画布设为可点击。旧 epoch、帧序号、关闭阶段及卸载均受保护。此为对原“所有逐帧区域 IPC 禁止”的最小例外，绝不允许逐帧 resize HWND 或空闲轮询。

数值与路径唯一权威：`docs/Dynamic-Island-UI-Spec.md` 1.1 的第3/4/9/10章；执行 `npm run tokens:clinical` 生成。当前验证记录目录 `evidence/clinical-motion-20261004/`，不得引用旧的静态路径结果作为本轮动效通过证据。Figma 再次读取被 Starter 额度拒绝，本轮未修改远端画板。

## 2026-10-13 · 动效恢复与明确的生效模式

设置新增“跟随系统 / 完整动效（仅此应用） / 减弱动效”。Windows 关闭动画时，原有的“减少动态：关闭”并不等于完整模式；现在工作台和岛内设置会显示实际原因。新安装默认跟随系统，主动选择完整模式只覆盖本应用，不修改 Windows。选择保存的是单个显示偏好，临床报告仍使用临时阅读会话。

恢复规范第9.4节通用内容 .96→1 入场缩放，保留数字弹簧、120ms悬停、副岛粘连、按钮回弹、拖动撤销、报告焚毁与安全清理。新增变化位200ms数字翻页和徽标出现弹簧，停止后无空闲动画循环。运行中的 Rust 轮廓/阴影优化不回滚。

说明与逐项边界：`docs/MOTION-RESTORE-20261013.md`。当前轮次命令、全动效实机观察、原始失败与最终哈希仅看 `evidence/motion-restore-20261013/RESULTS.json`；旧报告里的系统减少动态实测不能冒充普通弹簧验收。

## 2026-10-13 · UI 规范复刻与背景修复

默认空岛保持纯黑 124×32，hover 只显示手形光标；有活动的 Compact 保留 120ms 后的有限 Peek。去除原生系统边框，并在首次轮廓就绪、窗口显示后清除旧的非客户区绘制缓存，保留透明抗锯齿余量。通用内容缓动与图标线宽使用规范原值。

三处截图问题、逐条规范对照、当前测试及原生屏幕结果见 [UIUX-REFINEMENT-20261013.md](docs/UIUX-REFINEMENT-20261013.md)。测试用底板在结束时自动关闭；正常查看运行最新版 EXE，不带 QA 参数。

</details>
