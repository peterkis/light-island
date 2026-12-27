# 如何维护项目指令

根 [AGENTS.md](../../AGENTS.md) 提供整个项目都适用的边界、按变更选择的命令和评审判断。修改后运行 `npm run instructions:check`。新增专题时同步[文档索引](../README.md)。项目自定的根文件预算为 4096 字节，检查器同时核对命令、链接和三份设计输入的原始哈希。

## 2026-12-27 对齐记录

- 用可核验的结果和可自主采取的行动描述任务。允许直接重跑相关的本地合成检查。发布、合并、删除仍取决于这次授权。依据为 [GPT-6.3 Astra 提示指南](https://developers.openai.com/api/docs/guides/latest-model?model=gpt-6.3-astra)。
- 用任务索引定位需要的专题。修改一个链接时只跑导航检查，改动检查器则补单测和类型检查，涉及原生行为时增加对应 Cargo 检查和桌面证据。这一做法来自 [OpenAI 的 GPT-6 Astra 项目指令建议](https://developers.openai.com/blog/rethinking-skills-and-prompts-for-gpt-6-astra)。
- 使用 Codex 识别的文件名 `AGENTS.md`。跨应用评审判断集中在根文件的 `Code Review Rules`，详细判例放在[审查标准](../../CODING_STANDARDS.md)。若某子目录确实需要独立规则，可在该目录补充局部指令，并从该目录核对加载范围。见 [Codex 指令查找顺序和评审规则](https://learn.chatgpt.com/docs/agent-configuration/agents-md)。

旧规则的来源见[首次迁移记录](../retrospectives/2026-10-16-instruction-migration.md)。历史操作、跑分与机器路径放在[本次基线记录](../../evidence/main-baseline-20261227/README.md)。词汇变化更新[术语](../../GLOSSARY.md)，有长期取舍的架构决策放入 [ADR](../adr/)。
