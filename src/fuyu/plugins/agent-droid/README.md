# Droid

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看 Droid 的会话、答它的审批。页面、审批卡和提醒开关与 Claude Code 插件同一套（`sdk/libs/agents`），这里只写不一样的地方。

- 审批卡出在 `PreToolUse`：`Bash`、`Execute`、`RunCommand`、`Edit`、`Write`、`MultiEdit` 之前问，Droid 开着自动放行时也一样（旧版同样）。不答的话，过一会儿照 Droid 自己的办法走；点「回终端处理」时 Droid 会在终端里再问一次。
- 会话除了钩子，还从 `sessions/` 里的文件读：最近一天的，每个文件只读开头 64 KB 和末尾 256 KB。

## 钩子

只有点「接上」才写。在设置里的文件夹或 `~/.factory` 下：有 `hooks.json`（或 `hooks/hooks.json`）就写它，否则写 `settings.json` 的 `hooks`。`FACTORY_HOME` 挪过位置的，要在设置里选那个文件夹。事件见 `src/lib.rs` 的 `WANTED`，命令用 `relay/v1` 给的那一条。

旧版浮屿的钩子在时按钮是「接管」：换掉它的条目，原文件另存一份（文件名末尾加 `.before-fuyu-next`）。点「断开」、停用或卸载插件时放回。
