# 已退役的脚本

此目录保存历史源码文本，退出日常构建与验证入口。原 `scripts/<文件名>` 对应此处 `<文件名>.txt`。原始文件、SHA-256 和 Git 对象标识见[迁移清单](../../evidence/guidance-retirement-20261227/retired-scripts.json)。需要研究某一历史版本时，同时查阅相应提交、命令、当时的输入及失败记录。

| 旧用途 | 退役原因 | 当前入口 |
| --- | --- | --- |
| `apply-*`、`fix-*`、`motion-*`、`uiux-*`、`refine-*`、`restore-*` 等一次性修改 | 有些脚本会按旧目录和文本片段重写源码、测试、规则或说明 | 直接修改现行实现，按[项目指南](../../AGENTS.md)验证 |
| `qa-*`、`app-split-qa`、`optimization-qa`、`measure-*`、`capture-*` 与辅助探针 | 针对旧窗口、网页、调试端口、进程名或已固定的证据路径。原断言随文件保留 | [主岛](../qa-native-rust.py) · [业务窗口](../qa-hybrid.py) · [工作台端口](../qa-workbench-port-collision.mjs) · [网页资源](../qa-demo-frontend.mjs) |
| 旧轮次复测、报告和验收汇总 | 依赖定版候选、原始本机环境或历史目录，不能用来验收当前版本 | [验证指南](../../docs/agents/validation.md) · [历史索引](../../docs/ARCHIVE.md) |

保留 [tests](../../tests/) 中的对照用例和当前工具。勿在当前检出重放一次性补丁或覆盖原始报告。
