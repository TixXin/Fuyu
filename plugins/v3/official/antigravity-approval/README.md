# Antigravity 岛上审批 · Antigravity island approval

`@fuyu/antigravity-approval` · 浮屿官方插件（实验）· Windows / macOS

Antigravity（IDE、2.0 桌面版和 `agy` CLI）要跑命令前，先在浮屿岛上弹审批卡片：允许、拒绝，或交回 Antigravity 自己确认。卡片和 Claude Code 的一样，支持快捷键、「等你」状态和手机远控。

Antigravity 只有 `PreToolUse` 钩子、没有审批钩子，所以浮屿主程序不拦它的命令（见 issue #1880）。这个插件把拦截做成可选的：不装就和以前一样，装了才接管。

钩子看不到 Antigravity 有没有开 TURBO，所以按用法选一档：

| 审批方式 | 适合 | 做什么 |
|---|---|---|
| 不拦命令（新装默认） | 开了 TURBO | 不装钩子，命令照 Antigravity 自己的设置跑；Antigravity 提问时由浮屿主程序在岛上显示「等你」 |
| AI 分诊 | 开了 TURBO，又想留一道轻量把关 | 放行规则之外：高危命令（`rm -rf`、`git push --force`、`sudo`、改 `~/.ssh`、`curl … \| sh` 等）直接弹岛；其余的问「设置 › AI 服务」里的模型，判为低风险就交给 Antigravity，要看或拿不准才弹岛 |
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
| 只读命令（`ls`、`cat`、`rg`、`git -C … status / diff / log`、`gh -R … list / view / status`、`npm ls`、`docker ps`、`cargo tree --locked`、PowerShell 常见只读查询与无脚本块管道 cmdlet、`node --version` 这类常见工具的查版本等，可关；拿不准的一律问） | 直接交给 Antigravity |
| 命令按引号感知拆段（`;`、`&&`、`\|\|`、`\|`）后每一段都是只读命令或你填的放行开头（带命令替换或重定向的不算，只有 `2>&1` 和 `2>/dev/null` 这两种固定写法例外） | 直接交给 Antigravity |
| `agy` CLI 设成 `always-proceed`，或命令命中它 `permissions` 的 allow / deny（可关；只对 agy CLI 的会话生效，桌面 App 和 IDE 不读） | 直接交给 Antigravity |
| 浮屿没开、审批关着 | 返回空结果，Antigravity 照它自己的设置走（见下面「没有答案时」） |
| 岛上点「交回」 | 返回空结果，由 Antigravity 自己确认 |
| AI 分诊：模型判为低风险 | 返回空结果，由 Antigravity 自己决定；模型只能让命令「不打扰」，**从不替你允许** |
| AI 分诊：模型没配、是云端模型而你没允许、15 秒内没答或出错 | 返回空结果，交给 Antigravity，不卡会话 |

### 没有答案时

同时要审批的命令很多时会排队，一条条问。很长的命令，卡片上只显示开头和结尾，并写明总长；要不要问，看的是整条命令。

| 情况 | 严格 | AI 分诊 |
|---|---|---|
| 卡片在岛上等满 2 分钟没人处理 | 拒绝，Antigravity 会看到原因 | 交回 Antigravity |
| 排队太久没轮到、轮到得晚等不满 2 分钟，或者没能弹出卡片 | 拒绝，Antigravity 会看到原因 | 拒绝，Antigravity 会看到原因 |
| 等的时候插件更新、停用或重启 | 拒绝，Antigravity 会看到原因 | 拒绝，Antigravity 会看到原因 |
| 浮屿没开、审批关着、岛暂时不弹卡片（勿扰、游戏模式等）、应答核对不上 | 交回 Antigravity | 交回 Antigravity |

轮到得晚的命令已经拒绝以后，卡片可能还在岛上留一会儿，这时点什么都不再起作用。

交回以后由 Antigravity 自己的设置决定：它设成要确认，就在它那边问你；它设成自动执行（TURBO、`always-proceed`），命令会直接跑。想要「没人点就不跑」，请把 Antigravity 自己也设成要确认。

### 只读判断管到哪里

