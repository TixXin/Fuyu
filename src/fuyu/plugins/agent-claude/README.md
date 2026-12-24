# Claude Code

在岛上看 Claude Code 的会话，答它的审批、提问和计划。

- 会话列表：等你的排最前，再是工作中的；按第一句话起名。
- 收起条：有卡在等就亮「Claude 等你回答」，否则显示几个会话在工作。
- 审批卡：允许、拒绝、总是允许（只放行卡上列出的规则、只在本会话）、回终端处理。横幅放不下整条命令时不给「允许」。
- 提问和计划：在插件页上答。
- 提醒：做完、出错、在终端里等你。

第一版把设计里的 `agent-claude`、`agent-approval`、`agents`、`agent-notices` 做在一个插件里；接第二家代理时再拆。

## 钩子

只有点「安装钩子」才写 Claude 的 `settings.json`（设置里的文件夹、`CLAUDE_CONFIG_DIR` 或 `~/.claude`）。用户自己的钩子和其他键原样保留。旧版浮屿的钩子在时按钮是「接管」：换掉它们，记下来，「移除钩子」时放回去。改之前把原文件存进插件数据目录的 `settings.backup.json`。

钩子走 `relay/v1`：状态消息 `relay status claudeCode`，审批 `relay approval claudeCode`，提问 `relay ask claudeCode`。

## 数据

会话列表（最多 50 条，只有标题、文件夹、最后一步）和接管时换下的旧钩子，存在插件状态里。等着的审批不落盘。
