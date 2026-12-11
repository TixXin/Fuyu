# Antigravity 岛上审批 · Antigravity island approval

`@fuyu/antigravity-approval` · 浮屿官方插件（实验）· Windows / macOS

Antigravity（IDE、2.0 桌面版和 `agy` CLI）要跑命令前，先在浮屿岛上弹审批卡片：允许、拒绝，或交回 Antigravity 自己确认。卡片和 Claude Code 的一样，支持快捷键、「等你」状态和手机远控。

Antigravity 只有 `PreToolUse` 钩子、没有审批钩子，所以浮屿主程序不拦它的命令（见 issue #1880）。这个插件把拦截做成可选的：不装就和以前一样，装了才接管。

钩子看不到 Antigravity 有没有开 TURBO，所以按用法选一档：

| 审批方式 | 适合 | 做什么 |
|---|---|---|
| 不拦命令（新装默认） | 开了 TURBO | 不装钩子，命令照 Antigravity 自己的设置跑；Antigravity 提问时由浮屿主程序在岛上显示「等你」 |
| 严格 | 没开 TURBO、想在岛上把关 | 放行的命令之外，每条命令先在岛上弹审批卡片 |

0.1.0 里开着审批的，升级后是「严格」。

## 怎么用

1. 先在「设置 → AI Agent」打开「在岛上审批」。
2. 装上这个插件，审批方式选「严格」，它会在 `~/.gemini/config/plugins/fuyu-antigravity-approval/` 写一个独立的钩子插件，不动浮屿自己写的 `fuyu` 组和别的工具的钩子。
3. 在 Antigravity 里新开会话（改钩子后要新会话才生效），跑一条会改东西的命令，岛上就会弹卡片。

停用或卸载这个插件、关掉浮屿，钩子目录会一并删掉。

## 什么时候不打扰

| 情况 | 结果 |
|---|---|
| 只读命令（`ls`、`cat`、`rg`、`git status / diff / log`、`gh … list / view / status`、`npm ls`、`docker ps`、`cargo tree`、`<命令> --version` 等，可关） | 直接交给 Antigravity |
| 命令拆段（`;`、`&&`、`\|\|`、`\|`）后每一段都是只读命令或你填的放行开头（带重定向的不算） | 直接交给 Antigravity |
| `agy` CLI 设成 `always-proceed`，或命令命中它 `permissions` 的 allow / deny（可关；只对 agy CLI 的会话生效，桌面 App 和 IDE 不读） | 直接交给 Antigravity |
| 浮屿没开、审批关着、2 分钟没处理、出错 | 返回空结果，Antigravity 照它自己的设置走，会话不会卡住 |
| 岛上点「交回」 | 返回空结果，由 Antigravity 自己确认 |

## 设置

改了马上生效。

| 设置 | 默认 |
|---|---|
| 审批方式：不拦命令 / 严格 | 不拦命令 |
| 只读命令不打扰（严格时） | 开 |
| 照 agy CLI 的权限设置（严格时） | 开 |
| 自己放行的命令开头（严格时，一行一个） | 空 |

## 已知限制

- Antigravity 不告诉钩子当前是不是 TURBO 模式，IDE 和 App 的自动执行设置也读不到，只能靠只读判断压低误弹。
- 岛上允许后，Antigravity 自己的策略仍可能再问一次。
- 只拦 `run_command`，改文件等其他工具照旧由 Antigravity 处理。

## 权限与数据

- `approvals:read`、`approvals:submit`：以 Antigravity 的名义把命令放进岛上的审批队列，并拿到你的选择。只能提交没有原生审批钩子的代理，卡片上会写「经插件『Antigravity 岛上审批』」。
- 本机只监听 `127.0.0.1` 的随机端口，转发脚本带一次性密钥；不联网。

---

## English

Before Antigravity (IDE, the 2.0 desktop app and the `agy` CLI) runs a command, a card on the Fuyu island lets you allow it, deny it or hand it back to Antigravity. It is the same card Claude Code gets, with shortcuts, the waiting status and the phone remote.

Antigravity has a `PreToolUse` hook but no approval hook, so Fuyu itself doesn't stop its commands (issue #1880). This plugin makes that opt-in.

Hooks can't see whether TURBO mode is on, so pick a mode:

- **Don't stop commands** (default for new installs; pick it with TURBO): no hook is installed and commands run under Antigravity's own settings. When Antigravity asks you a question, Fuyu itself shows it as waiting on the island.
- **Strict**: apart from the commands let through, every command shows an approval card on the island first.

A 0.1.0 setup with approvals on becomes Strict after the upgrade.

### How to use

1. Turn on Approve on the island in Settings → AI Agent.
2. Install this plugin and pick Strict. It writes its own hook plugin to `~/.gemini/config/plugins/fuyu-antigravity-approval/` and leaves Fuyu's `fuyu` group and other tools' hooks alone.
3. Start a new Antigravity session (hooks load per session) and run a command that changes something.

Disabling or uninstalling the plugin, or quitting Fuyu, removes the hook folder.

### When it stays quiet

- Read-only commands (`ls`, `cat`, `rg`, `git status / diff / log`, `gh … list / view / status`, `npm ls`, `docker ps`, `cargo tree`, `<command> --version` and so on; can be turned off) go straight to Antigravity.
- A command whose every part (split at `;`, `&&`, `||` and `|`) is read-only or starts with one of your own allowed starts goes straight to Antigravity; commands with redirects don't count.
- (agy CLI sessions only; the desktop App and the IDE don't read these) When the `agy` CLI is set to `always-proceed`, or a command matches its `permissions` allow or deny rules (can be turned off), Antigravity decides.
- If Fuyu is off, approvals are off, nobody answers within 2 minutes or anything fails, the hook returns an empty result and Antigravity follows its own settings, so sessions never get stuck.
- Hand back on the island returns an empty result too.

### Known limits

- Hooks aren't told whether TURBO mode is on, and the IDE and App auto-run settings can't be read.
- After you allow on the island, Antigravity's own policy may still ask again.
- Only `run_command` is checked.

### Permissions and data

- `approvals:read` and `approvals:submit` put the command in the island's approval queue in Antigravity's name and get your answer back. Plugins can only submit for agents that have no approval hook of their own, and the card says it came through this plugin.
- It listens on a random port on `127.0.0.1` only, and the relay script carries a one-time key. No network access.
