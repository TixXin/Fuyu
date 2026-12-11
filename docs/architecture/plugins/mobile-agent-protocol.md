# 手机远控：AI 代理会话的协议（E113.17）

手机经手机桥（`@fuyu/mobile-bridge`）看电脑上的 AI 代理会话。这里记手机能调的方法和每个字段的意思；网关、配对、加密见 [mobile-surface.md](mobile-surface.md) 和 [E113 方案](../../research/agent/orca-mobile-connection.md)，界面调研见 [mobile-agent-session-ui.md](../../research/product/mobile-agent-session-ui.md)。

**兼容规则**：新字段一律可选，拿不到就不出现（不写 `null`）。老手机不认识的字段直接忽略；新手机遇到老电脑时，字段都不在，界面照旧显示。

## 会话列表：`agents.sessions`

返回 `{ sessions, others }`，和桌面的 `agents/v1` `sessions()` 一样（见 [v3-services.md](v3-services.md)「agents/v1」），手机桥另外按会话数了待审批。每项：

| 字段 | 类型 | 说明 | 从哪来 |
|---|---|---|---|
| `key`、`provider`、`sessionId`、`title`、`cwd`、`phase`、`light`、`updatedAt`、`remoteHost`、`listed`、`unseen`、`compacting?` | | 原有字段，含义不变 | 桌面 `agents/v1` |
| `lastReply?` | string | 最后一条助手回复，压成一行，最多 120 个字符（超出时第 120 个字是 `…`） | 桌面扫描会话时算的最后一条回复（Rust `last_message`，原本截到 200 字） |
| `turnStartedAt?` | number（毫秒） | 当前这一轮（没在跑时是上一轮）开始的时间，即最后一条用户消息的时间 | Rust `turn_started_at`；大多数代理都有，第三方来源可以自己给 |
| `pendingApprovals?` | number | 这个会话等你处理的审批数，没有时不出现 | 手机桥把 `approvals/v1` 的 `list()` 按 `(agent, sessionId)` 分组数出来；读不到审批时不给 |

手机上「运行 N 分钟」只在 `light` 是 `working` 且有 `turnStartedAt` 时显示，不足一分钟算 1 分钟。

**变化通知**：`lastReply`、`turnStartedAt` 变了算会话变化，照常推 `agents.changed`（Rust 的 `SessionDigest` 和宿主 `changeKey` 都带上了这两个字段）。审批到达或结束时，手机桥除了 `approvals.arrived` / `approvals.closed`，再推一条 `agents.changed`（`{ approvals: true }`），手机据此重读列表、刷新待审批数。

**没给的：改动行数。** 桌面端只读分支和未推送数（`git_state.rs`），没有 diff 统计；按会话目录跑 `git diff` 会把同一仓库里别的会话、手工改动都算进来，数字不对应这个会话，所以不给。以后能从会话记录按轮累计（例如 Claude Code 每次改文件的行级补丁）时再加 `changedLines?`。

## 会话记录里的工具调用：`transcript.tail` / `transcript.appended`

消息格式和桌面 `agents.transcript/v1` 一样，块的新字段都是可选的（字段来源见 [services-and-slots.md](../../plugins/services-and-slots.md)「agents.transcript/v1」）：

| 块 | 字段 | 说明 |
|---|---|---|
| `toolUse` | `edit?: { path, oldText?, newText?, patch? }` | 改文件的调用：Claude 的 Edit / MultiEdit（多处改动用 `\n…\n` 连起来）/ Write（只有 `newText`），Codex 的 apply_patch（只有 `patch`）。每段最多 2 KB |
| `toolResult` | `exitCode?`、`durationMs?` | 命令的退出码和耗时 |
| `toolResult` | `added?`、`removed?` | 这次改动加减的行数；手机工具卡上的 +N −M 优先用它，没有时才从输入里猜 |

Codex 的命令、改文件事件和调用之间没有共用的编号，只在同一时间只有一个调用在跑时才配上；几个调用并行时宁可不给。其他代理（Antigravity、DeepSeek、WorkBuddy、Cursor）的记录里没有这些信息，不给。

## 取完整输出：`transcript.toolOutput`

