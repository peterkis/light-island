# 同频 · Samewave Island

Windows 合成数据原型，包含**灵动岛**和**原型工作台**两款应用。灵动岛用 Rust / Win32 常驻，默认由 CPU 绘制。第一次打开 AI 问答或检验报告检索时，灵动岛才启动共享的 GPUI Kit 业务宿主。工作台用 Tauri 2、React 和 TypeScript 独立运行，提供合成来源与预览。

只用虚构资料。当前问答仅检索内置说明，未连接模型。报告只读，无医院接入、接收确认或诊疗功能。

[操作与故障处理](docs/RUST-HYBRID.md) · [开发文档](docs/README.md) · [演进方向](docs/ROADMAP.md) · [术语](GLOSSARY.md) · [架构决策](docs/adr/0001-resident-island-on-demand-windows.md)

## 从源码启动

仓库提供源码和验证记录。Windows 构建需要 Node.js、npm、Rustup、MSVC 和 Windows SDK，具体版本见[构建说明](docs/RUST-HYBRID.md#运行和构建)。已有同目录发行文件时可跳过构建。

```powershell
npm ci
npm run desktop:build
.\start-prototype.cmd
```

| 使用方式 | 怎么启动 | 需要的文件 |
| --- | --- | --- |
| 只用灵动岛 | 双击 `dist/desktop/samewave-island.exe` 或运行 `.\scripts\start-prototype.ps1 -IslandOnly` | 让同版 `samewave-business.exe` 与主岛同目录，助手由主岛按需启动 |
| 只用原型工作台 | 运行 `.\scripts\start-prototype.ps1 -WorkbenchOnly` | `dist/desktop/samewave-workbench.exe` 和 WebView2 |
| 联合演示 | 启动两款应用，在工作台将“实验目标”从“工作台独立预览”切换到“桌面灵动岛” | 三个 EXE 放在 `dist/desktop/`，默认合成来源使用回环端口 17322 |

只编译岛和助手可用 `npm run desktop:build:island`。直接运行 EXE 无需 Node。主岛可从托盘退出，工作台单独关闭。`.\stop-prototype.cmd` 请求本目录的两款应用正常退出，助手随主岛回收。`dist/desktop/` 是当前构建输出，历史便携包与性能页见[版本记录](docs/ARCHIVE.md)。

## 第一次体验

| 操作 | 预期结果 |
| --- | --- |
| Ctrl+Alt+Space | 打开主岛，开始个人计时。收起后拖出计时器停放，拖近出现液桥时松手归并。减弱动效时可直接拖回 |
| Ctrl+Alt+Q | 打开 AI 问答，可试问“如何拖出计时器”，按 Esc 停止输出 |
| Ctrl+Alt+L | 打开检验报告检索。单独启动且尚未连接来源时可搜“血常规”。连接工作台后，在工作台选中桌面目标，重播“收到检验报告” |
| 中键点击主岛或右键点击托盘图标 | 打开同一组工具入口，查看快捷键冲突和实际渲染状态 |

**已连接但列表为空时**，检查实验目标、模拟岗位、来源状态和筛选条件。来源目录为空时不会切换为本机样例。关闭工作台会断开该来源并使相关阅读失效，个人计时继续。

业务窗口优先使用 GPU，无法使用时可回退到 Win32 兼容控件。关窗即结束对应会话，最后一扇业务窗口关闭后助手默认保温 30 秒。可用 `-BusinessIdleMs 0` 关闭保温。主岛的 `-Renderer` 和业务窗口的 `-BusinessRenderer` 分别配置。

## 开发与验证

- [脚本入口](scripts/README.md)区分原生开发、工作台和网页对照。`npm run build` 只生成前端资源。`npm run desktop:build` 才生成桌面发行文件。
- [验证指南](docs/agents/validation.md)列出 `npm run check`、隔离 Chrome、Cargo 和原生交互各自覆盖的范围。桌面动效实现与逐帧复测见[原生岛](docs/RUST-ISLAND.md)。
- [第 37 轮动效](evidence/rust-hybrid-20261226/README.md)和[同机性能对照](evidence/rust-hybrid-20261226/performance/README.md)只描述当时的候选。与前一版 Rust 一致的画面仍可能与 WebView2 有像素差异。