- 只有能完整看懂、确定只是读取的命令才不问；看不懂的写法、少见的选项、没列出的程序都会问。
- 插件不知道 Antigravity 用哪个 shell 跑命令，所以同一条命令在 bash、zsh、PowerShell、cmd 里读法可能不同时就会问。Windows 上，单引号里带 `|`、`&`、`<`、`>` 的命令也因此会问，换成双引号就不问；引号后面紧接着别的文字、带 `%名字%` 的命令也会问。
- `cd <目录> && <只读命令>` 不问，目录要是写明的普通路径。
- 查版本只认常见工具的固定写法，不是任何程序加 `--version` 都算。
- `cargo tree`、`cargo metadata` 可能更新 `Cargo.lock`，带 `--locked` 或 `--frozen` 才不问；读剪贴板（`Get-Clipboard`）会问。
- 常见的存密码和密钥的地方会问：`.env`、`.netrc`、`.npmrc`、`~/.ssh`、`~/.aws`、`env`、`printenv`、`kubectl get secrets` 等。这不是全部：`docker inspect`、在整个目录里搜索之类的命令也可能带出密钥，内容会进入模型的上下文。
- `git status`、`git log`、`npm ls` 这类命令照常不问，但它们会读项目自己的配置，配置里可以指定要运行的程序：Git 的 `core.fsmonitor` 等（`git -C`、`--git-dir` 指到的别的仓库也一样）、yarn 的 `yarnPath`、pnpm 的 `.pnpmfile.cjs` 和 `packageManager`、cargo 的 `.cargo/config.toml` 和 `rust-toolchain.toml`。插件只看命令，不检查这些配置；打开来路不明的项目时，可以关掉「只读命令不打扰」。
- 有些只读命令会联网，照常不问：`npm view`、`npm outdated`、`cargo search`、`git remote show`、`gh` 和 `kubectl` 的查询。

## 设置

改了马上生效。

| 设置 | 默认 |
|---|---|
| 审批方式：不拦命令 / AI 分诊 / 严格（「设置 › AI 服务」没配模型时 AI 分诊不能选） | 不拦命令 |
| 允许把命令发给云端模型（AI 分诊、选的是云端模型时） | 关 |
| 只读命令不打扰（AI 分诊或严格时） | 开 |
| 照 agy CLI 的权限设置（AI 分诊或严格时） | 开 |
| 自己放行的命令开头（AI 分诊或严格时，一行一个） | 空 |

## 已知限制

- Antigravity 不告诉钩子当前是不是 TURBO 模式，IDE 和 App 的自动执行设置也读不到，只能靠只读判断压低误弹。
- 岛上允许后，Antigravity 自己的策略仍可能再问一次。
- 只拦 `run_command`，改文件等其他工具照旧由 Antigravity 处理。
- AI 分诊会误判：用 Gemma 4（26B）按插件的提示词测了 37 条真实命令，没有把会改东西的命令判成低风险，有 2 条普通命令（`npx prettier --write`、跑生成脚本）被多问了一次；经云端接口中位数约 6 秒，本机模型通常更快。高危规则不经过模型。

## 权限与数据

- `approvals:read`、`approvals:submit`：以 Antigravity 的名义把命令放进岛上的审批队列，并拿到你的选择。只能提交没有原生审批钩子的代理，卡片上会写「经插件『Antigravity 岛上审批』」。
- 本机只监听 `127.0.0.1` 的随机端口，每次启动换一把密钥。转发脚本用它给请求签名，不发送密钥本身，也只认签名对得上的应答，对不上就当没有答案；插件自己不联网。
- `ai/v1`（AI 分诊时）：把规则判断不了的命令（含路径和参数）发给「设置 › AI 服务」里的模型。本机模型直接用；云端模型要你打开「允许把命令发给云端模型」才会发。

---

## English

Before Antigravity (IDE, the 2.0 desktop app and the `agy` CLI) runs a command, a card on the Fuyu island lets you allow it, deny it or hand it back to Antigravity. It is the same card Claude Code gets, with shortcuts, the waiting status and the phone remote.

Antigravity has a `PreToolUse` hook but no approval hook, so Fuyu itself doesn't stop its commands (issue #1880). This plugin makes that opt-in.

Hooks can't see whether TURBO mode is on, so pick a mode:

- **Don't stop commands** (default for new installs; pick it with TURBO): no hook is installed and commands run under Antigravity's own settings. When Antigravity asks you a question, Fuyu itself shows it as waiting on the island.
- **AI triage** (for TURBO users who still want a light check): apart from the commands let through, high-risk ones (`rm -rf`, `git push --force`, `sudo`, changes to `~/.ssh`, `curl … | sh` and so on) always show a card; the rest go to the model in Settings › AI services, and a card shows only for those it wants a look at or isn't sure about. It can't be picked until a model is set up.
- **Strict**: apart from the commands let through, every command shows an approval card on the island first.

A 0.1.0 setup with approvals on becomes Strict after the upgrade.

### How to use

1. Turn on Approve on the island in Settings → AI Agent.
2. Install this plugin and pick Strict. It writes its own hook plugin to `~/.gemini/config/plugins/fuyu-antigravity-approval/` and leaves Fuyu's `fuyu` group and other tools' hooks alone.
3. Start a new Antigravity session (hooks load per session) and run a command that changes something.

Disabling or uninstalling the plugin, or quitting Fuyu, removes the hook folder.

### When it stays quiet

