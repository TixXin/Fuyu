---
status: implemented
task: E113.19.20
last_reviewed: 2026-12-20
---

# 手机上新建会话的设计

状态：已拍板并完成首版实现（2026-12-20 总管拍板：第八节七个待拍板点一律按文档推荐项执行；已本机核实 `~/.claude.json` 的 `projects.<abs-path>.hasTrustDialogAccepted` 字段存在并接入内核校验；手机端入口由 `NEW_SESSION_ENABLED = false` 门控，待独立安全审查与 Mac 真机实测通过后开启）。任务见 [E113.19.20](../tasks/0-archive/E/E113.19.20.md)，协议总表见 [mobile-agent-protocol.md](plugins/mobile-agent-protocol.md)，已有安全复审见 [security-review.md](../investigations/mobile/security-review.md)。

这项能力等于让手机在电脑上启动一个能读写文件、能跑命令的程序，是整个手机远控里风险最高的一项。本方案的取舍一律先看安全，再看方便。

## 一、现状与依据

### 1. 电脑上已经有「手机让电脑起进程」的能力，只是只能续聊

- 内核的 L1 通道 `ClaudeCli` / `CodexCli` / `AgyCli`（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs` 的 `L1Channel`）：会话不在跑、本机、不是 GUI 会话、`cwd` 还在时，`resolve_l1_channel_with` 选这条通道，`send_l1_channel` 调 `spawn_cli_command` 起一个 `claude --resume <id> -p …`（正文走标准输入）/ `codex exec resume … -- <id> -`（正文走标准输入）/ `agy --conversation <id> … -p=<prompt>` 子进程（`Command::new`、`current_dir(cwd)`、`CREATE_NO_WINDOW`、agy 的 stdin 为空，stderr 丢弃，等 120 ms 看是否立刻退出）。
- 子进程由内核记着：`control/interrupt.rs` 的 `track` 把 `Child` 放进按 `(provider, sessionId)` 索引的表，`control.interrupt` 能结束它（Windows 用 `taskkill /T` 连子进程一起，macOS / Linux 只 `child.kill()` 直接子进程）。
- Claude 的 stdout 接管道读流（`relay_claude_stream` → `transcript::start_relay`），这是手机看到边写边显示的来源。
- 起进程的参数拼法：`build_claude_resume_args` / `build_codex_resume_args` / `build_agy_resume_args`，手机发来的正文：Claude、Codex 由 `cli_stdin::feed` 另起线程写进子进程标准输入并关闭管道，参数里不含正文（Codex 的位置参数是 `-`）；agy 仍写成 `-p=<正文>`（它的标准输入只收 `--input-format stream-json` 的逐行 JSON，没核实过消息格式，保持原样）；`permission_mode` 只认 `default` / `acceptEdits` / `plan`（`CLAUDE_PERMISSION_MODES`），没有跳过权限。
- Rust 入口：`src/desktop/tauri/src/agent_status/control.rs` 的 `#[host_service("agents.control.sendL1")]` 等，只查「AI Agent 开着」（`switched_on`）和参数格式，**不查调用方是谁**。调用方把关在 JS：`packages/plugin-base/src/host/rust.mjs` 只让内置插件直接调 Rust；`src/desktop/ui/features/agent-status/host/desktopControlGate.mjs` 的 `desktopControlAllowed` 只放行手机桥宿主和拿到「能控制电脑」授权的插件。

**没有「新起一个会话」的现成能力**：所有通道都要求先有一个已知的 `sessionId` 和它记录里的 `cwd`，`build_*_resume_args` 都以续聊为前提。

### 2. 手机桥上的授权现状

- `control.sendPrompt`（`plugins/v3/official/mobile-bridge/src/handlers.ts`）对已配对手机**默认就开放**：「允许远程控制桌面」（`BridgeConfig.allowDesktopControl`，`plugins/v3/official/mobile-bridge/src/model.ts`，默认 `false`）只管会把窗口拉到前台的 L2 通道（`capabilitiesForPhone`、`foregroundAllowed`）。也就是说，今天一台已配对手机在不打开任何开关的情况下，就能让电脑在某个已有会话的目录里起 `claude -p` 子进程（复审 S-04 也写了这一点）。新建会话不能沿用这个默认。
- `allowDesktopControl` 存在手机桥插件自己的配置里，由插件设置页经 `ctx.clients.handle(METHODS.setConfig)`（`plugins/v3/official/mobile-bridge/src/host.ts`）改。手机调不到 `setConfig`，但插件代码本身能改它。
- 更稳的授权放法已有先例：手机表面授权 `mobile-surface-grants.json` 存在内核（`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/mobile_surface_grants.rs`），只能由 `settings` 窗口经 Tauri 命令改（`authorize_grant_window`，命令在 `src/desktop/tauri/src/plugin_kernel/mobile_surface.rs`），并且有按 `deviceId` 计的限流和审计。
- 幂等：`plugins/v3/official/mobile-bridge/src/sendOnce.ts` 按「手机 + `clientId`」记最近 500 条、24 小时，只在内存，手机桥重启就清空。
- Q-112（`docs/investigations/mobile/phase2-issues.md`）：第 3 版插件宿主不限制插件导入 `node:child_process`。所以「插件不能起进程」目前不是事实上的边界；新建会话的安全不能建立在「只有某段 JS 会调它」上，关键限制要落在内核里。

### 3. 各家代理能不能无界面新起一个会话（本机实测或本机 `--help`，2026-12-17）

