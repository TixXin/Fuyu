# opencode、MiMo Code

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看这两家的会话、答它们的审批和提问。页面、审批卡和提醒开关与其他代理插件同一套（`sdk/libs/agents`），这里只写不一样的地方。

- 两家都不跑命令钩子，跑的是 JavaScript 插件：`src/fuyu-relay.js`。安装时填进中继程序的路径和代理名，写成 `<配置文件夹>/plugin/fuyu-relay.js`。
- 插件不经任何 shell，直接起中继程序：`fuyu relay <status|approval|ask> <opencode|mimo>`，正文走标准输入。中继不认识这两家的回话格式，所以卡片按插件读的格式回（`Harness::OWN_ANSWERS`）：`{"reply":"once|always|reject"}` 或 `{"answers":[[…]]}`。没有回话就什么都不做，opencode 自己的提示照常在终端里。
- 会话只来自插件上报的事件，装之前开着的会话要重开才出现。

## 文件夹

opencode：设置里的文件夹，否则 `$XDG_CONFIG_HOME/opencode`，否则 `~/.config/opencode`。MiMo Code：设置里的文件夹，否则 `$MIMOCODE_HOME/config`，否则 `$XDG_CONFIG_HOME/mimocode`，否则 `~/.config/mimocode`。配置或数据文件夹有一个在，才算这台电脑上装了它。环境变量靠钩子带来，现在的中继还不带这几个，挪过位置的要在设置里选。

旧版浮屿的 `fuyu-island.js` 在时按钮是「接管」：另存为 `fuyu-island.js.before-fuyu-next`，原处换成空插件。点「移除插件」、停用或卸载本插件时放回。