- Read-only commands (`ls`, `cat`, `rg`, `git -C … status / diff / log`, `gh -R … list / view / status`, `npm ls`, `docker ps`, `cargo tree --locked`, common PowerShell read-only queries and script-block-free pipeline cmdlets, version checks of common tools such as `node --version` and so on; can be turned off) go straight to Antigravity. Anything it isn't sure about is asked.
- A command whose every quote-aware part (split at `;`, `&&`, `||` and `|`) is read-only or starts with one of your own allowed starts goes straight to Antigravity; commands with command substitutions or redirects don't count, except the two fixed forms `2>&1` and `2>/dev/null`.
- (agy CLI sessions only; the desktop App and the IDE don't read these) When the `agy` CLI is set to `always-proceed`, or a command matches its `permissions` allow or deny rules (can be turned off), Antigravity decides.
- If Fuyu or its approvals are off, the hook returns an empty result and Antigravity follows its own settings (see "When there is no answer").
- Hand back on the island returns an empty result too.
- In AI triage, a command the model calls low risk returns an empty result and Antigravity decides. The model can only let a command pass quietly, **never allow it for you**. With no model, a cloud model you haven't allowed, no answer within 15 seconds or an error, Antigravity decides too.

### When there is no answer

When many commands need approval at once, they wait in line and are asked one by one. For a very long command the card shows only the start and the end, and says how long it is; whether to ask is decided on the whole command.

| Case | Strict | AI triage |
|---|---|---|
| The card was on the island for the full 2 minutes and nobody answered | Denied, and Antigravity sees why | Handed back to Antigravity |
| It waited in line too long, its turn came too late for the full 2 minutes, or the card could not be shown | Denied, and Antigravity sees why | Denied, and Antigravity sees why |
| The plugin was updated, turned off or restarted meanwhile | Denied, and Antigravity sees why | Denied, and Antigravity sees why |
| Fuyu or its approvals are off, the island isn't showing cards for now (Do Not Disturb, game mode and so on), or the answer can't be verified | Handed back to Antigravity | Handed back to Antigravity |

When a command whose turn came late has been denied, its card can stay on the island for a moment; clicking it then changes nothing.

Once handed back, Antigravity's own settings apply: if it is set to ask, it asks you there; if it is set to run on its own (TURBO, `always-proceed`), the command runs. If you want "no answer means it doesn't run", set Antigravity itself to ask.

### What the read-only check covers

- Only commands it can read in full and knows to be reads pass quietly. Forms it can't follow, uncommon options and unlisted programs are asked about.
- The plugin can't tell which shell Antigravity uses, so it asks when bash, zsh, PowerShell and cmd could read the same command differently. On Windows this includes single-quoted text with `|`, `&`, `<` or `>`; with double quotes it passes. Text that follows a closing quote without a space and names such as `%cd%` are asked about too.
- `cd <folder> && <read-only command>` passes when the folder is a plain, written-out path.
- Version checks count only for common tools in their usual form, not for any program followed by `--version`.
- `cargo tree` and `cargo metadata` can update `Cargo.lock`, so they pass only with `--locked` or `--frozen`. Reading the clipboard (`Get-Clipboard`) is asked about.
- Common places for passwords and keys are asked about: `.env`, `.netrc`, `.npmrc`, `~/.ssh`, `~/.aws`, `env`, `printenv`, `kubectl get secrets` and so on. The list isn't complete: `docker inspect` or a search through a whole folder, for example, can also show secrets, and what a command prints goes into the model's context.
- Some read-only commands use the network and still pass: `npm view`, `npm outdated`, `cargo search`, `git remote show`, and `gh` and `kubectl` queries.
- Commands such as `git status`, `git log` and `npm ls` still pass quietly, but they read the project's own configuration, which can name programs to run: Git's `core.fsmonitor` and similar (also in another repository given with `git -C` or `--git-dir`), yarn's `yarnPath`, pnpm's `.pnpmfile.cjs` and `packageManager`, and cargo's `.cargo/config.toml` and `rust-toolchain.toml`. The plugin looks at the command only, not at that configuration; for a project you don't trust, turn off "Let read-only commands through".

### Known limits

- Hooks aren't told whether TURBO mode is on, and the IDE and App auto-run settings can't be read.
- After you allow on the island, Antigravity's own policy may still ask again.
- Only `run_command` is checked.
- AI triage makes mistakes. With Gemma 4 (26B) and the plugin's prompt, none of 37 real commands that change things was marked low risk, and 2 ordinary ones (`npx prettier --write`, running a generator script) asked once too often. Through the cloud API the median answer took about 6 seconds; local models are usually faster. High-risk rules never go to the model.

### Permissions and data

- `approvals:read` and `approvals:submit` put the command in the island's approval queue in Antigravity's name and get your answer back. Plugins can only submit for agents that have no approval hook of their own, and the card says it came through this plugin.
- It listens on a random port on `127.0.0.1` only, with a new key at every start. The relay script signs its requests with the key instead of sending it, and believes only an answer whose signature matches; anything else counts as no answer. The plugin itself makes no network requests.
- `ai/v1` (AI triage only): commands the rules can't settle, paths and arguments included, go to the model in Settings › AI services. A local model is used as is; a cloud model gets them only after you turn on "Allow sending commands to a cloud model".