| 代理 | 新起会话的命令 | 事先拿到会话 id | 第一句话怎么给（不进命令行） | 依据 |
|---|---|---|---|---|
| Claude Code 2.1.341 | `claude -p --session-id <uuid> --output-format stream-json --verbose --include-partial-messages --permission-mode <档>` | 能：`--session-id <uuid>`（「must be a valid UUID」），由电脑生成 | 从 stdin 读。本机 `claude -p < /dev/null` 报「Input must be provided either through stdin or as a prompt argument when using --print」，说明 stdin 是正式入口；带正文的真跑没做（要花额度） | 本机 `claude --help`、上面那条实测 |
| Codex 0.173.0 | `codex exec --json -s <沙箱档> -`（在目标目录里起，或 `-C <目录>`） | 不能事先指定；`--json` 的事件流里有 `thread.started`（带 `thread_id`），要读 stdout 拿 | `-` 或不给 PROMPT 时从 stdin 读（help 原文：「If not provided as an argument (or if `-` is used), instructions are read from stdin」） | 本机 `codex exec --help`；`thread.started` / `thread_id` 只在二进制字符串里看到，**没真跑核实** |
| Antigravity CLI（`agy`） | `agy -p --output-format stream-json --input-format stream-json` | 没查到能事先指定；新会话 id 从哪拿**没核实** | `--input-format stream-json` 从 stdin 读 NDJSON（help 写明） | 本机 `agy --help` |
| 其他（Cursor、WorkBuddy、DeepSeek 等 GUI 或只看状态的代理） | 不做 | — | — | 这些是 GUI 会话（`l1.rs` `is_gui_session`），没有无界面起法 |

几个影响安全的事实：

- **Claude Code 在 `-p` 下跳过「信任这个文件夹」对话框**（本机 `--help` 原文：「The workspace trust dialog is skipped when Claude is run in non-interactive mode … Only use this in directories you trust.」）。官方 hooks 文档也写到项目里技能的钩子「can run under `-p` in a folder you haven't trusted」。所以目录里的 `.claude/settings.json`（钩子、放行规则）会照常生效，**能在哪个目录起，本身就是信任边界**。
- **Claude `-p` 下的审批**：官方 hooks 文档（<https://code.claude.com/docs/en/hooks>，PermissionRequest 一节）写「In a `-p` run … with neither a `--permission-prompt-tool` nor a `canUseTool` callback, nobody can answer a prompt. A call that would prompt you is denied there unless something approves it, such as a PermissionRequest hook」。浮屿装在用户设置里的 `PermissionRequest` 钩子就是这个「something」，所以手机起的 Claude 会话的审批会照常进岛和手机的审批队列。这是从文档推出来的，**没实测**，列为第一步的验证项。
- Claude `--permission-mode` 本机可选值是 `acceptEdits`、`auto`、`bypassPermissions`、`manual`、`dontAsk`、`plan`（`default` 也被接受：`claude --permission-mode default --version` 正常输出，`bogus` 报错）。手机能选的只允许 `default`、`plan`，以及电脑端放开后的 `acceptEdits`；`auto`、`dontAsk`、`bypassPermissions` 都不行。
- Codex 的 `exec` 有 `--dangerously-bypass-approvals-and-sandbox`、`-s danger-full-access`、`--trust`、`--dangerously-bypass-hook-trust`、`--remote`；agy 有 `--dangerously-skip-permissions`、`--mode auto`。这些一律不拼，参数表写死在内核。

### 4. 新会话怎么进岛

