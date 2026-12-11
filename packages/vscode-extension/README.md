# Fuyu for VS Code

[中文](#中文)

[Fuyu](https://github.com/TixXin/fuyu) is a floating island for Windows and macOS that shows your AI agent sessions (Claude Code, Codex and more). Clicking a session brings its window to the front. When the session runs in a terminal inside VS Code (or Cursor, Windsurf, VSCodium), the island cannot pick the terminal by itself; with this extension installed it also shows the terminal panel and switches to that session's terminal.

The extension does nothing on its own. It only handles links of the form `vscode://tixxin.fuyu/focus?pids=…&title=…` that the island opens: it picks the terminal whose shell is one of the session's processes, or else the only terminal named like the session, and shows it. Nothing is sent anywhere.

Requires a Fuyu release from after the rename (the island looks for this extension, `tixxin.fuyu`, first; older islands only know the previous extension, `tixxin.focusd-island`). The island checks whether the extension is installed in that editor before opening a link, so you never get a prompt to install it.

### For plugin authors

If you write [Fuyu plugins](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md), the extension also gives you:

- completion, hover text and checks for the `fuyu` section of the plugin's `package.json`, from the same schema `fuyu-plugin check` uses (other `package.json` files are left alone);
- snippets: `fuyu-host`, `fuyu-handle`, `fuyu-publish`, `fuyu-command`, `fuyu-service`, `fuyu-test` in the host code, `fuyu-page`, `fuyu-collapsed`, `fuyu-settings`, `fuyu-window`, `fuyu-render` in `.tsx` window code;
- a "Fuyu: attach to the plugin host" debug configuration for `npx fuyu-plugin dev --inspect`;
- the command "Fuyu: Check plugin", which runs `npx fuyu-plugin check --json` in the plugin and puts what it finds in the Problems panel. Turn on `fuyu.checkOnSave` to run it whenever you save a file of the plugin.

## 中文

[Fuyu](https://github.com/TixXin/fuyu) 是 Windows 上的悬浮岛，会列出正在运行的 Claude Code 和 Codex 会话，点一下就把会话所在的窗口调到前面。会话跑在 VS Code（以及 Cursor、Windsurf、VSCodium）的终端里时，岛屿自己没法选中具体的终端；装上这个扩展后，它还会打开终端面板并切到这个会话的终端。

扩展本身不做任何事，只处理岛屿打开的 `vscode://tixxin.fuyu/focus?pids=…&title=…` 链接：找出 shell 进程属于这个会话的终端，找不到时用名字和会话标题一样的唯一终端，然后显示它。不向任何地方发送数据。

需要改名之后发布的浮屿（岛屿先找这个扩展 `tixxin.fuyu`；改名前的版本只认旧扩展 `tixxin.focusd-island`）。岛屿打开链接前会先确认这个编辑器装了扩展，所以不会弹出安装提示。

### 写插件时

写[浮屿插件](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md)时，扩展还提供：

- 插件 `package.json` 里 `fuyu` 段的补全、悬停说明和校验，规则和 `fuyu-plugin check` 用的是同一份（别的 `package.json` 不受影响）；
- 片段：宿主代码里的 `fuyu-host`、`fuyu-handle`、`fuyu-publish`、`fuyu-command`、`fuyu-service`、`fuyu-test`，`.tsx` 窗口代码里的 `fuyu-page`、`fuyu-collapsed`、`fuyu-settings`、`fuyu-window`、`fuyu-render`；
- 连 `npx fuyu-plugin dev --inspect` 的调试配置「Fuyu: attach to the plugin host」；
- 命令「Fuyu: Check plugin」：在插件里跑 `npx fuyu-plugin check --json`，结果放进问题面板。打开设置 `fuyu.checkOnSave`，保存插件里的文件时自动查。
