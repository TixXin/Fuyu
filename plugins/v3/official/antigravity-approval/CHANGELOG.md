# 更新记录 · Changelog

## 0.4.8

- Windows 上从别的终端启动浮屿时，钩子命令也写全路径。

- On Windows, the hook command also uses the full program path when Fuyu is started from another terminal.

## 0.4.7

- Windows 上的钩子命令改成写全路径。

- On Windows, the hook command now uses the full program path.

## 0.4.6

- 同时要审批的命令很多时也会一条条问；很长的命令也会问，卡片上显示开头和结尾，并写明总长。
- 「严格」下没等到答案的命令改为拒绝，Antigravity 会看到原因；「AI 分诊」下没能弹出卡片的命令也一样。

- Commands are still asked about one by one when many need approval at once. Very long commands are asked about too: the card shows the start and the end, and says how long the whole command is.
- In Strict, a command that gets no answer is now denied and Antigravity is told why. In AI triage, the same goes for a command whose card could not be shown.

## 0.4.5

- 修复：文件一时读不出或损坏时，你选的模式和放行的命令会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 审批设置读不出或损坏、又没有备份时，先按最严的来（除了只读命令，每条命令都在岛上问），设置页会提醒你重新选一次；以前会悄悄变回「不拦命令」。
- 放行的命令没存上时，你刚写的几行会和读回来的名单并在一起，再点一次不会盖掉原来的。

- Fixed: the mode and the allowed commands you set could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- When the approval settings can't be read or are damaged and there is no backup, the strictest mode applies (every command except read-only ones asks on the island) and the settings page asks you to pick a mode again. Before, it silently went back to not stopping commands.
- When the allowed commands can't be saved, the lines you wrote are joined with the list read back, so saving again no longer replaces it.

## 0.4.4

- 只读判断更严格：只有能完整看懂、确定只是读取的命令才不问，拿不准的一律在岛上问。常见的只读命令照旧不打扰。
- 几种常见写法不再多问：`cd <目录> && <只读命令>`、`2>&1`、`2>/dev/null`、更多 git 查询（`git branch`、`git tag -l`、`git stash list`、`git grep`、`git reflog` 等）、`command -v`、`test`、`jq`、`nl`、`shasum`。
- 读取常见的存密码和密钥的地方（`.env`、`.netrc`、`.npmrc`、`env`、`printenv`、`kubectl get secrets` 等）现在会问。
- `cargo tree`、`cargo metadata` 要带 `--locked` 或 `--frozen` 才不问；读剪贴板（`Get-Clipboard`）、`yarn list` 现在会问。
- 钩子和插件之间的本机通信改为签名，并核对应答；对不上就当没有答案。钩子会自动更新，不用重装。
- 说明里写清了没有答案时由 Antigravity 按自己的设置决定，以及只读判断管到哪里。

- Stricter read-only check: only commands the plugin can read in full and knows to be reads pass quietly; anything it isn't sure about is asked on the island. Everyday reading commands still pass.
- Several common forms no longer ask: `cd <folder> && <read-only command>`, `2>&1`, `2>/dev/null`, more git queries (`git branch`, `git tag -l`, `git stash list`, `git grep`, `git reflog` and others), `command -v`, `test`, `jq`, `nl` and `shasum`.
- Reading common places for passwords and keys (`.env`, `.netrc`, `.npmrc`, `env`, `printenv`, `kubectl get secrets` and so on) is now asked about.
- `cargo tree` and `cargo metadata` pass only with `--locked` or `--frozen`; reading the clipboard (`Get-Clipboard`) and `yarn list` are now asked about.
- Local traffic between the hook and the plugin is now signed and the answer is verified; one that doesn't match counts as no answer. The hook updates itself, with nothing to reinstall.
- The README now spells out that Antigravity's own settings decide when there is no answer, and what the read-only check covers.

## 0.4.3