岛靠扫描各家会话记录（Claude 是 `~/.claude/projects/<目录>/<id>.jsonl`）和钩子写的记录（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/session_records.rs`）认会话。`claude -p` 会跑用户设置里的钩子（`docs/features/agent-status-hooks.md` 里写了 `claude -p` 退出时会杀掉后台钩子），所以新会话起来后会像终端里开的一样出现在会话列表；跑完这一轮进程退出，之后手机再发消息就走已有的 `claude-cli` 续聊通道。**新会话不需要新的「会话列表」代码**，只需要电脑起完后把 id 告诉手机。

## 二、用户看到的流程

### 1. 电脑上先打开（一次）

浮屿设置 → AI Agent → 「手机新建会话」卡片（浮屿自己的设置窗口，不在手机桥插件页里，理由见「五」）：

1. 总开关「允许手机在这台电脑上新建 AI 会话」，默认关。打开时弹确认框，写明：手机能在下面勾选的文件夹里启动所选代理并替你发第一句话；代理能读写这些文件夹、执行命令（按权限档要你批准）；手机丢了先在这里关掉或解除配对。
2. 「哪些手机可以」：列出已配对手机，逐台勾选，默认都不勾。之后新配对的手机默认没有这项能力。
3. 「可以在哪些文件夹里起」：候选来自电脑上最近会话的 `cwd`（会话列表里本来就有）加「添加文件夹…」系统选择框；逐个勾选，最多 20 个。家目录本身、根目录、系统目录、浮屿数据目录、各代理配置目录（`~/.claude`、`~/.codex` 等）不让勾。
4. 「可以起哪些代理」：只列电脑上找得到命令行的（首版只有 Claude Code，见「八」）。
5. 「权限最多到哪一档」：默认「每步都问」（`default`），可改成「允许自动改文件」（`acceptEdits`）；没有更高的。
6. 下面是「最近从手机新建的会话」记录（时间、哪台手机、文件夹、代理、权限档、结果），可清空。

### 2. 手机上新建

1. 入口：首页会话列表顶栏（`src/mobile/src/ui/home/HomeTopbar.tsx`）右侧「新建」。只有当前选中的电脑声明了这项能力、且 `agents.newSessionOptions` 回 `allowed: true` 并至少有一个文件夹和一个代理时才出现；否则完全不出现，不显示灰按钮（灰按钮会让人以为坏了，也暴露能力存在）。
2. 新建页（单页表单，不分步）：
   - 电脑：多台电脑时可切，只列打开了这项能力的。
   - 文件夹：只能从电脑给的清单里选，显示电脑给的显示名和缩短的路径；**没有输入框**。
   - 代理：电脑给的清单。
   - 权限：电脑给的可选档（默认「每步都问」），选「允许自动改文件」时下面写一行它会放开什么（沿用审批里 `acceptEdits` 的说明文字）。
   - 第一句话：多行输入，最长 32 KB，不能为空；首版不带附件。
3. 点「在电脑上开始」：先过手机系统验证（面容 / 指纹 / 锁屏密码，复用 `src/mobile/src/core/biometricAuth.ts`，这里**不受「批准前验证」开关影响，始终要求**），再发请求。断线时按钮不可点，**不进待发队列**（`src/mobile/src/core/outbox.ts`），避免很久以后自动发出一个过期的「开新会话」。
4. 电脑回 `accepted` 后直接跳进会话页（`/session?provider=…&sessionId=…&desktopId=…`）。会话记录还没写出来时显示「正在电脑上启动…」，订阅 `transcript.subscribe` 等第一条消息；30 秒仍没有会话记录，显示「电脑上已启动，但还没看到会话记录」和「去电脑上看」，不自动重试。
5. 失败按错误码给中文说明和下一步（见「四」错误码表）。

### 3. 电脑上看得见

每次新建在岛上弹一条消息（不抢焦点）：「手机「<配对时的名字>」在 <文件夹显示名> 里新建了 Claude Code 会话」，点开进这条会话；同时写进上面的记录。手机名用配对时确认过的名字（`pairedName`），不用手机每次握手自报、可随时改的名字（复审 S-08 的教训）。

## 三、安全模型

### 1. 原则

- **默认关，只在电脑上亲手开**：开关、手机名单、文件夹清单、代理清单、权限上限五样都存在内核，只能由浮屿设置窗口经 Tauri 命令写（照 `authorize_grant_window` 的做法），手机、手机桥插件、任何插件都改不了。
- **手机只能「从清单里选」，不能「告诉电脑做什么」**：文件夹给不透明 id，代理给固定枚举，权限档给固定枚举；手机唯一的自由文本是第一句话，它只作为消息内容走 stdin 交给代理，不进命令行、不进环境变量、不进文件名。
- **关键判断全在内核**：手机桥、宿主 JS 层的校验是前置的方便检查；即使 JS 层被绕过（Q-112），内核也只会在用户勾过的文件夹里、用用户允许的代理和权限档、在限额内起进程，并且每次都留痕。

### 2. 能在哪些目录起

- 内核存 `{ id, path, label, addedAt }`，`id` 是勾选时生成的 128 位随机串，和路径无关（不用路径哈希，免得手机能拿路径去「猜」id）。
- 勾选时和每次起进程前各做一遍：`canonicalize` 得到真实路径，必须是已存在的目录；不得等于或位于家目录之上、根目录、系统目录、浮屿数据目录、各代理配置目录内；不得在 `/Volumes` 等可移除卷以外的网络路径上（Windows 拒 `\\` 开头的 UNC 路径）。
- 起进程前把这次 `canonicalize` 的结果和存的路径比，**不一样就拒**（`DIR_CHANGED`，防止有人把勾过的目录换成指向别处的链接），并用这个真实路径做 `current_dir`。
- 手机请求里出现 `path`、`cwd` 等任何多余字段，整条拒（`BAD_PARAMS`），不是忽略。

### 3. 能起哪些代理、用什么权限

| 代理 | 允许的权限档（手机可选，且不超过电脑设的上限） | 内核写死追加的参数 | 永不出现的参数 |
|---|---|---|---|
| Claude Code | `default`、`plan`、（上限放开后）`acceptEdits` | `-p --session-id <uuid> --output-format stream-json --verbose --include-partial-messages --permission-mode <档>`，显式传档位，覆盖用户设置里的 `defaultMode` | `--dangerously-skip-permissions`、`--allow-dangerously-skip-permissions`、`bypassPermissions`、`auto`、`dontAsk`、`--add-dir`、`--mcp-config`、`--settings`、`--plugin-dir`、`--plugin-url`、`--permission-prompt-tool`、`--system-prompt*`、`--worktree`、`--tmux`、`--remote-control` |
| Codex（第二步再开，见「八」） | `default` → `-s read-only`；`acceptEdits` → `-s workspace-write`；没有 `plan` | `exec --json -s <沙箱档> -` | `--dangerously-bypass-approvals-and-sandbox`、`-s danger-full-access`、`--trust`、`--dangerously-bypass-hook-trust`、`--remote*`、`-c`、`--add-dir`、`--worktree`、`--approve-for-me`、`-o` |
| agy（以后） | 待核实 | 待核实 | `--dangerously-skip-permissions`、`--mode auto`、`--remote-agent`、`--remote-control`、`--hub`、`--add-dir` |

模型和推理强度：首版不让手机选模型（用电脑上的默认设置）；推理强度只接受各代理固定枚举（复用 `CLAUDE_EFFORTS` 等），不接受任意字符串。

Claude 的 `acceptEdits` 档官方写明还会放行工作目录内的 `rm`、`mv` 等（见 [mobile-agent-protocol.md](plugins/mobile-agent-protocol.md) 里「改文件模式」那段），所以默认上限是 `default`，`acceptEdits` 要用户在电脑上主动调高。

### 4. 命令行怎么拼

- 参数表在内核里写成常量，按 `(代理, 权限档)` 查表得到，不做任何字符串拼接；会话 id 由内核生成（Claude 用 UUID v4）。
- 第一句话：内核先过 `validate_terminal_text` 同款检查（去掉 `\n`、`\t` 以外的控制字符就拒，见 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/mod.rs`），再写进子进程的 stdin 后关掉 stdin。**不进命令行**的理由：命令行在本机能被其他进程看到（`ps`）；Windows 上若找到的是 `claude.cmd` 一类批处理外壳，参数要经过 `cmd.exe` 转义，这一类问题历史上出过命令注入（Rust 标准库对 `.bat` / `.cmd` 参数的转义修补），能不走就不走；正文以 `-` 开头会被当成选项的问题（复审 S-04）也一并没有了。
- 找程序：复用 `find_cli_binary`，但**首版只认真正的可执行文件**（Windows 上 `claude.exe`，不认 `.cmd` / `.bat`）；找不到回 `AGENT_NOT_INSTALLED`。
- 环境变量：继承浮屿自己的环境（代理要靠它找登录信息），另外设 `FUYU_STARTED_BY=mobile`（固定值，供钩子和日志区分来源），不把手机给的任何东西放进环境。