参数 `{ provider, sessionId, callId, maxBytes? }`，只读。返回 `{ provider, sessionId, callId, found, output, totalBytes, truncated }`。`toolResult.truncated` 为真时手机可以调它把整段取回来。手机桥按链路封顶：局域网 / Tailscale 最多 256 KB，中继最多 32 KB，手机要得再多也按这个给。电脑端从会话文件里按 `callId` 找最后一条结果，目前支持 Claude 和 Codex，找不到时 `found: false`。老版浮屿没有这个方法，调了会报错。

手机会话页第二档（E113.6.1）用这些字段把每轮的工具调用收成一组，并按 `edit` 和 `added` / `removed` 汇总成改动卡（逐文件 +N −M，点开看每个文件的改动）；失败的改动不算。「取完整输出」按钮还没做。

## 发消息：`control.sendPrompt` 和离线排队

参数 `{ provider, sessionId, text, effort?, model?, permissionMode?, allowForegroundFallback?, clientId? }`，返回 `{ accepted, errorCode?, message? }`。

**权限模式**：`permissionMode` 只能是 `default`、`acceptEdits`、`plan`，没有「跳过权限」（`bypassPermissions`），手机桥和电脑都会拒绝别的值。目前只有 `claude-cli` 通道用它（作为 `claude --resume … --permission-mode <模式>`），所以 `control.capabilities` 只在这个通道返回 `permissionModes`；别的通道收到了也不用。手机只在拿到 `permissionModes` 时显示权限模式，换模式要再确认一次，从下一条消息起生效。

**Agent 在跑时发的消息**：手机把 `agents.sessions` 里 `light` 是 `working` 的会话记下来，这时发的消息留在队列里（界面写「等这一轮结束再发」），等这个会话不再是 `working` 再发；别的会话不受影响。

**幂等 id**：`clientId` 可选，最长 64 个字符，由手机给每条消息生成一次，重发时不变。手机桥按「哪台手机 + `clientId`」记住最近处理过的消息（最多 500 条、24 小时）：同一个 id 再来，不再执行，直接回上次的结果；还在执行时再来，等同一个结果。只有 `accepted: true` 的才记住，没被接受或出错的允许原 id 重试（那次并没有执行）。不带 `clientId` 的老手机照旧每次都执行。手机桥重启后记录清空。

**手机端排队**（`src/mobile/src/core/outbox.ts`）：

- 每条消息先进队列，再按顺序发出；断线时停在队列里，界面上写「等连上再发」，可以取消。
- 重连后自动按进队顺序一条一条发。同一个会话里，前面一条卡住（没发出去、等确认）时，后面的跟着等，不插队；别的会话不受影响。
- 发出去后链路断了、没收到回复（`DISCONNECTED`、`TIMEOUT`）的，退回队列，重连后用同一个 `clientId` 重发，电脑上只执行一次。电脑回「没接受」或别的错，标成「没发出去」，用户点重试或取消。
- 队列写在 App 的文档目录里（`fuyu-outbox.json`）。App 被杀掉重启后，没发出去的消息一律变成「上次没发出去」，要用户点「发送」才发，免得隔了很久突然发出一条过期的指令。
- 每条消息记着当时配对的电脑，换了电脑不会发到另一台上。

## 停下这一轮：`control.interrupt`

参数 `{ provider, sessionId }`，返回 `{ stopped, mode?, errorCode?, message? }`。只停当前这一轮，不关会话：

- 手机经 `claude-cli` / `codex-cli` 通道起的那次运行（电脑记着它起的子进程）：结束这个进程（Windows 上连子进程一起），`mode` 是 `cli`。
- 在 tmux / WezTerm 里正在跑的会话：往那个窗格发一个 Esc，`mode` 是 `tmux` / `wezterm`。
- 会话没在跑回 `NOT_RUNNING`，没有能停的通道回 `NO_INTERRUPT_CHANNEL`，发不出去回 `DELIVERY_FAILED`。

`control.capabilities` 在能停时多给 `canInterrupt: true`；手机只在这时把发送键换成停止键。老版浮屿没有这个方法，也不给 `canInterrupt`，手机就不显示停止键。

## 类型

手机和手机桥共用的类型在 `packages/mobile-client/src/protocol.d.mts`（从 `mobile-client` 的入口导出），桌面那份由 Rust 生成（`packages/plugin-services/src/generated/rust.d.mts`）。
