# AI 额度

看 Claude Code、Codex 和 Antigravity 还剩多少额度、什么时候重置。

- 插件页：每家一张卡，各个时间窗口的用量、重置时间、数字多旧、从哪来，出错时写原因。可以切换显示已用或剩余。
- 收起条：默认关；可以只在快用完时显示一条细条，或一直显示最紧的那个窗口。
- 提醒：到设定的百分比提醒一次，重置后再提醒一次；免费重置卡到期前 72、24、1 小时提醒。
- 别的插件：经 `agent-usage/v1` 读同一份数字。

数字从这些地方来：

| 代理 | 来源 |
|---|---|
| Claude Code | 本机 Magpie 网关；claude-hud 快照和 `~/.claude.json` 里的缓存；旧了让本机的 `claude` 查一次，没有时经代理问 Anthropic；Claude 桌面应用自己的记录 |
| Codex | 本地会话记录；打开设置后再问 OpenAI 的账户额度和免费重置次数 |
| Antigravity | 本机正在跑的语言服务；Google 的配额接口；`agy usage` |

登录只读不改、不刷新，只发给它自己的服务，不写盘、不进插件保存的状态，也不出现在界面和提醒里。直接向 Anthropic 查询必须有代理，没有就不发请求。

花费和 Token 历史、别家代理（GLM、Kimi、Cursor、WorkBuddy、DSH、中转站）、官网重置订阅和窗口重置铃铛还没做，逐条见 [CHECKLIST.md](CHECKLIST.md)。