### 5. 频率与并发

- 每台手机：两次新建之间至少 30 秒，10 分钟内最多 3 次，一天最多 20 次。
- 整台电脑：手机起的、还在跑的新会话进程同时最多 2 个（包含手机发起会话的续聊进程；同一会话在跑时续聊照旧回 `SESSION_BUSY`）。
- 续聊约束：手机发起的会话后续每次续聊同样受电脑端最高权限档约束，且要求总开关仍开启、发起它的那台手机仍在允许名单且配对身份（公钥指纹与 `pairedAt`）未变化；同一台手机解除配对后重配、被移出名单或关闭总开关后，它之前发起的会话将不能再从任何手机续聊（分别返回 `DEVICE_NOT_ALLOWED` / `NEW_SESSION_NOT_ALLOWED`）。续聊在放锁启动返回后还会重新持锁补检总开关、名单与配对身份，若启动在途期间已被撤权则中止已登记的 CLI 子进程并返回 `DEVICE_NOT_ALLOWED`（tmux / WezTerm / VS Code 等终端通道已发出的文字无法收回，该启动后补检仅覆盖 CLI 通道）。
- 计数在内核里，按 `deviceId`（不是可改的显示名）记；超了回 `RATE_LIMITED` / `TOO_MANY_RUNNING`，带 `retryAfterMs`，也写进记录。
- 幂等：同一 `(deviceId, clientId)` 的新建请求，内核在记录文件里留 24 小时；再来直接回上次的结果，不再起进程。不靠手机桥内存里的 `sendOnce`（手机桥重启就清空）。

### 6. 留痕

- 内核写 `mobile-new-sessions.json`（数据目录，最多 200 条，滚动）：时间、`deviceId`、配对名、文件夹 id 与当时的真实路径、代理、权限档、生成的会话 id、结果或错误码、第一句话的长度和 SHA-256 前 16 位（**不存正文**，正文本来就在代理的会话记录里）。
- 设置卡片显示最近 20 条；手机「操作记录」页（`src/mobile/app/audit.tsx`）能看到自己这台手机的。
- 每次成功在岛上弹消息（见「二、3」）；被拒的不弹，只记。

### 7. 撤销立即失效

- 解除配对（电脑上移除手机或手机自己 `device.unpair`）后，这台手机的加密通道已经无法建立，请求到不了手机桥。
- 另外内核授权是按 `deviceId` 记的名单：手机桥在 `revoke` 时调内核把这台手机移出名单（尽力而为）；即使这一步没成功，新配对的同一台手机拿到的是新的配对记录，名单里没有它，要在电脑上重新勾。
- 电脑上关总开关，正在跑的进程不杀（那是用户的工作），但不能再新建；关开关的确认框提供「同时停止手机起的、还在跑的会话」选项。

### 8. 授权关着时协议层也拒绝

三层各拒一次，任何一层关着都起不了：

1. 手机桥 `agents.newSession`：内核说关着 → `NEW_SESSION_NOT_ALLOWED`；这台手机不在名单 → `DEVICE_NOT_ALLOWED`。
2. 桌面服务 `agents.control/v1` 的 `startSession`：调用方不是手机桥宿主 → `DESKTOP_CONTROL_NOT_GRANTED`（拿到「能控制电脑」授权的第三方插件也不行，这项能力首版只给手机远控）。
3. Rust `agents.control.startSession`：自己从内核授权文件读开关、名单、文件夹、代理、档位、限额，任何一项不过就拒，不信任上层传来的「已检查过」。

### 9. 威胁清单

