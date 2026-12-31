# Copilot CLI

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看 Copilot CLI 的会话、答它的审批。页面、审批卡和提醒开关与 Claude Code 插件同一套（`sdk/libs/agents`），这里只写不一样的地方。

- 审批卡只有「允许」「拒绝」「回终端处理」。`PermissionRequest` 在 Copilot 自己的放行规则之前触发，所以规则本来会放行的调用也会出卡；不答的话，过一会儿照 Copilot 自己的办法走。
- 会话除了钩子，还从 `session-state/` 里的文件读：最近一天的，每个文件只读末尾 256 KB。

## 钩子

只有点「接上」才写 `hooks/fuyu-relay.json`（在设置里的文件夹或 `~/.copilot` 下）。`COPILOT_HOME` 挪过位置的，要在设置里选那个文件夹。事件见 `src/lib.rs` 的 `WANTED`，命令用 `relay/v1` 给的那一条，写在 `command` 里。

不装 `PreToolUse`：Copilot 把这个钩子的任何出错当成拒绝，命令一旦跑不起来，每一次工具调用都会被拒。

旧版浮屿写的是同一个文件夹里的 `fuyu-island.json`，而且按文件名认自己的钩子，所以这里另用一个名字。它的钩子在时按钮是「接管」：把它的条目从那个文件里摘掉，原文件另存为 `fuyu-island.json.before-fuyu-next`。点「断开」、停用或卸载插件时放回。