- 只读判断更严：会连命令的参数一起看，参数让命令不再只是读取的，会照常询问。
- 修复 AI 分诊较慢时，在岛上较晚点的「拒绝」没有生效的问题：钩子等待时间从 130 秒加长到 150 秒。
- 修复删除钩子目录失败一次后，设置页一直打不开、审批停在原状态，要重启浮屿才恢复的问题。
- 修复打开「在岛上审批」后，设置页仍提示审批服务没开的问题。

- Stricter read-only check: it now looks at a command's arguments too, and asks as usual when they make it more than a read.
- Fixed a late Deny on the island being ignored when AI triage was slow: the hook now waits 150 seconds instead of 130.
- Fixed the settings page failing to load and approvals staying stuck until Fuyu restarted after the hook folder could not be deleted once.
- Fixed the settings page still saying approvals were off after they had been turned on.

## 0.4.2

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.17-beta.4）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.17-beta.4) with the interfaces and permissions actually required.

## 0.4.1

- 修复全新安装（尚无数据目录）时保存设置报 `ENOENT` 且被设置页静默吞掉、导致审批模式存不下且本地端口不开启的问题：写入 `config.json` 前自动创建数据目录，改用先写临时文件再原子替换以防半截损坏；写入失败时不改动当前生效配置，并将错误报回设置页回滚界面状态、显示「没保存成功」和具体原因。

- Fixed an issue on fresh installs (before `ctx.dataDir` exists) where saving settings failed with `ENOENT` and was silently swallowed by the settings page, leaving the mode unsaved and the local port closed: `ctx.dataDir` is now created automatically and `config.json` is written via a temporary file with atomic replacement; write failures no longer mutate the active config and are surfaced in the settings UI with rollback and the failure reason.

## 0.4.0

- 改进只读命令解析（issue #1999）：
  - 支持跳过常见安全全局参数与 POSIX 环境变量前缀后再识别子命令（如 `git -C <path> status`、`git --no-pager log`、`gh -R owner/repo pr list`、`pnpm --dir … ls`、`cargo --manifest-path … tree`、`kubectl -n … get`），刻意不放过 `git -c` 以防配置注入。
  - POSIX 与 PowerShell 只读规则分离维护，补齐 `Select-Object`、`Where-Object`（仅无 `{ ... }` 脚本块的属性比较语法）、`Measure-Object`、`Format-Table`、`Format-List`、`Sort-Object`、`Group-Object`、`Out-String`、`ConvertTo-Json` 等常用只读管道 cmdlet 及别名。
  - 改为引号感知拆段与重定向检查，不再把 `gh … --jq '… | …'`、`Select-String -Pattern "a|b"` 等引号内的 `|`、`;`、`>` 误拆或误判为重定向；未闭合引号与非单引号内的 `$(...)` / 反引号保持拦截。