| 威胁 | 后果 | 怎么挡 | 挡不住的部分 |
|---|---|---|---|
| 手机被偷（锁着） | — | App 打不开；推送里不含能新建的操作 | — |
| 手机被偷（已解锁）或被人拿去 | 在勾过的文件夹里起代理，并可能用同一台手机批准它的操作，等于在这些文件夹里执行命令 | 每次新建都要手机系统验证；限额；岛上弹消息让用户在电脑前能马上看到；电脑上一键关掉或移除这台手机 | 知道手机锁屏密码的人能过验证；这是这项能力的固有风险，打开时的确认框要写明。可选加固见「八」第 4 点 |
| 已配对但恶意的手机 | 同上，且会尝试越权 | 文件夹只给 id、多余字段整条拒、权限档查表、参数写死、按 `deviceId` 限额和留痕 | 在用户允许的范围内能做的事 |
| 中继被攻破 | 能丢包、能重放密文 | 端到端加密，中继看不到也改不了内容；加密通道按序号拒重放；新建请求不进离线队列，内核按 `clientId` 去重 | 能让新建失败（丢包），不能让它多起一次 |
| 重放 / 重复投递（断线重连） | 同一请求起两个会话 | 内核持久化 `(deviceId, clientId)` 去重 24 小时；手机不自动重试 | — |
| 路径穿越、链接替换 | 在清单外的目录起进程 | 手机传不了路径；只认 id；勾选和启动时都 `canonicalize` 并比对；禁家目录、根、系统和配置目录；拒 UNC | 勾选时选中的目录里本来就有的东西（比如仓库里的恶意 `.claude/settings.json`）由用户勾选时负责，设置页要提示「只勾你信任的项目」 |
| 命令行注入 | 以选项形式改代理行为或执行程序 | 正文只走 stdin；参数表写死；只认真正的可执行文件 | — |
| 提示注入（第一句话本身或仓库内容带偏代理） | 代理做出用户没想要的操作 | 权限档默认「每步都问」，审批照旧走「看全才能批」；手机不能选跳过权限的档；文件夹范围外的路径代理照常要审批 | 用户自己批准了的操作；`acceptEdits` 档下项目内的改、删、移不再问 |
| 被攻破的插件（Q-112） | 直接起进程，绕开一切 | 不在本方案能挡的范围；本方案保证的是「经新建会话这条路」不会超出内核授权 | 插件平台要另修 Q-112 |
| 资源耗尽 | 开很多进程拖垮电脑、烧光额度 | 每台手机与整台电脑的限额；同时最多 2 个 | 额度消耗本身 |

## 四、协议改动

### 1. 手机 ↔ 手机桥

**`agents.newSessionOptions`**（只读）

- 参数：无。
- 返回：`{ allowed: boolean, dirs?: { id, label, path }[], agents?: { provider, permissionModes, effortOptions? }[], limits?: { minIntervalMs, perTenMinutes, perDay, maxRunning } }`。`allowed: false` 时其余字段都不出现（不泄露清单）。`path` 只给显示用，已在电脑端把家目录前缀换成 `~`。
- 按调用的手机算：这台手机不在名单里同样回 `allowed: false`。

**`agents.newSession`**

- 参数：`{ dirId: string(≤64), provider: string(≤32), text: string(≤32 KB, 非空), permissionMode?: "default" | "plan" | "acceptEdits", effort?: string(≤32), clientId: string(≤64，必填) }`。出现任何别的字段回 `BAD_PARAMS`。
- 返回：`{ accepted: true, provider, sessionId, pending?: true }` 或 `{ accepted: false, errorCode, message?, retryAfterMs? }`。`pending: true` 表示进程已起、会话记录还没出现。
- 错误码：

| `errorCode` | 意思 | 手机上怎么说 |
|---|---|---|
| `NEW_SESSION_NOT_ALLOWED` | 电脑上没打开 | 入口应已隐藏；万一走到，提示去电脑设置打开 |
| `DEVICE_NOT_ALLOWED` | 这台手机不在名单里 | 同上，写明「这台手机」 |
| `DIR_NOT_ALLOWED` | 文件夹 id 不在清单里（清单刚改过） | 刷新清单后重选 |
| `DIR_CHANGED` / `DIR_GONE` | 文件夹被换成链接或已不存在 | 去电脑上重新勾选 |
| `AGENT_NOT_ALLOWED` / `AGENT_NOT_INSTALLED` | 代理没允许 / 电脑上找不到命令行 | 对应说明 |
| `PERMISSION_MODE_NOT_ALLOWED` | 档位超过电脑设的上限 | 重选档位 |
| `BAD_TEXT` | 第一句话含控制字符或为空 | 修改后重发 |
| `RATE_LIMITED` / `TOO_MANY_RUNNING` | 超限 | 带 `retryAfterMs` 显示多久后能再试 |
| `SPAWN_FAILED` | 进程起不来或立刻退出 | 提示去电脑上看，附「查看电脑状态」 |
| `DESKTOP_TOO_OLD` | 电脑端没有这项能力 | 提示更新浮屿 |

### 2. 手机桥 ↔ 桌面服务 ↔ Rust

- `agents.control/v1` 新增 `startSession({ deviceId, pairedName, dirId, provider, text, permissionMode?, effort?, clientId })` 和 `newSessionOptions({ deviceId })`。`controlHost.mjs` 只放行手机桥宿主（`MOBILE_GATEWAY_PLUGIN` 且来源在 `GATEWAY_SOURCES`），不放行别的 `computer:control` 插件。服务类型在 `packages/plugin-services/src/services/agentsControl.mjs` 及其 `.d.mts`。
- Rust 新增 `#[host_service("agents.control.startSession")]` 和 `#[host_service("agents.control.newSessionOptions")]`，按「三、8」第 3 条自行把关。
- 设置窗口新增 Tauri 命令 `get_mobile_new_session_grant`、`set_mobile_new_session_grant`、`clear_mobile_new_session_log`，用 `authorize_grant_window` 只放行 `settings` 窗口（读也只放行 `settings` / `main`），同步改前端类型化封装和 `src/desktop/tauri/capabilities/`。
- 手机桥 `revoke` 时调 `agents.control/v1` 的 `forgetDevice({ deviceId })`（同样只放行手机桥），内核把它移出名单。

