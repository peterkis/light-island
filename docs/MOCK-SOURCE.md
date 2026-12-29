# 本机模拟服务

[合成引擎](../mock-source/src/engine.rs)维护 15 组场景、活动版本、查看范围和报告。它只用于测试，产品不会启动它。默认启动主岛时不连接任何测试端口。测试前退出已有主岛，以便新实例使用本次设置。

## 两个终端完成一次测试

在仓库根目录打开第一个 PowerShell 窗口。

```powershell
cargo run --locked -p samewave-mock -- --port=17322
```

服务仅绑定 IPv4 回环地址。输出实际监听端口后，在第二个 PowerShell 窗口运行以下命令。

```powershell
$env:ISLAND_DEMO_PORT='17322'
cargo xtask start
```

回到第一个窗口，每次粘贴一行 JSON 并回车。先发送第一行，用 Ctrl+Alt+L 查看目录，再逐条发送后续命令。

```jsonl
{"type":"clinical:scenario","scenario":"S04","labVariant":"baseline"}
{"type":"clinical:scenario","scenario":"S04","labVariant":"extended"}
{"type":"clinical:configure","settings":{"privacy":true}}
{"type":"clinical:configure","settings":{"privacy":false}}
{"type":"clinical:reset"}
```

第一行发布报告。第二行修订同一报告并使旧版失效。第三行开启隐私保护，第四行恢复许可。最后一行清空来源，目录保持零条。查看端不能用这些命令写入。标准输出的 `accepted` 只说明模拟服务接受了命令。

更多场景见[目录](../mock-source/catalogue.json)。选择阶段可用 `stage`，序号从 0 开始。独立对象可用 `separate`。S04 还支持 `normal`。对指定对象撤回或删除时，从当前快照取得完整的 `identity`，原样传给 `clinical:withdraw` 或 `clinical:delete`。需要测试个人工具时可单独派发以下动作。

```json
{"type":"experiment:dispatch","action":{"kind":"personal","command":"start","duration":300000}}
```

只连接一台查看端时可省略 `targetClientId`。有多个连接时需使用健康检查返回的特定客户端标识。动作只改变目标的演示状态，不能授予访问权限。控制台结束输入或 Ctrl+C 可关闭服务。断线后查看窗口应立即失效，个人计时继续。测试结束在第二个窗口运行以下命令。

```powershell
cargo xtask stop
Remove-Item Env:ISLAND_DEMO_PORT
```

## 连接边界

- 端口默认 17322，可用 `--port=0` 让系统分配。端口冲突直接报错。不会寻找或停止其他服务。
- 主岛优先读取 `ISLAND_DEMO_URL`，仅接受形如 `ws://127.0.0.1:17322/events` 或带 localhost 的同类地址。无显式 URL 时读取 `ISLAND_DEMO_PORT`。地址无效或端口为零则不连接。
- [服务](../mock-source/src/service.rs)仅提供 `/events`、`GET /api/health` 与 `GET /api/clinical-state`。没有网络写入接口。连接使用 v2 问候、订阅与就绪握手。拒绝带 Origin 的套接字升级、重复客户端标识、未知角色和错误会话。
- 每个查看端只接收自己的读取回复。服务限制同时连接数、单帧大小、排队深度和握手时间。慢读者断开后需重新同步。仅限受信任的本机合成测试环境，回环地址不能替代真实身份认证。
- [协议样例](../shared/source-contract.json)保存 95 条预期快照。引擎与主岛分别检查这些固定数据。不要为通过测试而从候选结果自动覆盖期望值。
