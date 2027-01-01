# Codex

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看 Codex 的会话，答它的审批。和 Claude Code 共用 `sdk/libs/agents`，这里只写不一样的地方。

- 审批卡：允许、拒绝、回终端处理。命令按代码、补丁按差异显示，Codex 说的理由写在卡顶。Codex 在钩子返回前不在终端里弹自己的授权框，想在终端里答就点「回终端处理」。
- Codex 自己审批（`auto_review`）或从不询问的会话，主程序直接交回，岛上不出卡。
- 打断（Esc）后会话回到空闲，还在等的卡交回终端。
- Codex 没有「提问」和「计划待批」的钩子，这两种卡不会出现。

## 钩子

只有点「接上」才写 Codex 的 `config.toml`（设置里的文件夹、`CODEX_HOME` 或 `~/.codex`；`CODEX_HOME` 从钩子带来，收到第一条消息后认）。装完要在 Codex 里信任：下次启动看到「Hooks need review」时选「Trust all and continue」，或打开 `/hooks`。收到第一条钩子消息之前页面上一直写着这一步。钩子内容变了（修复、停用后再启用）Codex 会要求重新信任。

写进去的是 `# BEGIN fuyu next hooks` 和 `# END fuyu next hooks` 之间的一块，放在用户自己的钩子之后、别的表之前。事件：`SessionStart`、`UserPromptSubmit`、`PermissionRequest`、`PostToolUse`、`Stop`、`Interrupt`、`SessionEnd`。`PermissionRequest` 走 `relay approval codex`，其余走 `relay status codex`。

- Codex 写进块里的信任记录留在块里，修复时保留；移除钩子时一起去掉。
- Codex 写进块里的别的表（信任的文件夹、MCP 服务器）和用户自己加的钩子，在打开页面或新会话开始时挪到块外面。
- 旧版浮屿的钩子在时按钮是「接管」：换掉它的标记块。点「断开」、停用或卸载插件时把它放回去。
- `config.toml` 读不出来、不是合法 TOML，或把 `hooks` 写成内联表、数组时不改它。