### 3. 能力协商与兼容

- 新版手机桥在 `desktop.about.features` 里加 `"agents.newSession"`，`methods` 里列出两个新方法。**是否真能用不看这两个**，看 `agents.newSessionOptions` 的 `allowed`。
- 新手机连老电脑：没有 `agents.newSession` 特征 → 入口不出现。新手机桥连老浮屿（桌面服务没有 `startSession`）→ `newSessionOptions` 回 `allowed: false`，`newSession` 回 `DESKTOP_TOO_OLD`。
- 老手机连新电脑：不调新方法，不受影响。
- 类型加进 `packages/mobile-client/src/protocol.d.mts`；协议表加进 [mobile-agent-protocol.md](plugins/mobile-agent-protocol.md)；方法名登记进 [contracts/local-api-mobile.md](contracts/local-api-mobile.md)；新数据文件 `mobile-new-sessions.json` 和授权文件登记进数据目录契约。

## 五、电脑端实现落点

### 1. 进程由内核起

- 新建 Rust 模块（内核 `agent_status/control/` 下的 `new_session.rs`，加同目录测试文件），复用 `find_cli_binary`、`interrupt::track`、`transcript::start_relay`，不复用 `build_*_resume_args`（那是续聊，参数和正文位置都不同）。
- 授权存储放内核 `plugin_kernel/` 下，结构照 `mobile_surface_grants.rs`：版本号、读坏了就当全关、限流窗口、审计滚动。
- **不让插件自己起进程**：手机桥只转发；即使将来手机桥被替换或被注入，它也只能请求内核，内核按自己存的授权决定。这一条和 Q-112 无关地成立，Q-112 修好后再收紧一层。

### 2. 进程归属与清理

- 起法：`Command::new(<可执行文件>)`、`current_dir(<真实路径>)`、`CREATE_NO_WINDOW`、stdin 管道（写完第一句话就关）、stdout 管道（Claude 接 `start_relay`，Codex 读 `thread.started` 拿 id 后继续读完丢掉，免得管道写满卡住）、stderr 丢弃。
- macOS / Linux 上让子进程自成一个进程组（`process_group(0)`），停止时对整个组发信号；现有 `interrupt.rs` 只 `child.kill()` 直接子进程，代理起的命令会留下来（见「九」）。Windows 照旧 `taskkill /T`。
- `track` 记进同一张表，`control.interrupt` 能停；另记一个「手机新建、还在跑」的计数供并发上限用，进程退出时减。
- 浮屿退出时不杀这些进程（让这一轮跑完，和现在的续聊一致）；下次启动不再追踪它们，并发计数从零算。
- 起完等最多 10 秒看会话记录或钩子记录出现（Claude 已知 id，查 `~/.claude/projects/` 下有没有 `<id>.jsonl` 或 `session_records` 里有没有这个 id），出现就回 `accepted`；10 秒没出现但进程还活着，回 `accepted` 加 `pending: true`；进程已退出且非零，回 `SPAWN_FAILED`。

### 3. 进入岛的会话列表

不写新代码：Claude 的会话记录和钩子会让岛照常认出它（「一、4」）。要补的只有两处小事：会话行上标「从手机新建」（用 `FUYU_STARTED_BY=mobile` 在钩子记录里留的标记，或内核记录里的会话 id 匹配），以及岛上那条提示消息。

## 六、测试方案

### 1. 先写、先挂的安全测试

在实现前写好，跑一遍确认全挂（功能没写），实现后全过：

- 内核单测（新模块的测试文件）：
  1. 开关关着、手机不在名单、文件夹 id 不存在、代理不在清单、档位超上限，各回对应错误码且不起进程（用注入的假起进程函数断言没被调用）。
  2. 参数表：每个 `(代理, 档位)` 生成的参数逐项等于预期；任何输入都生成不出 `bypassPermissions`、`auto`、`dontAsk`、`--dangerously-*`、`--add-dir`、`--settings`、`-s danger-full-access`、`--trust`、`--remote`。
  3. 第一句话以 `-`、`--remote=…`、`--help` 开头，含 `\x1b`、`\r`、`\x03`、`\0`：前者照常作为 stdin 正文且参数里不出现，后者回 `BAD_TEXT`。
  4. 文件夹：勾选后换成指向别处的符号链接 → `DIR_CHANGED`；删掉 → `DIR_GONE`；勾家目录、根、`~/.claude`、浮屿数据目录、UNC → 勾选时就拒。
  5. 限额：30 秒内第二次、10 分钟第四次、并发第三个各回对应码并带 `retryAfterMs`；按 `deviceId` 计，换显示名不能绕过。
  6. 幂等：同一 `(deviceId, clientId)` 第二次不起进程、回第一次的结果；模拟重启（重新读记录文件）后仍成立。
  7. 授权文件损坏、版本不对 → 当全关。
  8. 只有 `settings` 窗口能写授权（`authorize_grant_window` 同款测试）。
