# Kimi Code

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看 Kimi Code 的会话，做完、出错、等你时提醒。页面和提醒开关与 Claude Code 插件同一套（`sdk/libs/agents`），这里只写不一样的地方。

- 没有审批卡：Kimi Code 的钩子不能替用户答。要授权时岛上说它在终端里等你，点会话跳过去。
- 会话除了钩子，还从 `sessions/` 里的文件读：打开页面、改设置、文件有变化时读最近一天的，每个文件只读末尾 256 KB。
- 超过三十分钟没有新记录的「工作中」按空闲显示。

## 钩子

只有点「接上」才写 Kimi Code 的 `config.toml`（设置里的文件夹、或 `~/.kimi-code`）。`KIMI_CODE_HOME` 挪过位置的，要在设置里选那个文件夹。装好后一直收不到消息时，在 Kimi Code 里运行 `/reload` 或重开一次。

写进去的是 `# BEGIN fuyu next hooks` 和 `# END fuyu next hooks` 之间的一块 `[[hooks]]`，放在文件末尾。事件：`SessionStart`、`UserPromptSubmit`、`PermissionRequest`、`PermissionResult`、`Stop`、`StopFailure`、`Interrupt`、`SessionEnd`，全走 `relay status kimiCode`。命令行由 `relay/v1` 的 `hook_line` 给。

- 旧版浮屿的钩子在时按钮是「接管」：换掉它的标记块，原文件另存为 `config.toml.before-fuyu-next`。点「断开」、停用或卸载插件时放回。
- `config.toml` 读不出来、不是合法 TOML，或把 `hooks` 写成内联数组、表时不改它。