- Improve read-only command parsing (issue #1999):
  - Skip safe global options and leading POSIX env assignments before matching subcommands (e.g. `git -C <path> status`, `git --no-pager log`, `gh -R owner/repo pr list`, `pnpm --dir … ls`, `cargo --manifest-path … tree`, `kubectl -n … get`), while still blocking `git -c` config overrides.
  - Maintain separate POSIX and PowerShell read-only tables and cover common PowerShell pipeline cmdlets (`Select-Object`, `Where-Object` without `{ ... }` script blocks, `Measure-Object`, `Format-Table`, `Format-List`, `Sort-Object`, `Group-Object`, `Out-String`, `ConvertTo-Json`) and aliases.
  - Parse quotes when splitting chained commands and checking redirects so `|` / `;` / `>` inside quoted arguments such as `--jq '… | …'` or `Select-String -Pattern "a|b"` are preserved, while unclosed quotes and unquoted/double-quoted `$(...)` or backticks remain blocked.

## 0.3.1

- 修复 Antigravity 2.0 下 `PreToolUse` 钩子输出 `{}` 会被判为拒绝的问题（issue #1998）：放行、交回与异常兜底改为空 stdout + 退出码 0；`hooks.json` 缺文件兜底改为 `else exit /b 0`（Windows）/ `|| true`（macOS）。
- 修复卸载或停用插件时本地审批端口与钩子目录清理竞态：增加 `disposed` 守卫、关闭全部活动连接并等待异步清理结束。

- Fix Antigravity 2.0 denying `PreToolUse` hooks that write `{}` to stdout (issue #1998): quiet pass-through, hand-back and fallback paths now exit 0 with empty stdout, and the missing-file guard in `hooks.json` falls back to `else exit /b 0` (Windows) / `|| true` (macOS).
- Harden plugin disposal on uninstall: guard in-flight startup against disposal, close active keep-alive connections and return the stop promise from `ctx.effect`.

## 0.3.0

- 新增第三档「AI 分诊」（issue #1941）：放行规则之外，高危命令（`rm -rf`、`git push --force`、`sudo`、改 `~/.ssh`、`curl … | sh` 等）直接弹到岛上，其余的先问「设置 › AI 服务」里的模型，判为低风险就交给 Antigravity，要看或拿不准才弹岛。模型只能让命令「不打扰」，从不替你允许；没配、15 秒内没答或出错一律交给 Antigravity。
- 默认只用本机模型；选的是云端模型时，要打开「允许把命令发给云端模型」才会把命令发出去。
- 最近的命令里多两种结果：「AI：低风险」「AI 没答，未拦」。

- New third mode, AI triage (issue #1941): apart from the commands let through, high-risk ones (`rm -rf`, `git push --force`, `sudo`, changes to `~/.ssh`, `curl … | sh` and so on) always show a card, and the rest first go to the model in Settings › AI services; Antigravity decides on those it calls low risk, and a card shows for the rest. The model can only let a command pass quietly, never allow it; with no model, no answer within 15 seconds or an error, Antigravity decides.
- Only local models are used by default; with a cloud model, commands are sent only after you turn on "Allow sending commands to a cloud model".
- Recent commands show two new results: "AI: low risk" and "No AI answer".

## 0.2.0

- 分两档：「不拦命令」（开了 TURBO 选这个，新装默认）和「严格」（在岛上审批会改东西的命令）。0.1.0 里开着审批的配置升级后是「严格」，行为不变。Antigravity 提问时的「等你」提醒由浮屿主程序负责（issue #1880、#1939）。
- 可以自己填放行的命令开头，一行一个；命令拆段后每一段都命中才放行。
- 只读命令多认了一批常见查询：`gh … list / view / status`、`npm ls / view`、`pnpm why`、`docker ps / images`、`cargo tree`、`kubectl get`、`<命令> --version` 等。
- 说明写清「照 agy CLI 的权限设置」只对 agy CLI 的会话生效，桌面 App 和 IDE 不读。

- Two modes: "Don't stop commands" (pick it with TURBO; the default for new installs) and "Strict" (approve commands that change things on the island). A 0.1.0 setup with approvals on becomes Strict, so nothing changes. Fuyu itself shows Antigravity's questions as waiting on the island (issues #1880, #1939).
- Add your own allowed command starts, one per line; a command passes only when every part of it is covered.
- More common queries count as read-only: `gh … list / view / status`, `npm ls / view`, `pnpm why`, `docker ps / images`, `cargo tree`, `kubectl get`, `<command> --version` and others.
- The hint now says "Follow the agy CLI permissions" applies to agy CLI sessions only; the desktop App and the IDE don't read them.

## 0.1.0

- 第一版（实验）：Antigravity 跑 `run_command` 前在岛上弹审批卡片，可以允许、拒绝或交回；只读命令和 `agy` CLI 自己已有规则的命令不打扰；浮屿没开、超时或出错时一律交给 Antigravity 自己处理。

- First version (experimental): before Antigravity runs `run_command`, a card on the island lets you allow, deny or hand it back; read-only commands and commands the `agy` CLI already has rules for pass quietly; if Fuyu is off, times out or fails, Antigravity decides on its own.