- 宿主单测（`tests/unit/` 下，覆盖 `controlHost.mjs`）：非手机桥调用方、窗口调用、受限宿主、有 `computer:control` 授权的第三方插件调 `startSession` 全部回 `DESKTOP_CONTROL_NOT_GRANTED`，且不调 Rust。
- 手机桥单测（`tests/unit/mobile/` 下新增一个文件）：`newSession` 带 `path` / `cwd` / 未知字段回 `BAD_PARAMS`；`newSessionOptions` 在 `allowed: false` 时不带清单；`revoke` 后调了 `forgetDevice`；`clientId` 必填。
- 手机单测：新建请求不进待发队列；断线时按钮不可点；不验证就不发。

### 2. 假电脑场景

`scripts/mobile/fake-desktop.mjs` 加一个 `newsession <off|on|deny-device|rate|spawn-fail|pending>` 控制命令，`scripts/mobile/fake-desktop/handlers.mjs` 加两个方法：`on` 时给两个假文件夹、Claude Code 一个代理，`newSession` 成功后在假会话列表里插一条新会话并在 2 秒后追加一条回复。用它在模拟器里走：入口出现 / 不出现、选项、系统验证、跳会话页、`pending` 状态、各错误码文案、深色和最窄机型。

### 3. Mac 真机验证（按任务验收）

1. 建测试目录：`mkdir -p ~/fuyu-newsession-test && cd ~/fuyu-newsession-test && git init`（空仓库，不放任何 `.claude/`）。
2. 用本地代码构建的 `Fuyu.app`（`FUYU_HEAVY_REMOTE=off` 的 `build:exe`）。设置里打开「手机新建会话」，只勾测试手机和这个目录，代理只勾 Claude Code，上限 `default`。
3. 手机（模拟器或真机）新建：选这个目录、Claude Code、「每步都问」，第一句话「在这个目录新建 hello.txt，内容是 hi」。
4. 核对：手机直接进会话页并看到回复流；岛上弹了提示、会话列表里出现这条会话；`ps -o pid,args` 里这个进程的参数中没有第一句话；代理要写文件时岛和手机都出现审批，在手机上批准后文件写出；设置卡片和手机「操作记录」都有这一条。
5. 再在手机上续聊一句，确认走的是已有 `claude-cli` 通道。
6. 关掉总开关后手机入口消失；用假请求（单测或假手机脚本）直接调 `agents.newSession` 回 `NEW_SESSION_NOT_ALLOWED`。
7. 收尾：设置里关开关、清空记录；删掉 `~/fuyu-newsession-test`；删掉 `~/.claude/projects/` 下这个目录对应的会话记录文件夹（先列出来核对只含这次的会话 id 再删）。

### 4. 独立安全审查

实现完成后由没参与写的模型（按任务验收要求）对内核新模块、`controlHost.mjs` 改动、手机桥新方法做一轮对抗式审查，结论记进 `docs/investigations/mobile/phase2-issues.md`，高危清零才打开手机端入口。手机端入口用一个开关常量控制（照「本次编辑」的 `SESSION_EDITS_ENABLED` 做法），审查过了再改成开。

## 七、分步实现计划

每步一个提交、单独可验证。「要总管审」指命中推手要等总管审的路径（`src/desktop/ui/features/agent-status/host/`、`plugins/v3/official/mobile-bridge/src/`、新增或改动 `#[host_service]` 的 `src/desktop/tauri/` 文件、`src/desktop/tauri/capabilities/`、`packages/plugin-base/src/host/`）。

| 步 | 内容 | 怎么验证 | 要总管审 | 含只在 macOS 编的 Rust |
|---|---|---|---|---|
| 0 | 用户拍板「八」里的点；把本方案要点写进任务文件和 `mobile-agent-protocol.md` | 文档检查 | 否 | 否 |
| 1 | 真跑核实三件事并把结论补进本文件：`claude -p --session-id` 用 stdin 给正文能起新会话；`-p` 下浮屿的 `PermissionRequest` 钩子能把审批送进岛；`--permission-mode default` 能盖住用户设置里的 `defaultMode`。只做实验、不改产品代码，用一次性测试目录 | 实测记录 | 否 | 否 |
| 2 | 内核授权存储（开关、手机名单、文件夹、代理、档位上限、限额、记录文件）+ 单测 | `pnpm test:changed`（转远程） | 否（纯内核，无 `host_service`） | 否 |
| 3 | 内核新模块：参数表、文件夹校验、stdin 写入、进程组、`track`、等会话记录；先写「六、1」内核那部分测试并确认先挂 | 同上 | 否 | 进程组那段是 `cfg(unix)`，Mac 上另跑一次 clippy |
| 4 | Rust `host_service` 两个方法 + 设置窗口 Tauri 命令 + 前端封装 + capabilities | 同上 | **是**（`host_service`、capabilities） | 否 |
| 5 | 设置页「手机新建会话」卡片（中英文、窄窗口）+ 岛上提示消息 | 回归页（设置页） | 否 | 否 |
| 6 | 桌面服务 `agents.control/v1` 的 `startSession` / `newSessionOptions` / `forgetDevice` + 只放行手机桥 + 宿主单测 + 服务类型 | 同上 | **是**（`agent-status/host/`） | 否 |
| 7 | 手机桥 `agents.newSessionOptions` / `agents.newSession`、`features`、`revoke` 时 `forgetDevice` + 单测；协议类型 | 同上 | **是**（`mobile-bridge/src/`） | 否 |
| 8 | 假电脑场景 | 假电脑走查 | 否 | 否 |
| 9 | 手机端新建页、入口（开关常量先关）、系统验证、错误文案、不进待发队列 + 单测 | 模拟器走查（`fuyu-mobile-sim`） | 否 | 否 |
| 10 | 独立安全审查，修完后打开手机端开关；Mac 真机按「六、3」走一遍 | 审查结论 + 实测 | 视修改范围 | 视修改范围 |
| 11（以后） | Codex：读 `thread.started` 拿 id、沙箱档映射；真跑核实后再开 | 同 3、7 | 是 | 否 |

