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

手机会话页第二档（E113.6.1）用这些字段把每轮的工具调用收成一组，并按 `edit` 和 `added` / `removed` 汇总成改动卡（逐文件 +N −M，点开看每个文件的改动）；失败的改动不算。手机端「看完整输出」按钮（E113.19.4）先查 `desktop.about` 的 `methods`，存在 `transcript.toolOutput` 时在截断的工具卡展开末尾显示按钮，缓存已取内容、按链路提示封顶上限，并用独立分段列表屏展示和复制大段输出。

## 回复边写边显示：各代理增量能力与 `transcript.stream`

### 各代理增量调研结论（2026-12-13）

| 代理 | 会话记录文件是否增量落盘 | 依据（仓内代码 / 本机实测） | 能否给手机端流式增量 |
|---|---|---|---|
| Claude Code（`claudeCode`） | 否，按内容块整块落盘 | `locate.rs` `locate_claude` 读 `~/.claude/projects/<project>/<id>.jsonl`、`parsers.rs` `parse_claude_jsonl`。本机 Claude Code `2.1.341` 实测同一 `message.id` 会拆成多行（`thinking` / `tool_use` / `text` 各占一行，间隔约 0.3–1 s），但每块均生成完整后才追加，不含 `content_block_delta` 行 | **经 `claude-cli` 通道时可以**：本机 `claude --help` 确认支持 `--print --output-format stream-json --verbose --include-partial-messages`（`Include partial message chunks as they arrive`），改 `stdout` 为管道即可逐 token 读取增量；终端直连（tmux / WezTerm / VS Code）拿不到 stdout，退回「正在做什么」 |
| Codex（`codex`） | 否，按整块事件落盘 | `locate.rs` `locate_codex` 读 `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`、`parsers.rs` `parse_codex_jsonl`。扫描本机 `codex-cli 0.173.0` 全部 rollout JSONL，仅出现 `response_item/(message\|reasoning\|custom_tool_call\|custom_tool_call_output)` 与 `event_msg/(task_started\|item_completed\|task_complete\|token_count)` 等整块记录，无 delta 行 | **文本逐字增量没查到**：本机 `codex exec resume --help` 仅提供 `--json`（无 `--include-partial-messages`）；二进制内 JSONL 外部事件为 `thread/turn/item.(started\|updated\|completed\|failed)`，`item.updated` 是否逐字吐 `agent_message` 文本未做远端请求实测（记为「没查到」）。若后续实测有文本更新可复用 `transcript.stream`，否则退回「正在做什么」 |
| Antigravity（`antigravity`） | 否，整步完成后一次落盘 | `locate.rs` `locate_antigravity` 读 `brain/<id>/.system_generated/logs/transcript[_full].jsonl`、`parsers.rs` `parse_antigravity_jsonl`。本机抽样 `PLANNER_RESPONSE` 行均同时带完整 `content` / `thinking` / `tool_calls` 与最终 `input_tokens` / `output_tokens` 统计；属 GUI 会话（`control/l1.rs` `is_gui_session`） | **不能**，退回「正在做什么」 |
| DeepSeek（`dsh`） | checkpoint 否；原始压缩流没查到 | `locate.rs` `locate_dsh` 与 `parsers.rs` `parse_dsh_checkpoint` 读 `~/.dsh/storages/session_projcache/sessions/<id>.json`（快照文件，`turnOutline.val.turns` 只存整轮 `{ prompt, response }`，`turnBoundary` 与 `contextTimeline.val.callNames` 记运行态和当前工具）。同目录 `sessions/<shard>/<id>/session.v[34].jsonl.zstd`（`dsh.rs` `LOGS`）为 zstd 压缩流且未接入转录，是否实时写 token 增量没查到 | **不能**（当前通道无增量），退回「正在做什么」 |
| WorkBuddy（`workbuddy`） | 否，整条完成后落盘 | `locate.rs` `locate_workbuddy`、`parsers.rs` `parse_workbuddy_jsonl`、`workbuddy.rs` `parse_tail`。扫描本机 `~/.workbuddy/projects/` 全部 JSONL，仅见 `message/assistant/completed`（或中断时 `incomplete`）、`reasoning`、`function_call`、`function_call_result/completed`，无 delta 行；属 GUI 会话 | **不能**，退回「正在做什么」 |
| Cursor（`cursor`） | 否，整条完成后落盘 | `locate.rs` `locate_cursor`、`parsers.rs` `parse_cursor_jsonl`、`cursor.rs` `parse_transcript`。扫描本机 `~/.cursor/projects/.../agent-transcripts/` 全部 JSONL，仅见完整 `user`、`assistant`（`text` / `tool_use`）与 `turn_ended` 行，无 delta 行；属 GUI 会话 | **不能**，退回「正在做什么」 |

### 增量事件协议：`transcript.stream`（可选）

在现有 `transcript.appended` 之外新增可选事件 `transcript.stream`（桌面服务层为 `agents.transcript/v1` 的 `stream` 事件、宿主事件 `agents.transcript.stream`），只转发给当前订阅了该 `(provider, sessionId)` 的手机。

- **兼容性**：老手机未监听 `transcript.stream` 时直接忽略，只消费 `transcript.appended`；老电脑不发 `transcript.stream` 时，新手机不显示临时气泡，正常显示「正在做什么」和最终回复。
- **载荷**：

```ts
interface TranscriptStreamEvent {
  provider: string;
  sessionId: string;
  streamId: string;
  phase: "delta" | "done" | "abort";
  seq: number;
  baseSeq?: number;
  messageId?: string;
  role?: "assistant";
  text?: string;
  thinking?: string;
  mode?: "append" | "replace";
  updatedAt?: number;
}
```

- **顺序与模式**：`seq` 在同一 `streamId` 内严格递增（从 `1` 起），手机丢弃 `seq <= current.seq` 的乱序或重复事件。`phase: "delta"` 时，`mode` 默认 `"append"`（追加到当前缓冲），`"replace"` 表示整段替换当前缓冲；`phase: "done"` 表示生成结束、等待正式落盘消息接管；`phase: "abort"` 表示进程中止或被 `control.interrupt` 停掉，手机立刻收起临时气泡。
- **节流**：电脑端按 `(provider, sessionId, streamId)` 合并缓冲，**每 100 ms 最多推送 1 次（每秒最多 10 次）**，单包正文上限 4 KB；`done` / `abort` 立即 flush 不等节流窗口。
- **脱敏**：脱敏规则与 `agents.transcript/v1` 保持一致（`redact_secrets`）。电脑端须对内存里的**累计原文**脱敏后再发，避免密钥跨 token 边界被切开漏脱敏：若脱敏后前缀与上次已发一致，发 `mode: "append"` 增量；若新到的字符触发了前文打码，改发 `mode: "replace"` 覆盖整段已脱敏内容。
- **去重与替换**：
  - 同一会话同一时刻只保留一条最新 `streamId` 的临时气泡，创建时记录 `anchorSeq = max(当前已知最大正式 seq, baseSeq ?? 0)`。
  - 收到 `transcript.appended`（或重连 `transcript.tail`）后，若存在 `messageId` 相同的正式消息，或存在 `seq > anchorSeq` 的助手正式消息且 `phase === "done"`（或正式正文与临时缓冲前缀一致），立即移除临时气泡并用正式消息接管；被接管的正式消息跳过手机端本地打字机补帧动画，避免重复播放。
  - 会话 `light` 离开 `working` 后，若临时气泡处于 `done` 或超过 3 秒无新增量，自动清理不残留。
- **断线重连**：手机断线立即丢弃内存中的临时气泡（电脑端不持久化流缓冲）；重连后照常先 `transcript.tail` 追齐正式消息再 `transcript.subscribe`，若电脑端仍在流式生成，下一次推送用 `mode: "replace"` 带上当前累计脱敏文本即可恢复显示。
- **无增量代理兜底**：未收到 `transcript.stream` 且会话 `light === "working"` 时，手机端用已有 `working` 状态、`turnStartedAt`（回退到本轮首条消息时间戳）和本轮最近一个工具调用计算并显示「正在做什么」（当前工具名与已用时间），不编造正文或耗时。

### 电脑端待补改动清单（待 `agent_status` 迁入 `fuyu-kernel` 后实施）

1. `agent_status/transcript/mod.rs`（迁入 `fuyu-kernel` 后对应路径）：新增 `TranscriptStream` 结构、`HOST_STREAM_EVENT = "agents.transcript.stream"`，以及带累计原文 `redact_secrets`、100 ms 节流和订阅过滤的推送入口。
2. `agent_status/control/l1.rs`：`build_claude_resume_args` 增加 `--output-format stream-json --verbose --include-partial-messages`；`spawn_cli_command` 对 `ClaudeCli`（及后续确认可用的 `CodexCli --json`）改为 `Stdio::piped()`，起读取线程解析 `content_block_delta`（`text_delta` / `thinking_delta`）与结束事件，并在 `control/interrupt.rs` 中止子进程时发 `phase: "abort"`。
3. `packages/plugin-services/src/services/agentsTranscript.d.mts` 与桌面 `agents` 宿主转发：在 `AgentsTranscriptEvents` 补 `stream` 事件并透传 `agents.transcript.stream`。
4. `plugins/v3/official/mobile-bridge/src/handlers.ts`（`forwardEvents`）：监听 `services.transcript.on("stream", ...)`，按 `fanout.devicesFor` 过滤后发出 `transcript.stream`。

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