步骤 2–4 会让开发版的 Rust 变动较多，按根规则在独立克隆里做、验过再搬回。

## 八、要用户拍板的点

1. **首版做哪些代理**：推荐**只做 Claude Code**。理由：能事先指定会话 id、stdin 入口已确认、审批在 `-p` 下有官方文档依据、手机流式显示已有现成通道；Codex 的 id 要从输出里读、`exec` 下审批怎么走没核实，agy 新会话 id 没核实。
2. **权限档上限默认值**：推荐默认只到「每步都问」（`default`），用户可在电脑上调到 `acceptEdits`，不提供更高。理由：`acceptEdits` 还会放行项目内删除和移动。
3. **电脑端「首次本人确认」怎么做**：推荐「在电脑设置里打开开关并逐台勾选手机」就是本人确认，之后每次新建不再要电脑上点。理由：用户新建时通常不在电脑前，每次都要点就失去意义；靠留痕、岛上提示和限额兜底。备选：多一个「每次都要电脑上点允许」的选项，默认关。
4. **手机起的会话，审批能不能也在手机上批**：推荐**能**（和别的会话一致），但打开开关的确认框写明「新建 + 手机批准 = 在这些文件夹里执行命令」。备选（更严）：手机新建的会话的「允许」只能在电脑上点，手机只能拒绝。
5. **文件夹来源**：推荐「电脑上勾选，候选来自最近会话目录 + 手动添加」，不提供「允许手机选最近会话目录里的任意一个」。理由：任务原文的「来自电脑上的最近会话目录」若直接给手机用，等于把信任边界交给「哪个目录曾经跑过代理」，包括临时克隆的陌生仓库。
6. **是否要求目录先在 Claude Code 里被信任过**：推荐**做**，作为额外一道：只有在终端里用 Claude Code 交互打开过并点过「信任」的目录才能勾。理由：`-p` 会跳过信任对话框，这条把 Claude 自己的信任状态找回来。注意它依赖 Claude 在 `~/.claude.json` 里怎么记信任，**存法没核实**，做不到就退回只靠浮屿的勾选。
7. **起在后台还是起在终端里**：推荐**后台无界面**（`claude -p`，每轮跑完退出，续聊走已有通道）。理由：不拼终端命令、不往终端里打字、和已有续聊通道一致。缺点是电脑前的人看不到一个开着的终端窗口，要从岛上进；「在终端里接着做」以后另做（比如岛上一键在终端里 `claude --resume <id>`）。

## 九、做不到或不建议做的

- **手机输入任意路径、或从手机浏览电脑文件夹**：不做。这是路径穿越和越权的最大来源；清单 + 不透明 id 足够。
- **「跳过全部审批」「自动模式」类权限档**：不做，任何代理都不做。
- **手机选模型、加 MCP、加目录、改系统提示词**：首版不做。每一项都是新的命令行参数入口。
- **新建时「在单独的 git worktree 里做」**（同类产品调研提到）：首版不做。`git worktree add` 会执行仓库里的钩子；「本次编辑」那轮已经因为 git 会按仓库配置执行程序而整体放弃了调 git（[mobile-session-changes-redesign.md](mobile-session-changes-redesign.md)）。代理自带的 `--worktree` 同样会触发仓库钩子，等有更强的隔离再说。
- **首条消息带附件**：首版不做；附件目前按会话归属校验（`control.uploadStart` 要求会话已存在），新会话还没有 id。以后可以先建会话、再在会话里发附件。
- **远程 SSH 主机上新建**：不做。现有续聊通道对远程会话也不给 L1（`resolve_l1_channel_with` 里 `ctx.remote` 直接返回 `None`）。
- **定时新建、批量新建**：不做。
- **把信任完全建立在手机桥插件里**：做不到可靠。Q-112 未修前，任何插件都可能直接起进程；本方案能保证的是「经这条路」的边界，不是整台电脑的边界。

## 附：调研中发现、不在本任务范围的问题

- 已配对手机今天不开任何开关就能经 `control.sendPrompt` 让电脑在已有会话目录里起 `claude -p` / `codex exec resume` 子进程（`handlers.ts` 只对拉前台的 L2 通道看 `allowDesktopControl`）。它是续聊，风险比新建小，但同样是「手机让电脑起进程」，而且 `-p` 跳过目录信任。是否也该放到一个电脑端开关后面，要用户定。
- 续聊通道里 agy 仍把正文放在命令行参数里（Claude、Codex 已改走标准输入，E113.19.58）：本机其他进程能从进程列表看到正文；Windows 上若找到的是 `claude.cmd` / `codex.cmd`，参数会经 `cmd.exe` 转义，含某些字符的正文可能发不出去（Rust 对批处理参数转义不了时直接报错）。没实测。
- `control/interrupt.rs` 在 macOS / Linux 上只结束直接子进程，代理起的命令（比如长时间运行的测试、开发服务器）会留下来。
- 内核层面目前没有「按手机」的授权名单（手机表面授权按插件记，`deviceId` 只用于限流和审计），本方案新增的名单是第一个；以后别的高风险能力（比如上面那条续聊）也可以挂上来。
