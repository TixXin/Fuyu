# 手机远控：AI 代理会话的协议（E113.17）

手机经手机桥（`@fuyu/mobile-bridge`）看电脑上的 AI 代理会话。这里记手机能调的方法和每个字段的意思；网关、配对、加密见 [mobile-surface.md](mobile-surface.md) 和 [E113 方案](../../research/agent/orca-mobile-connection.md)，界面调研见 [mobile-agent-session-ui.md](../../research/product/mobile-agent-session-ui.md)。

**兼容规则**：新字段一律可选，拿不到就不出现（不写 `null`）。老手机不认识的字段直接忽略；新手机遇到老电脑时，字段都不在，界面照旧显示。

## 电脑信息：`desktop.about`

返回 `{ name, protocol, desktopVersion?, bridgeVersion?, controlAllowed, keepAwake, methods, features? }`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `name` | string | 电脑显示名 |
| `protocol` | number | 协议版本号（目前为 `1`） |
| `desktopVersion?` | string | 可选，浮屿电脑端版本号（从插件宿主启动参数 `--app-version` 读取，读不到时省略） |
| `bridgeVersion?` | string | 可选，手机远控插件（`@fuyu/mobile-bridge`）版本号（来自 `package.json`，读不到时省略） |
| `controlAllowed` | boolean | 是否开启「允许远程控制桌面」 |
| `keepAwake` | boolean | 是否开启「手机连着时不让电脑休眠」 |
| `methods` | string[] | 当前手机桥支持的方法名列表（排序） |
| `features?` | string[] | 可选能力标记（如 `transcript.before`、`transcript.stream`） |

老版手机 App 忽略 `desktopVersion` 与 `bridgeVersion`；新版手机诊断页遇到老版电脑（缺少这两个字段）时退回 `unknown`。

## 会话列表：`agents.sessions`

返回 `{ sessions, others }`，和桌面的 `agents/v1` `sessions()` 一样（见 [v3-services.md](v3-services.md)「agents/v1」），手机桥另外按会话数了待审批。每项：

| 字段 | 类型 | 说明 | 从哪来 |
|---|---|---|---|
| `key`、`provider`、`sessionId`、`title`、`cwd`、`phase`、`light`、`updatedAt`、`remoteHost`、`listed`、`unseen`、`compacting?` | | 原有字段，含义不变 | 桌面 `agents/v1` |
| `lastReply?` | string | 最后一条助手回复，压成一行，最多 120 个字符（超出时第 120 个字是 `…`） | 桌面扫描会话时算的最后一条回复（Rust `last_message`，原本截到 200 字） |
| `turnStartedAt?` | number（毫秒） | 当前这一轮（没在跑时是上一轮）开始的时间，即最后一条用户消息的时间 | Rust `turn_started_at`；大多数代理都有，第三方来源可以自己给 |
| `pendingApprovals?` | number | 这个会话等你处理的审批数，没有时不出现 | 手机桥把 `approvals/v1` 的 `list()` 按 `(agent, sessionId)` 分组数出来；读不到审批时不给 |
| `failureReason?` | `"quota" \| "rateLimit" \| "network" \| "stopped" \| "other"` | 可选，会话失败时的原因码（E113.19.39）；只在 `phase` 为 `failed` 且能从各家会话记录判断出来时出现，无法判断或老版电脑不出现 | 桌面 `agents/v1`（`failure_reason.rs`），手机桥原样透传 |

手机上「运行 N 分钟」只在 `light` 是 `working` 且有 `turnStartedAt` 时显示，不足一分钟算 1 分钟。

**变化通知**：`lastReply`、`turnStartedAt`、`failureReason` 变了算会话变化，照常推 `agents.changed`（Rust 的 `SessionDigest` 和宿主 `changeKey` 都带上了这些字段）。审批到达或结束时，手机桥除了 `approvals.arrived` / `approvals.closed`，再推一条 `agents.changed`（`{ approvals: true }`），手机据此重读列表、刷新待审批数。

**没给的：改动行数。** 桌面端只读分支和未推送数（`git_state.rs`），没有 diff 统计；按会话目录跑 `git diff` 会把同一仓库里别的会话、手工改动都算进来，数字不对应这个会话，所以不给。以后能从会话记录按轮累计（例如 Claude Code 每次改文件的行级补丁）时再加 `changedLines?`。

## 会话记录里的工具调用：`transcript.tail` / `transcript.appended`

消息格式和桌面 `agents.transcript/v1` 一样，块的新字段都是可选的（字段来源见 [services-and-slots.md](../../plugins/services-and-slots.md)「agents.transcript/v1」）：

| 块 | 字段 | 说明 |
|---|---|---|
| `toolUse` | `edit?: { path, oldText?, newText?, patch? }` | 改文件的调用：Claude 的 Edit / MultiEdit（多处改动用 `\n…\n` 连起来）/ Write（只有 `newText`），Codex 的 apply_patch（只有 `patch`）。每段最多 2 KB |
| `toolResult` | `exitCode?`、`durationMs?` | 命令的退出码和耗时 |
| `toolResult` | `added?`、`removed?` | 这次改动加减的行数；手机工具卡上的 +N −M 优先用它，没有时才从输入里猜 |

Codex 的命令、改文件事件和调用之间没有共用的编号，只在同一时间只有一个调用在跑时才配上；几个调用并行时宁可不给。其他代理（Antigravity、DeepSeek、WorkBuddy、Cursor）的记录里没有这些信息，不给。

## 往前翻历史：`transcript.tail` 的 `before`（E113.19.4）

`transcript.tail` 多一个可选参数 `before`（只含数字的字符串，和 `cursor` 二选一，同时给报 `BAD_PARAMS`）：取 `seq` 比它小的最后 `limit` 条（升序），`hasMore` 表示再往前还有。`before: "1"` 或没有更早的就返回空页、`hasMore: false`。每条消息的 `seq` 是它在整份记录里的序号（从 1 起），翻页、新消息到来、文件变长都不会变，手机按 `id` 去重、按 `seq` 排序即可合并。

- **能力判断**：`desktop.about` 多了 `features`（字符串数组）：有 `transcript.before` 才用 `before`，有 `transcript.stream` 才会收到 `transcript.stream`。老电脑没有 `features`，手机保持原来「加载更早」只能点一次的行为。手机桥连着老版浮屿时，`before` 被拒（`bad-params`）会退回不带 `before` 的最后一页，手机发现这一页里没有更早的消息就停下，不会循环。
- **大文件**：超过 1 MB 的会话文件不再整份读进内存。电脑端把文件按约 256 KB 一块（以整行为界）建一份行数索引（每块有多少条消息，缓存在内存里，最多 6 个文件，文件变长只补新增部分），翻一页只读和解析要的那一两块。首次对一个大文件取记录要扫一遍建索引（最多 4 个短命线程并行数每块的条数，不留线程），之后每页只读几块。分块解析时，跨块的 Claude 工具耗时和 Codex 的模型、推理档标记可能缺（只影响显示的小标签）。
- **回退**：没有 `uuid` 的消息 `id` 是 `claude-<seq>` 这种按整份记录序号编的，跨块也不重复。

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

### 电脑端实现（E113.19.4）

- **哪条通道有增量**：只有手机经 `claude-cli` 通道发消息（`claude --resume <id> -p --output-format stream-json --verbose --include-partial-messages …`）才有；`codex-cli` 本机没查到逐字增量，这次不做，终端直连、GUI 会话同样退回「正在做什么」。命令行参数在本机 `claude 2.1.341` 的 `--help` 里核对过，和原来的 `--resume`、`-p`、`--permission-mode`、`--model`、`--effort` 同时使用没有冲突。
- **读流**：子进程的 stdout 改成管道，由一条读线程（`fuyu-claude-stream`）按行读到进程结束，不留线程和句柄；没人订阅也照样读完丢掉，免得管道写满卡住子进程；单行超过 4 MB 的丢弃。stderr 仍然丢弃，成败仍按 120 ms 内的退出码判断，和以前一样。
- **解析**：只认顶层（`parent_tool_use_id` 为空）的 `stream_event`：`message_start` 记 `messageId` 并清空缓冲，`content_block_delta` 的 `text_delta` / `thinking_delta` 追加，其余增量类型（`input_json_delta`、`signature_delta`）忽略；`result`（`is_error: false`）发 `done`，出错的 `result`、进程被杀（`control.interrupt`）或异常退出（流没有 `result` 就断了）发 `abort`。样本格式取自 Anthropic 流式响应事件（`message_start`、`content_block_delta`、`message_stop`）加上 Claude Agent SDK 文档里 `--include-partial-messages` 的 `stream_event` 外壳；没有为验证去真的调用模型，单测用手写的同形样本。
- **推送**：只给订阅了这个 `(provider, sessionId)` 的手机推（订阅表在 `transcript/watch.rs`，订阅集合一变就换一个版本号，流发现版本变了就用 `mode: "replace"` 重发整段，晚订阅或重连的手机能追上）；每 100 ms 最多一次，遇到块结束、消息结束、`result` 立刻补发；累计原文脱敏后再发（完整的行脱敏一次后不再重算，只重算最后一行），前文被打码时发 `replace`；每包正文不超过 4 KB，按字符边界切；流缓冲每个字段最多 512 KB。
- **接线**：Rust 事件 `agents.transcript.stream` → 桌面宿主 `agents.transcript/v1` 的 `stream` 事件 → 手机桥按 `fanout.devicesFor` 过滤后发 `transcript.stream`。类型见 `packages/plugin-services/src/services/agentsTranscript.d.mts`。

### 电脑端活跃订阅尾部增量推送（E113.19.21）

- **覆盖范围**：除 `claude-cli` 管道逐 token 增量外，对有订阅的活跃 JSONL 会话（Codex、Antigravity、Cursor、Claude 桌面版 / 终端 Claude Code、WorkBuddy）启用基于字节偏移的尾部增量读取（`transcript/watch.rs`），不新增对外事件名，继续沿用 `agents.transcript.stream` 与 `agents.transcript.appended`。
- **共用解析与流式封装**：全量分页解析与增量逐行解析共用 `line_parser::LineParser` 与 `parsers.rs` 的单条记录解析（延续 `seq`、工具耗时与 Codex `ResultDetail` 配对，并识别轮次结束）；助手思考与回复正文经 `stream::StreamRelay` 复用同一套脱敏、4 KB UTF-8 切片与订阅同步逻辑推送 `agents.transcript.stream`，工具开始（`ToolUse`）与工具结束（`ToolResult`）及正式消息经 `agents.transcript.appended` 实时推送。当 `claude-cli` 管道正在对该会话推流时，文件尾读自动避让 `stream`，仅保留快速 `appended`。
- **大文件与空闲资源控制**：已定位路径按会话缓存，大文件（> 1 MB）只 `seek` 到上次完整行偏移读取新增字节，半截未写完的 JSON 行不推进偏移、等下一轮落盘补齐；活跃写入期以 50 ms 检查元数据与新增字节，连续 5 秒无写入自动回落到 500 ms 慢轮询；所有订阅取消或连接断开后立即退出监控线程并清空尾读状态，零常驻线程与定时器。
- **不适用代理**：DeepSeek Harness（`dsh`）读取的是整份覆写的 JSON 检查点文件，非行追加格式，继续沿用原有 `paging::read_page` 轮询回退。
- **兼容性**：老版手机忽略 `transcript.stream`，直接受益于低延迟 `transcript.appended`；老版电脑继续按原 500 ms 轮询工作，新手机无需变更即可兼容。

## 发消息：`control.sendPrompt` 和离线排队

参数 `{ provider, sessionId, text, effort?, model?, permissionMode?, allowForegroundFallback?, clientId? }`，返回 `{ accepted, errorCode?, message? }`。

**权限模式**：`permissionMode` 只能是 `default`、`acceptEdits`、`plan`，没有「跳过权限」（`bypassPermissions`），手机桥和电脑都会拒绝别的值。目前 `claude-cli`（`--permission-mode <模式>`）和 `agy-cli`（`acceptEdits` → `--mode accept-edits`、`plan` → `--mode plan`、`default` 不传）通道支持它，所以 `control.capabilities` 只在这两条通道返回 `permissionModes`；别的通道收到了也不用。手机只在拿到 `permissionModes` 时显示权限模式，换模式要再确认一次，从下一条消息起生效。

**Agent 在跑时发的消息**：手机把 `agents.sessions` 里 `light` 是 `working` 的会话记下来，这时发的消息留在队列里（界面写「等这一轮结束再发」），等这个会话不再是 `working` 再发；别的会话不受影响。

**马上发出（E113.19.45）**：代理在跑时排着的消息上有两个按钮。
- 「现在插话」：只在 `control.capabilities` 给 `canSteer: true` 时出现（老版电脑不给，就不出现）。点了以后这一条和同一会话里排在它前面的消息带上 `steer: true`，不等这一轮结束就发出，顺序不变。电脑收到后把消息送进代理自己的输入队列，这一轮不停：Claude 桌面版按 ⌘⏎，跑在终端里的 Claude Code、Codex 照常回车（它们自己会排队），成功的 `mode` 带 `-queued`。代理在等你批准或回答问题时仍回 `SESSION_BUSY`，免得这条消息被当成对授权框的回答。目前给 `canSteer` 的：Claude 桌面版；tmux、WezTerm、VS Code 终端，以及系统终端、iTerm2、Ghostty 里的 Claude Code、Codex。Antigravity 和别家没核实，不给。
- 「停下并发送」：只在 `canInterrupt` 时出现。先发 `control.interrupt` 停下这一轮，消息留在队列里，标「正在停下这一轮，停下就发」；会话不再是 `working` 时照常自动发出。停不下（`stopped` 不是 `true` 或出错）或 20 秒内还在跑，改标「没能停下这一轮」，消息不丢，仍等这一轮结束。

**幂等 id**：`clientId` 可选，最长 64 个字符，由手机给每条消息生成一次，重发时不变。手机桥按「哪台手机 + `clientId`」记住最近处理过的消息（最多 500 条、24 小时）：同一个 id 再来，不再执行，直接回上次的结果；还在执行时再来，等同一个结果。只有 `accepted: true` 的才记住，没被接受或出错的允许原 id 重试（那次并没有执行）。不带 `clientId` 的老手机照旧每次都执行。手机桥重启后记录清空。

**手机端排队**（`src/mobile/src/core/outbox.ts`）：

- 每条消息先进队列，再按顺序发出；断线时停在队列里，界面上写「等连上再发」，可以取消。
- 重连后自动按进队顺序一条一条发。同一个会话里，前面一条卡住（没发出去、等确认）时，后面的跟着等，不插队；别的会话不受影响。
- 发出去后链路断了、没收到回复（`DISCONNECTED`、`TIMEOUT`）的，退回队列，重连后用同一个 `clientId` 重发，电脑上只执行一次。电脑回「没接受」或别的错，标成「没发出去」，用户点重试或取消。
- 队列加密写在 App 不进系统备份的缓存目录里（`Paths.cache/fuyu-outbox-v1/fuyu-outbox.enc`，AES-256-GCM 密文信封，独立密钥存在钥匙串 `fuyu.outbox.key.v1`，串行等待落盘；首次读取旧明文 `Documents/fuyu-outbox.json` 后自动迁移并删除）。App 被杀掉重启后，没发出去的消息一律变成「上次没发出去」，要用户点「发送」才发，免得隔了很久突然发出一条过期的指令。
- 每条消息记着当时配对的电脑，换了电脑不会发到另一台上。

## 不能回复的原因码与锁屏排队补发（E113.19.27）

`control.capabilities` 新增可选字段 `reasonCode`（不出现时不写 `null`），与已有错误码对齐，便于手机向用户说明具体原因和下一步操作；老版电脑没有该字段且没有 `needsDesktopControl` / `needsUnlock` 时，手机退回原有提示「这个会话不支持从手机回复」。

| `reasonCode` | 含义 | 来源 | 手机端表现 |
|---|---|---|---|
| `DESKTOP_CONTROL_NOT_GRANTED` | 未开「允许远程控制桌面」或调用方未获控制授权 | 手机桥 `capabilitiesForPhone`（`allowDesktopControl` 关闭，保留 `needsDesktopControl: true` 兼容老 App）或 `controlHost` `lockedCapabilities` | 禁输，提示去电脑「设置 → 插件 → 手机远控」打开，附「重新检查」按钮 |
| `UNSUPPORTED` | 该代理、远程会话或当前平台暂不支持手机直接回复 | Rust `probe_in`（GUI 代理无适配器、Codex 桌面 App 与 Codex IDE 扩展 `codex_vscode`、Antigravity IDE、远程 SSH、非 CLI 续接代理等） | 禁输，提示在电脑上直接回复，并可跳「查看电脑桌面」 |
| `NO_ACCESSIBILITY` | macOS 上缺少辅助功能或发送按键权限 | Rust `probe_in`（命中 macOS 桌面/终端 L2 目标：Claude 桌面版、Antigravity 桌面版或系统终端/iTerm2/Ghostty，但 `AXIsProcessTrusted` 或 `CGPreflightPostEventAccess` 未通过） | 禁输，提示去电脑「系统设置 → 隐私与安全性 → 辅助功能」勾选浮屿，附「重新检查」按钮 |
| `NO_AUTOMATION` | macOS 上缺少控制目标终端（Terminal / iTerm2 / Ghostty）的自动化权限 | Rust `probe_in` 与 `sendTerminal`（调用 `AEDeterminePermissionToAutomateTarget(..., askUserIfNeeded=false)` 只读预检，不弹系统授权框；未授权或 `osascript` 返回 `-1743`/`-1744` 时失败关闭） | 禁输，提示去电脑「系统设置 → 隐私与安全性 → 自动化」在浮屿下允许控制该终端，附「重新检查」按钮；老版手机 App 不认识该原因码时自动降级为「这个会话不支持从手机回复」且不放行输入 |
| `NEEDS_IDE_EXTENSION` | 会话运行在 VS Code / Cursor / Windsurf 等编辑器终端里，但未安装或未连上浮屿扩展 | Rust `probe_in`（编辑器终端进程且 `vscode_bridge::probe` 未命中） | 禁输，提示去电脑浮屿「设置 → 编辑器与标记 → 编辑器扩展」安装，附「重新检查」按钮 |
| `NO_CONTROL_CHANNEL` | 支持的 CLI 代理（Claude Code / Codex / Antigravity CLI）运行在无静默/桌面通道的终端或缺少续接条件 | Rust `probe_in` | 禁输，提示在电脑上直接回复或换用支持遥控的终端，附「重新检查」按钮 |
| `SCREEN_LOCKED` | 电脑锁屏中（仅需前台解锁的 L2 会话；L1 终端/CLI 不受锁屏影响） | `controlHost`（L2 适配器命中且 `needsUnlock: true` 且 `screenLocked: true`）；老版电脑只给 `canSendPrompt: true, needsUnlock: true` 时同样按锁屏处理 | **输入框保持可用**；发出的消息进待发队列并标明「电脑解锁后自动发」，提供「检查是否已解锁」按钮 |
| `DESKTOP_TOO_OLD`（以及 `UNKNOWN_METHOD` / 缺 `control.sendPrompt`） | 电脑端浮屿或手机远控插件版本太旧 | 手机桥缺少 `agents.control/v1` 服务，或 `desktop.about.methods` 缺少 `control.sendPrompt` / `control.capabilities` 返回方法不存在 | 禁输，提示去电脑浮屿「设置 → 关于」更新，附「查看电脑状态」按钮 |

**锁屏事件与解锁自动补发**：

- 手机桥可选注入 `system-context/v1`，订阅 `lock` 事件并向手机推送可选事件 `desktop.lock`（`{ locked: boolean }`）。老版手机忽略未知事件；连着没有 `system-context/v1` 的老版浮屿时手机桥不报错，手机在重连或 `control.capabilities` 变为解锁时同样触发补发。
- 锁屏期间发出的消息沿用现有 `Outbox` 与加密待发队列存储（`Paths.cache/fuyu-outbox-v1/fuyu-outbox.enc`），不写明文；由每条消息固定的 `clientId` 配合手机桥 `sendOnce` 保证每条最多执行一次。电脑解锁后按进队顺序逐条发送，失败项留在队列中显示具体错误，可重试或删除；App 被杀掉重开后队列仍在（按现有 Outbox 恢复约定变为待确认，防止隔很久自动发出过期指令）。

## 会话里发图片、截图和文件（E113.19.19）

手机会话输入栏在当前会话可回复且电脑端支持附件能力时，左侧显示「＋」入口（相册、拍照、文件）。选好后在输入栏上方展示横向缩略图条，可预览、可删；支持纯附件（无文字）发送；断网或电脑锁屏时附件副本（暂存在不进系统备份的 `Paths.cache/fuyu-outbox-v1/files/`）与文字一起进入加密待发队列，重连或解锁后先上传附件再发 prompt，发完或取消即删本地副本。

### 能力判断与兼容

- `desktop.about` 在新版手机桥的 `methods` 中暴露 `control.uploadStart`、`control.uploadChunk`、`control.uploadDone`、`control.uploadCancel`，并在 `features` 中附带 `"control.attachments"`。
- 老版电脑缺少这 4 个方法时，手机输入栏隐藏「＋」入口；老版手机不调用上传方法也不在 `control.sendPrompt` 中传 `attachments`，双方完全兼容。
- 手机会按电脑记住最近一次在线时拿到的附件支持状态，避免连着新版电脑时刚断网就隐藏离线发附件入口；连着老版电脑或未确认支持时始终隐藏。

### 分块上传方法与安全边界

沿用手机远控现有的端到端加密通道（与 `builtin:file-shelf` 相同的 64 KiB 分块和节流规则，无需打开文件中转站权限，权限与 `control.sendPrompt` 一致）：

| 方法 | 参数 | 返回 / 规则 |
|---|---|---|
| `control.uploadStart` | `{ provider, sessionId, name, bytes, mime?, kind?: "image" \| "file" }` | 返回 `{ upload, chunkBytes, chunks, paceMs, maxBytes }`；先过电脑端「允许远程控制桌面」与 `agents.control/v1` 授权（未开控制回 `DESKTOP_CONTROL_NOT_GRANTED`），校验 `provider` / `sessionId` 为电脑端当前已知会话（否则回 `NOT_FOUND`），并核对单文件上限、单设备并发未完成上传上限（3，含并行占位与 0 字节文件）与字节/文件数磁盘配额 |
| `control.uploadChunk` | `{ upload, index, data /* base64url */ }` | 先过电脑端控制授权（未开控制回 `DESKTOP_CONTROL_NOT_GRANTED`）；返回 `{ received, paceMs }`；核对调用方 `deviceId`、顺序递增块号与精确字节数，链路降级超限时立即中止并删 `.part-*` |
| `control.uploadDone` | `{ upload }` | 先过电脑端控制授权（未开控制回 `DESKTOP_CONTROL_NOT_GRANTED`）；原子重命名为电脑端重新生成的随机文件名，返回 `{ attachment: { id, name, bytes, kind }, item: { id, name, size } }` |
| `control.uploadCancel` | `{ upload }` | 先过电脑端控制授权（未开控制回 `DESKTOP_CONTROL_NOT_GRANTED`）；核对归属后关闭句柄并删除 `.part-*`，返回 `{ cancelled: true }` |

### 电脑端临时目录、命名、配额与清理

- **位置**：插件数据目录下的 `session-attachments/`（`<家目录>/plugins-v3/data/@fuyu/mobile-bridge/session-attachments/`），按会话分目录：`s-<SHA-256("session-attachments|" + provider + "\0" + sessionId) 前 32 位十六进制>/`。
- **文件名重生成**：手机发来的 `name` 当作不可信输入，仅剥离路径段、剔除控制字符/非法字符与 Windows 保留名后截断到 120 字符作展示用；落盘文件名由电脑端重新生成 `<YYYYMMDD-HHMMSS>-<16位随机十六进制><安全扩展名>`（仅放行白名单内的图片、PDF 与常见纯文本/数据扩展名，无扩展名时才按安全 MIME 映射，其余扩展名如 `.exe`、`.bat`、`.ps1`、`.lnk`、`.sh`、`.svg`、`.html` 等一律改落盘为 `.bin`），并经 `resolve` 二次确认严格落在 `session-attachments/` 内。
- **大小与数量上限**：
  - 单文件上限：局域网 / Tailscale 直连 **20 MiB**，中继 **5 MiB**（超限回 `TOO_LARGE`）；
  - 单条消息最多 **5 个**附件（超限回 `BAD_PARAMS`）；
  - 单会话临时目录上限 **50 MiB** / **50 个文件**，全电脑所有会话临时附件总上限 **200 MiB** / **200 个文件**（0 字节文件同样计入，超限时先自动淘汰 5 分钟活跃宽限期以外的最旧文件，仍不够回 `QUOTA_EXCEEDED`）。
- **清理周期**：附件保留 **24 小时**，手机桥每 **15 分钟**自动清理过期文件与空会话目录；未完成的分块上传超过 **60 秒**无活跃自动中止删 `.part-*`，启动与停机时一并清理残留 `.part-*`。

### `control.sendPrompt` 附件引用与代理通道

- `control.sendPrompt` 新增可选字段 `attachments?: { id: string; name?: string }[]`（最多 5 项）。带有非空 `attachments` 时允许 `text` 为空字符串；不带 `attachments` 时 `text` 仍须非空。
- 手机只能传服务端签发的不透明 `id`（绝不接受手机传入的电脑端路径）。手机桥核对每个 `id` 均属于当前 `deviceId` 且与目标 `(provider, sessionId)` 一致、且对应文件仍在受管目录内（否则回 `ATTACHMENT_NOT_FOUND` 或 `ATTACHMENT_EXPIRED`）。
- **各代理通道实测结论**：当前电脑端 `agents.control/v1` 的全部 L1（`tmux`、`wezterm`、`vscode`、`claude-cli`、`codex-cli`、`agy-cli`）与 L2（`claude-desktop`、`antigravity-desktop`、`terminal`）通道均只接受纯文本 `text`，不直接接收结构化图片参数。因此手机桥在核对归属后，将电脑端绝对路径按一行一个附加到 prompt 末尾（有文字时以空行分隔，无文字时仅路径行），由各代理按路径读取图片或文件内容；拼接后总字节数仍受 32 KiB 限制。
- **图片压缩与 HEIC**：手机端已安装 `expo-image-manipulator` 原生模块（需随新商店包一起重编原生包），并在相册、拍照及「选择文件」选入静态图片时顺序执行发送前像素级缩图（解码阶段按长边 ≤ 2048 下采样以防大图 OOM，输出 JPEG 质量 0.85、HEIC 转 JPEG、保留动画 GIF 原样）；先缩图再核对当前链路单文件上限（直连 20 MiB / 中继 5 MiB），避免大图误报超限。旧版未编入该原生模块的二进制通过 `requireOptionalNativeModule("ExpoImageManipulator")` 自动降级为原图校验，不会崩溃。

## 谁能发指令、停下一轮（E113.19.16）

`agents.control/v1` 是公开服务，发指令等于替用户在终端里打字、让代理改仓库，所以 `controlHost` 按调用方插件把关（宿主填的 `caller`，不看请求字段），规则在 `host/desktopControlGate.mjs`，L1、L2 一样：

- **放行**：手机远控 `@fuyu/mobile-bridge` 的宿主部分（来源是市场、开发或内置，不在受限宿主里）；声明了 `computer:control` 又在电脑上拿到「能控制电脑」授权（`systemControl.grantStatus` 的 `computer`）的插件宿主部分。
- **别的调用方**（没授权的插件、手动安装的受限插件、窗口部分、浮屿自己的窗口、没有调用方）：`sendPrompt` 回 `accepted: false`、`DESKTOP_CONTROL_NOT_GRANTED`，`interrupt` 回 `stopped: false` 和同一个码，都不调 Rust 的 `sendL1` / `sendDesktop` / `interrupt`，也不碰第三方适配器；`capabilities` 照常探测，但回 L3、`canSendPrompt: false`、不报 `canInterrupt` 和 `channel`。`listAdapters` 只读，不把关。
- **接缝上的适配器**（`agents.controls/v1`）：只有登记它的插件（接缝条目的 `plugin`）同样放行时才参与匹配，所以没授权的插件登记 `provider: "*"` 也拿不到发给别的会话的提示词。旧入口 `agents.controls` 登记的算在宿主 `agents` 名下，不参与匹配。
- **剪贴板写操作沿用同一把关思路**（`clipboard/v1` 的 `copyImage` / `setFavorite` / `remove`，E113.19.35，规则在 `src/desktop/ui/features/clipboard/host/writeGate.mjs`）：仅放行内置插件、市场/开发/内置来源的 `@fuyu/mobile-bridge` 宿主，或声明 `computer:control` 且已获授权的第三方插件宿主；受限宿主、窗口调用和未授权调用方一律拒（未声明回 `permission-undeclared`，其余回 `forbidden`，不调 Rust）。
- 岛自己的界面不经过这个服务，不受影响。

## 回复 Claude 桌面版的会话（L2，E113.19.15）

Claude 桌面版 Code 页里的会话没有终端可注入（L1 不给），由内置 agent-status 的 L2 适配器 `fuyu.claude-desktop` 接手，只在 macOS 上有。

- **能力**：电脑能把这条会话对上桌面版的记录（`claude-code-sessions/…/local_<id>.json`，按钩子 id 找 `cliSessionId`）时，`agents.control.probe` 多给 `desktopApp: "claude"`，`control.capabilities` 回 `controlTier: "L2"`、`canSendPrompt: true`、`bringsToFront: true`、`adapterId: "fuyu.claude-desktop"`，不给强度、模型和权限模式；屏幕锁着时 `needsUnlock: true`。
- **「允许远程控制桌面」**：2026-12-17 起默认开（用户定，原来默认关，要用户亲手打开）。老用户：手机桥 `config.json` 多了可选字段 `configVersion`，有配置文件的老用户保留已存的值（缺这一项的按旧默认关），没有配置文件（装了没点过设置）的更新后是开。手机桥的 `allowDesktopControl` 关着时（用户关掉，或老配置里本来就是关），`control.capabilities` 把带 `bringsToFront` 的结果改成 `canSendPrompt: false` 加 `needsDesktopControl: true`，手机在输入框处写明去哪里打开；`control.sendPrompt` 的 `allowForegroundFallback` 照旧只有这个开关开着才传到电脑。
- **只认两种调用方**：和所有会话一样，见上一节「谁能发指令、停下一轮」。手机远控的「允许远程控制桌面」开关仍由手机桥把关：关着时它不传 `allowForegroundFallback`。
- **手机要显式同意拉前台**：手机看到 `bringsToFront` 时，在输入框上方写「发出后会把电脑上的 Claude 窗口拉到前台」，发消息时带 `allowForegroundFallback: true`；没带的老版 App（看不到这句提示）在「允许远程控制桌面」开着时由手机桥替它补上：桥先查一次 `capabilities`，是 `bringsToFront` 的会话就传 `allowForegroundFallback: true`，因为这个开关本身就是用户的同意；开关关着时谁都不传。电脑这边收到不带的请求，适配器回 `FOREGROUND_NOT_ALLOWED`，一个键都不按。
- **电脑上怎么送**（`agents.control.sendDesktop`，Rust 在 `src/desktop/tauri/src/agent_status/claude_desktop_send.rs`，判断都在内核 `agent_status/control/claude_desktop.rs`）：
  1. 屏幕锁着回 `SCREEN_LOCKED`；会话正在跑或在等你（`running` / `waiting`）回 `SESSION_BUSY`；没有会话记录回 `NO_TRANSCRIPT`；没有辅助功能权限回 `NO_ACCESSIBILITY`；桌面版没开回 `APP_NOT_RUNNING`。
  2. 把 Claude 调到前台，再发 `claude://claude.ai/epitaxy/local_<id>` 切到这条会话。
  3. 用辅助功能核对：前台是 Claude（`com.anthropic.claudefordesktop`）、焦点是 Code 输入框（`AXTextArea`，DOM class 含 `ProseMirror`）、这个网页的标题是「<会话标题> - Claude Code」（标题被截短时按前缀比）。4 秒内对不上，按情况回 `NOT_FRONT`、`NOT_IN_INPUT`、`WRONG_SESSION`；焦点不在输入框时，窗口里只有一个输入框才替它聚焦一次，分屏有两个就不猜。输入框里已有草稿回 `INPUT_NOT_EMPTY`，不和用户的草稿混在一起。
  4. 粘贴前再次查锁屏（已锁直接回 `SCREEN_LOCKED`，不碰剪贴板也不粘贴）；随后存下剪贴板的全部内容（每一项的每种类型），写入要发的文字（带 `org.nspasteboard.TransientType`，浮屿自己的剪贴板历史这几秒也不记），按 ⌘V；1.5 秒内轮询核对输入框出现这段文字且期间未锁屏（锁屏回 `SCREEN_LOCKED`，未落入回 `PASTE_FAILED`）。
  5. 回车前再查锁屏（已锁回 `SCREEN_LOCKED`）并核对前台、焦点、标题和输入框里的文字（不对回 `FOCUS_LOST`），任一未过均还原未被他人改动的剪贴板且不按回车；全部通过再按回车并还原未被改动的剪贴板。
  6. 回车后 12 秒内在这条会话的记录里看到一条用户消息含这段文字（空白归一后比前 120 个字），才回 `accepted: true`、`mode: "claude-desktop"`；看不到回 `DELIVERY_FAILED`。
- **手机上的错误文案**：手机把上面的错误码翻成中英文（`src/mobile/src/ui/session/desktopReply.ts`），排队里那条显示「没发出去 · <原因>」；不认识的码照旧显示电脑给的 `message`。
- **还没做**：Windows（UI Automation 找输入框）没做，那边 `sendDesktop` 回 `UNSUPPORTED`、`probe` 不给 `desktopApp`；WorkBuddy、Cursor、Codex 等其他桌面 App 往后排。

## 回复普通终端里的会话（L2，E113.19.28）

Claude Code、Codex、Antigravity CLI（`agy`）、opencode 等命令行代理**正在跑**，且跑在系统「终端」（Terminal）、iTerm2 或 Ghostty 里、没有 L1 静默通道（不在 tmux / WezTerm / VS Code 里）时，由内置 agent-status 的 L2 适配器 `fuyu.terminal` 接手，只在 macOS 上有。

- **支持的终端**：系统「终端」（`Terminal.app`）、iTerm2、Ghostty（三者均可通过 AppleScript 按 tty 切换标签并读取最前窗口当前选中标签/终端的 tty：Terminal 读 `tty of selected tab of front window`，iTerm2 读 `tty of current session of current window`，Ghostty 读 `tty of focused terminal of selected tab of front window`）。其他终端不支持。
- **能力**：会话在本机（非远程）、进程链非空（正在跑）、没有 L1 通道、宿主程序为上述三种终端之一且拿得到合法 `/dev/tty…` 时，`agents.control.probe` 在没有命中 Claude 桌面版的前提下给 `desktopApp: "terminal"`；`fuyu.terminal`（`provider: "*"`）匹配后回 `controlTier: "L2"`、`canSendPrompt: true`、`bringsToFront: true`、`adapterId: "fuyu.terminal"`，屏幕锁着时 `needsUnlock: true`。同样受「允许远程控制桌面」开关、调用方权限把关与 `allowForegroundFallback: true` 约束；没带 `allowForegroundFallback: true` 时回 `FOREGROUND_NOT_ALLOWED`，一个键都不按。
- **安全与控制字符**：L1 终端注入通道（`tmux`、`wezterm`、`vscode`）与 L2 终端通道共用同一套文字校验（`validate_terminal_text`）：除 `\n`、`\t` 外，消息里出现任何控制字符（包括 ESC `\x1b`、括号粘贴结束序列 `\x1b[201~` / `\u{009b}201~`、`\r`、`\x03`、`\x04`、`DEL`、C1 控制字符等）或纯空白一律拒绝，回 `BAD_TEXT`，避免终端把它们当按键或转义序列执行；正常多行文字、中文与表情均放行。
- **电脑上怎么送**（`agents.control.sendTerminal`，Rust 在 `src/desktop/tauri/src/agent_status/terminal_send.rs`，与 `claude_desktop_send.rs` 共用同一个发送互斥；纯判断在内核 `agent_status/control/terminal_session.rs`）：
  1. 屏幕锁着回 `SCREEN_LOCKED`；消息含禁用控制字符回 `BAD_TEXT`；会话不在受支持的本机终端里回 `NO_DESKTOP_SESSION`；会话正在跑、在等你或读不到当前状态（`running` / `waiting` 未关闭，或找不到会话摘要）回 `SESSION_BUSY`（与 L1 `terminal_guard` 一致，防止盲打进审批框；支持插话的 Claude Code / Codex 在 `running` 且带 `steer: true` 时放行，但 `waiting` 与未知态仍拒发）；没有完整会话记录游标回 `NO_TRANSCRIPT`；没有辅助功能或发按键权限回 `NO_ACCESSIBILITY`；对应终端未运行回 `APP_NOT_RUNNING`；用 `AEDeterminePermissionToAutomateTarget(..., askUserIfNeeded=false)` 只读预检未获该终端自动化授权回 `NO_AUTOMATION`（绝不弹系统授权框、直接释放发送锁）。
  2. 激活对应终端并调用 `terminal_tabs::select_checked` 切到该会话的 tty 标签（所有 `osascript` 调用带 5 秒超时，超时立即终止并回收子进程），4 秒内轮询核对：前台应用必须是目标终端，且最前窗口当前选中标签/终端的 tty 必须与会话 tty 一致；期间若 `osascript` 返回 `-1743`/`-1744` 立刻回 `NO_AUTOMATION`，超时立刻中止并回 `WRONG_SESSION`、释放发送锁，4 秒内对不上分别回 `NOT_FRONT` 或 `WRONG_SESSION`，不打字。切标签完成后、粘贴前再次复查会话状态（已进入 `waiting` 或不可读时回 `SESSION_BUSY`）。
  3. 粘贴前再次查锁屏（已锁直接回 `SCREEN_LOCKED`，不碰剪贴板也不粘贴）；随后暂停剪贴板历史捕获，存下剪贴板全部内容，写入带 `org.nspasteboard.TransientType` 的临时文字后按 ⌘V；稍等后回车前再查锁屏（已锁回 `SCREEN_LOCKED`）并核对前台与选中 tty（不对回 `FOCUS_LOST`），任一未过均还原未被他人改动的剪贴板且**不按回车**；全部通过再按回车并还原未被改动的剪贴板。
  4. 回车后 12 秒内按对应 `provider` 从会话记录核对是否出现含这段文字的用户消息（与 Claude 桌面版共用游标与匹配逻辑），看到才回 `accepted: true`、`mode: "terminal"`，否则回 `DELIVERY_FAILED`。
- **限制**：
  - **看不到草稿**：普通终端不暴露输入行草稿，无法像 Claude 桌面版那样检查 `INPUT_NOT_EMPTY`；若用户在终端输入行里留着未发出的字，粘贴的内容会接在后面。
  - **仅 macOS**：Windows 上 `sendTerminal` 回 `UNSUPPORTED`，`probe` 不给终端 `desktopApp`。

## 回复 Antigravity 桌面版的会话（L2，E113.19.28）

Antigravity 桌面版（`/Applications/Antigravity.app`，bundle `com.google.antigravity`，`antigravity_focus::Product::Desktop`）的会话属于 GUI 会话（L1 不给；Antigravity CLI 关闭后走 L1 `agy-cli`，运行在受支持终端里时走 L2 `fuyu.terminal`），由内置 agent-status 的 L2 适配器 `fuyu.antigravity-desktop` 接手，只在 macOS 上有。Antigravity IDE（`Product::Ide`）界面属 VS Code 类编辑器，暂不接入。

- **能力**：会话在本机（非远程）、`provider` 为 `antigravity` 且 `antigravity_focus::session_product` 判定为 `Desktop` 时，`agents.control.probe` 在未命中 Claude 桌面版的前提下给 `desktopApp: "antigravity"`；`fuyu.antigravity-desktop` 匹配后回 `controlTier: "L2"`、`canSendPrompt: true`、`bringsToFront: true`、`adapterId: "fuyu.antigravity-desktop"`，屏幕锁着时 `needsUnlock: true`。同样受「允许远程控制桌面」开关、调用方权限把关与 `allowForegroundFallback: true` 约束；没带 `allowForegroundFallback: true` 时回 `FOREGROUND_NOT_ALLOWED`，一个键都不按。
- **电脑上怎么送**（`agents.control.sendAntigravity`，Rust 在 `src/desktop/tauri/src/agent_status/antigravity_desktop_send.rs`，与 `claude_desktop_send.rs` / `terminal_send.rs` 共用同一个发送互斥；纯判断在内核 `agent_status/control/antigravity_desktop.rs`，Mac 无障碍读取在 `agent_status/control/antigravity_desktop_ax.rs`）：
  1. 屏幕锁着回 `SCREEN_LOCKED`；非本机 Antigravity 桌面版会话回 `NO_DESKTOP_SESSION`；会话正在跑或在等你（`running` / `waiting` 且未关闭）回 `SESSION_BUSY`；没有完整会话记录游标回 `NO_TRANSCRIPT`；没有辅助功能或发按键权限回 `NO_ACCESSIBILITY`；Antigravity 桌面版未运行回 `APP_NOT_RUNNING`。
  2. 把 Antigravity 调到前台，并复用 `antigravity_focus::select_session` 经无障碍树按 `/c/<会话 id>` 切到目标对话（找不到对应窗口或侧栏链接时回 `WRONG_SESSION`）。
  3. 4 秒内用辅助功能（`AXManualAccessibility`）核对：前台是 Antigravity（`com.google.antigravity`）、焦点是消息输入框（`AXTextArea` 且 `AXDescription` 为 `Message input`）、焦点向上找到的 `AXWebArea` 的 `AXURL` 经 `antigravity_focus::conversation_url_matches` 对得上这条会话 id。4 秒内对不上分别回 `NOT_FRONT`、`NOT_IN_INPUT`、`WRONG_SESSION`；焦点不在输入框时，窗口里只有一个输入框才替它聚焦一次。输入框里已有草稿回 `INPUT_NOT_EMPTY`，不打字。
  4. 粘贴前再次查锁屏（已锁直接回 `SCREEN_LOCKED`，不碰剪贴板也不粘贴）；随后暂停剪贴板历史捕获，存下剪贴板全部内容，写入带 `org.nspasteboard.TransientType` 的临时文字后按 ⌘V；1.5 秒内轮询核对输入框已落入这段文字且期间未锁屏（锁屏回 `SCREEN_LOCKED`，未落入回 `PASTE_FAILED`）。
  5. 回车前再查锁屏（已锁回 `SCREEN_LOCKED`）并核对前台、输入框、URL 与文字（不对回 `FOCUS_LOST`），任一未过均还原未被他人改动的剪贴板且不按回车；全部通过再按回车并还原未被改动的剪贴板。
  6. 回车后 12 秒内从该会话记录核对是否出现含这段文字的用户消息（与 Claude 桌面版共用游标与匹配逻辑），看到才回 `accepted: true`、`mode: "antigravity-desktop"`，否则回 `DELIVERY_FAILED`。
- **限制**：
  - **仅 macOS 桌面版**：Windows 上 `sendAntigravity` 回 `UNSUPPORTED`，`probe` 不给 `desktopApp: "antigravity"`；Antigravity IDE（`Product::Ide`）暂不支持。

## 停下这一轮：`control.interrupt`

参数 `{ provider, sessionId }`，返回 `{ stopped, mode?, errorCode?, message? }`。只停当前这一轮，不关会话：

- 手机经 `claude-cli` / `codex-cli` / `agy-cli` 通道起的那次运行（电脑记着它起的子进程）：结束这个进程（Windows 上连子进程一起），`mode` 是 `cli`。
- 在 tmux / WezTerm 里正在跑的会话：往那个窗格发一个 Esc，`mode` 是 `tmux` / `wezterm`。
- 会话没在跑回 `NOT_RUNNING`，没有能停的通道回 `NO_INTERRUPT_CHANNEL`，发不出去回 `DELIVERY_FAILED`。

`control.capabilities` 在能停时多给 `canInterrupt: true`；手机只在这时把发送键换成停止键。老版浮屿没有这个方法，也不给 `canInterrupt`，手机就不显示停止键。

## 审批选「本会话都允许」：`approvals.list` / `approvals.decide`

每条待审项由电脑端按代理原生钩子能力给出可选字段 `sessionAllow`（代理不支持、没查到公开契约、范围过宽，或插件未获「按会话放行」授权时均不出现，不写 `null`）。没有 `sessionAllow` 时，手机不显示「本会话都允许」选项，界面与单次批准完全一致；浮屿不在自身内存或磁盘里替不支持的代理记规则自动放行。

### 待审项字段：`ApprovalItem.sessionAllow?`

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 电脑对规范化后的会话放行规则算出的确定性标识（最长 256 个字符，例如 `rule:Bash(git add *)`、`mode:acceptEdits`） |
| `kind` | `"commandPrefix"` \| `"commandExact"` \| `"path"` \| `"tool"` \| `"acceptEdits"` | 放行范围类别：命令前缀、完全相同的一条命令、指定路径读写/编辑、具体非宽泛工具、或改文件、删除和移动项目内的文件都不再问 |
| `summary` | `{ "zh-CN": string; en: string }` | 电脑生成的「选了以后到底放开什么」的可读说明（如 `{ "zh-CN": "本会话里所有 git add 开头的命令", en: "Commands starting with git add in this session" }`）；手机按当前界面语言原样写在按钮旁和确认框里，不自己拼猜 |
| `rule?` | string | 代理原始规则表达式（如 `Bash(git add *)`），供确认框与电脑端审计记录展示 |

### 只放行名单里的（其余只能一次一次批）

认不出就不给。电脑端只在下面几种情况生成 `sessionAllow`，展示的说明和回给代理的规则出自同一次解析。共同前提：建议只有一条、只含一条规则、`behavior` 写明 `allow`，没有认不出的字段；规则和当前请求是同一个工具（`Edit` 规则也认 `Write`、`MultiEdit`、`NotebookEdit` 的请求）；文字里没有控制字符、方向字符、零宽字符、行分隔、非普通空格，也没有连续 8 个以上空格。

**命令**（`session_commands.rs`）。「任意参数」只给 Claude Code 的 `Bash`，`PowerShell` 和 Qoder 只给不带 `*` 的精确命令。精确命令里只能出现表里的选项，加上由字母、数字和 `. _ - / ~` 组成的普通参数；引号、变量、重定向、管道、`..`、绝对路径、环境变量前缀、带路径的程序名都不给。

| 命令 | 能不能带任意参数 | 可用选项（精确命令） | 为什么 |
|---|---|---|---|
| `git status` | 能 | `--short -s --branch -b -sb --porcelain` | 只读；参数不能指定要执行的程序，也不能写文件 |
| `git add` | 能 | `--all -A --update -u --verbose -v` | 只改暂存区；参数不能指定要执行的程序。命令替换 `git add $(…)` 实测 Claude Code 2.1.341 仍会询问 |
| `git diff` | 不能 | `--stat --shortstat --numstat --name-only --name-status --cached --staged --check --` | 任意参数里有 `--output`（写文件）和 `--ext-diff`（执行程序） |
| `git log` | 不能 | `--oneline --stat --graph --all --decorate --name-only --name-status -p -n -<数字> --` | 同上，还有 `--show-signature` 会调外部程序 |
| `git show` | 不能 | `--stat --name-only --name-status --oneline` | 同 `git diff` |
| `git commit` | 不能 | `--all -a --no-edit -m -am` | 会跑仓库钩子；`-F` 能读任意文件，`--amend`、`--no-verify` 不给 |
| `cargo check` / `test` / `build` | 不能 | `--workspace --all-targets --all-features --no-default-features --release --lib --locked --offline --quiet -q -p` | `--config`、`--manifest-path` 能换掉执行的程序或项目 |
| `cargo clippy` | 不能 | 同上，加 `-- -D` | 同上 |
| `cargo fmt` | 不能 | `--all --check` | 同上 |
| `go test` | 不能 | `-v -race -short -count=1` | `-exec`、`-toolexec` 能执行任意程序 |
| `go build` / `go vet` | 不能 | `-v`（`build` 另有 `-race`） | `-toolexec`、`-vettool` 能执行任意程序 |
| `npm test`、`pnpm test`、`yarn test` | 不能 | 无 | 多出来的参数会传进脚本，`--script-shell`、`--prefix` 还能换掉外壳或项目 |
| `npm run <脚本名>`、`pnpm run <脚本名>` | 不能 | 无，只能有一个脚本名 | 同上；`yarn run` 会回落到执行依赖里的程序，不给 |
| `pytest` | 不能 | `-q -v -x` | `-p`、`--rootdir` 能加载别处的代码 |

`git commit` 往下的命令会执行项目里的代码，说明里写明「会执行项目里的代码」。解释器、包管理器的其他子命令、`npx` 一类执行器、`make`、容器、`ssh`、`curl`、`find`、`rm`，以及 `cat`、`ls`、`grep`（能读到项目外的密钥）都不在名单里。

**文件**（`session_paths.rs`，只认 `Edit`、`Read`）：必须知道请求的 `cwd`，且它是用户目录下面的具体项目目录，不是用户目录本身或根目录。`//` 绝对路径必须在 `cwd` 里面，`~` 不给。前面至少有一个具体的文件夹，通配只能是末尾的 `*`、`**`、`*.<扩展名>` 或 `**/*.<扩展名>`。任何一段是 `..`、以 `.` 开头（`.git`、`.ssh`、`.claude`、`.cursor`、`.vscode`、`.env`、`.zshrc`、`.github` 等），或名叫 `package.json`、`Makefile`、`justfile`、`node_modules`、`LaunchAgents`、`Startup` 等，都不给。

**抓网页**（只给 Claude Code）：`domain:` 加一个完整的公网域名，不带 `*`。IP、本机、内网后缀、`nip.io` 一类解析回内网的域名、公共后缀、`xn--` 都不给。

**MCP 工具**：一个写全的 `mcp__<server>__<tool>`，工具名以 `get`、`list`、`read`、`search`、`find`、`describe` 开头，且没有 `run`、`exec`、`script`、`sql`、`command`、`create`、`delete`、`write`、`send`、`secret`、`token` 这类词。

**改文件模式**（只给 Claude Code，且当前请求本身是改文件）：`setMode: "acceptEdits"`。官方文档写明这个模式除了改文件，还自动放行工作目录内的 `mkdir`、`touch`、`rm`、`rmdir`、`mv`、`cp`、`sed`（PowerShell 另有 `Remove-Item`、`Set-Content` 等），所以说明写「改文件、删除和移动项目内的文件都不再问」。其他模式一律不给。

### 裁决与防并发串批：`approvals.decide`

- 参数：`{ id, decision: "allow" | "deny" | "allowSession", message?, sessionAllowId? }`。
- 当 `decision` 为 `"allowSession"` 时：
  - 必须同时传非空的 `sessionAllowId`（手机看到的那份 `sessionAllow.id`），缺失或超长回 `BAD_PARAMS`（宿主服务层 `bad-params`）；
  - 电脑（及手机桥前置复核）核对当前待审项 `id` 仍处于队头活跃态且其 `sessionAllow.id === sessionAllowId`；若待审项无 `sessionAllow` 或内容已切换（`sessionAllow.id` 对不上），立即拒绝并回 `SCOPE_MISMATCH`（宿主服务层 `scope-mismatch`），绝不降级成单次允许或放错规则；
  - 成功后回 `{ accepted: true, id, decision: "allowSession" }`，`approvals.closed` 事件中的 `decision` 同为 `"allowSession"`。

### 授权与审计：独立第三档

- `approvals/v1` 的 `ApprovalGrantLevel` 保留原有两档含义不变，新增第三档 `"allow-session-and-deny"`：
  - `"deny-only"`：只允许 `"deny"`；
  - `"allow-and-deny"`：只允许 `"allow"` 与 `"deny"`，调用 `"allowSession"` 回 `not-permitted`（手机桥映射为 `NOT_PERMITTED`）并记入审计；**存量已授过权的用户停留在原档位，不会自动多出按会话放行能力**；
  - `"allow-session-and-deny"`：由用户在电脑「插件详情 › 概览」明确切换到这一档后，才允许调用 `"allowSession"`；2026-12-17 起用户定，装完后的「允许」框里「手机可以批准 AI 代理的操作」默认勾选（对应这一档，只对 `@fuyu/mobile-bridge` 且来源是市场、开发或内置的插件列出，可取消勾选），用户点「允许选中的 N 项」即授予，原来审批不在安装弹窗里、要在详情里手动选；设置页的批量「一键允许全部」不带审批。存量已授过权的用户仍停在原档位，不自动升级。
- 手机桥在 `approvals.list` 返回与 `approvals.arrived` 推送前读取 `approvals.permission()`：当 `decideGrant !== "allow-session-and-deny"`（包括连着没有该能力的老版浮屿，或用户尚未授予第三档，包括没点「允许」框的新装用户）时，手机桥剥离 `sessionAllow`，手机界面不显示该选项。
- 电脑端审计记录（`PluginApprovalAuditEntry`）写明 `decision: "allowSession"` 与放行范围（`scope`；精确命令和手机传来但对不上的范围超过 32 个字时，只留开头加一段哈希，不把整条命令记下来）。

### 手机界面的确认约定

- 首页会话行内只给「批准一次」「拒绝」和「看全文」，不放「本会话都允许」：这一项放开的范围大，要在看得到全部内容的地方点。
- 「本会话都允许」和「批准」守同一道门：要批的内容没完整显示过、或者电脑端给的内容不全时，两个都不出现。
- 审批页、会话页置顶审批卡统一：没有 `sessionAllow` 时界面与现有单次批准一模一样；有 `sessionAllow` 时，默认实心主按钮为「允许一次」，并在旁边原样写出电脑给的范围说明与次级按钮「本会话都允许」。
- 点「本会话都允许」不直接发出请求，必须弹出二次确认框，写清**放开范围**、**所属会话**、**所在电脑**（SSH 会话写远程主机，并注明经哪台电脑连接）及「会话结束后自动失效」，用户点确认后才携带 `sessionAllowId` 提交。

### 各家代理支持情况与依据

下表覆盖浮屿审批与状态模块涉及的全部代理（代码位置见 `src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/{decision,session_allow,opencode,submit}.rs` 及 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/`；Claude Code `permission_suggestions` 真实结构已对照官方文档 <https://code.claude.com/docs/en/hooks> 第 2288–2384 行输入样本 `{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"rm -rf node_modules"}],"behavior":"allow","destination":"localSettings"}`、<https://code.claude.com/docs/en/permissions> 的 `Bash(npm test *)` / `Bash(ls:*)` / `PowerShell(...)` / `Edit(/src/**)` / `WebFetch(domain:...)` / 无 `ruleContent` 的 `mcp__<server>__<tool>` 语法，以及本仓 `docs/investigations/agent/agent-island-interaction-notes.md` 与 `tests/regression/agent/agent-approvals.tsx` 样本逐项核实）：

| 代理（`agent` id） | 支不支持按会话放行 | 依据字段 | 回什么内容 | 会话结束后失不失效 | 依据（官方文档或本机代码位置） |
|---|---|---|---|---|---|
| **Claude Code**（`claudeCode`） | **支持**（只限上面的名单） | `PermissionRequest` 输入的 `permission_suggestions[]`（单条 `addRules` 或 `setMode: "acceptEdits"`） | `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedPermissions":[...每项强制 "destination":"session"]}}}` | **失效**（`destination: "session"` 仅留内存，会话结束即丢弃） | 官方文档 <https://code.claude.com/docs/en/hooks>（`PermissionRequest` 与 `Permission update entries`）、<https://code.claude.com/docs/en/permissions>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/{decision,session_allow}.rs` |
| **Qoder CLI**（`qoder`） | **支持**（仅 CLI 的 `PermissionRequest`；只给精确命令、项目内文件和只读 MCP 工具） | `PermissionRequest` 输入的 `permission_suggestions[]` | 同 Claude Code：`hookSpecificOutput.decision` 带 `"behavior": "allow"` 与强制 `"destination": "session"` 的 `updatedPermissions` | **失效**（文档写明 `destination: "session"` 仅影响当前会话） | 官方文档 <https://docs.qoder.com/cli/hooks.md>（`#event-permissionrequest`）；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/harnesses/qoder.json`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/{decision,session_allow}.rs` |
| **Qwen Code**（`qwen`） | **不给** | 上游 2026-12-14 的源码（`04c6615`）调 `PermissionRequest` 钩子时没有传 `permission_suggestions` | 只回单次 `behavior: "allow"` / `"deny"` | 不适用 | 规则语义也对不上：不带 `*` 的 `Bash(git commit)` 按前缀匹配、会去掉任意环境变量前缀、域名规则含全部子域名。上游源码 <https://github.com/QwenLM/qwen-code>（`packages/core/src/permissions/rule-parser.ts` `matchesCommandPattern`、`packages/core/src/core/coreToolScheduler.ts`） |
| **Codex**（`codex`） | **不支持，不给** | 输入无 `permission_suggestions` | 只支持单次 `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`；带 `updatedPermissions` 会被 Codex 按拒绝（fail closed）处理 | 不适用 | 官方文档 <https://learn.chatgpt.com/docs/hooks>；本仓 `docs/research/agent/island-agent-approvals.md`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/decision.rs` |
| **WorkBuddy**（`workbuddy`） | **没查到，不给** | 没查到公开的 `permission_suggestions` / `updatedPermissions` 会话级契约 | 只回单次 `behavior: "allow"` / `"deny"` | 没查到，不给 | 官方文档 <https://cloud.tencent.com/document/product/1831/134517>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/workbuddy.rs`、`docs/research/agent/china-coding-agents.md` |
| **CodeBuddy Code**（`codebuddy`） | **没查到，不给** | 没查到公开的 `permission_suggestions` / `updatedPermissions` 会话级契约 | 只回单次 `behavior: "allow"` / `"deny"` | 没查到，不给 | 官方文档 <https://www.codebuddy.ai/docs/cli/plugins-reference>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/harnesses/codebuddy.json`、`docs/research/agent/china-coding-agents.md` |
| **ZCode**（`zcode`） | **不支持，不给** | `PermissionRequest` 钩子输入不含 `permission_suggestions`（仅有 `toolName`、`toolInput`、`riskLevel`、`sideEffectScope` 等），无代理建议规则可依 | 只回单次 `behavior: "allow"` / `"deny"` | 没查到会话结束失效契约，不给 | 上游源码 <https://github.com/zai-org/ZCode>（`apps/zcode-cli/packages/core/src/tool/executor/hook-flow.ts` `runPermissionRequestHooks`）；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/zcode.rs` |
| **OpenCode**（`opencode`） | **不支持单会话隔离放行，不给** | 1.x 事件有 `always`、2.x 请求有 `save` | 1.x 回复 `{"reply":"always"}` 写入项目实例 `InstanceState.approved`（同项目跨会话共享）；2.x 回复 `"always"` 经 `PermissionSaved` 写入 SQLite 持久化表；本机 2.x HTTP 已固定回 `"once"` | **不失效**（2.x 跨会话持久生效，1.x 跨同项目会话生效），因此不给 | 上游源码 <https://github.com/anomalyco/opencode>（1.x `packages/opencode/src/permission/index.ts`、2.x `packages/core/src/permission.ts`）；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/opencode.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-opencode-plugin.js` |
| **MiMo Code**（`mimo`） | **没查到，不给** | 复用 OpenCode 1.x 插件桥接，上游未公开独立单会话权限契约 | 只回单次 `{"reply":"once"}` / `"reject"` | 没查到（同源 OpenCode `"always"` 非单会话隔离），不给 | 本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/mimo.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/opencode.rs` |
| **DeepSeek Harness**（`dsh`） | **不支持，不给** | Cordis `approval/request` 事件仅含单次调用信息，无建议规则字段 | 返回值枚举仅支持 `'allowed-once'` \| `'rejected'` \| `'cancelled'` \| `'unavailable'` | 不适用 | 上游源码 <https://github.com/deepseek-ai/deepseek-harness/blob/main/packages/interaction/user-approval/src/types.ts>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-dsh-plugin.js`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/decision.rs` |
| **GitHub Copilot CLI**（`copilot`） | **不支持，不给** | `permissionRequest` 输入无 `permission_suggestions` | 只支持 `{"behavior":"allow"}` 或 `{"behavior":"deny","message":...,"interrupt":false}` | 不适用 | 官方文档 <https://docs.github.com/en/copilot/reference/hooks-configuration>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/copilot.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/decision.rs`（`behavior_response`） |
| **Factory Droid**（`droid`） | **不支持，不给** | 无 `PermissionRequest` 事件，仅挂 `PreToolUse` | `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"\|"deny"\|"ask"}}`，仅对当次调用生效 | 不适用 | 官方文档 <https://docs.factory.com/cli/configuration/hooks-guide>、<https://docs.factory.com/reference/hooks-reference>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/droid.rs` |
| **TRAE / TRAE CN**（`trae`、`traeCn`） | **不支持，不给** | 无 `PermissionRequest` 事件，仅挂 `PreToolUse` | `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"\|"deny"\|"ask"}}`，仅对当次调用生效 | 不适用 | 官方文档 <https://docs.trae.ai/ide/hook-configuration-reference>、<https://docs.trae.cn/ide_hook-configuration-reference.md>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/trae.rs` |
| **pi**（`pi`） | **不支持，不给** | 扩展 `pi.on("tool_call")` 仅收当次 `toolName` 与 `input`，无原生会话级放行表 | 放行回空、拒绝回 `{ block: true, reason }` | 不适用（不替代理自己记状态放行） | 官方文档 <https://pi.dev/docs/extensions>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-pi-extension.js` |
| **Cursor**（`cursor`） | **不支持，不给** | 无 `PermissionRequest`，`canDecide` 恒为 `false` | 钩子放行后仍需在 Cursor 窗口确认，不支持手机远程批准 | 不适用 | 官方文档 <https://cursor.com/docs/hooks>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/decision.rs`（`can_approve_provider`）、`host.rs` |
| **Antigravity**（`antigravity`） | **不支持，不给** | 原生仅 `PreToolUse`；由 `@fuyu/antigravity-approval` 经 `approvals/v1` `submit` 逐条提交单次请求 | `submit` 仅返回单次 `"allow"` \| `"deny"` \| `"ask"`，原生钩子无会话级规则回包 | 不适用（不替代理自己记状态放行） | 官方文档 <https://antigravity.google/docs/hooks/>；本机 `src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/submit.rs`、`plugins/v3/official/antigravity-approval/src/host.ts` |
| **Kimi Code / Grok CLI / 其他仅状态代理**（`kimiCode`、`grok` 等） | **不支持，不给** | 未接入审批队列（`PermissionRequest` 为只读通知或无此事件，`PreToolUse` 不能代批） | 不进入 `approvals/v1` | 不适用 | 本仓 `docs/research/agent/agent-harnesses.md`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/decision.rs` |

## 手机上直接回答 AI 提问：`approvals.list` / `approvals.decide`（E113.19.26）

已归一的 AI 提问（目前为 Claude Code、OpenCode、MiMo、ZCode 四家经 `AskUserQuestion` / 问题钩子上报的 `kind: "question"` 请求）由电脑端附上可选字段 `questions`，并置 `canDecide: true`；没有归一的代理或结构不完整时，不附带 `questions` 且 `canDecide: false`，手机退回「这类提问请在电脑上回答」。

### 待审项字段：`ApprovalItem.questions?`

每题：

| 字段 | 类型 | 说明 |
|---|---|---|
| `question` | string | 问题正文（同一条请求内不重复，最长 4000 字符） |
| `header?` | string | 可选短标题（最长 200 字符） |
| `multiSelect` | boolean | 是否多选；多选答案按选项顺序用 `", "` 拼成一条字符串 |
| `allowCustom` | boolean | 是否允许自定义输入一句；OpenCode / MiMo 显式传 `custom: false` 时为 `false`，否则为 `true` |
| `options` | `{ label: string; description?: string }[]` | 候选项列表（最多 32 项）；`allowCustom: false` 时至少有一项 |

### 提交回答：`approvals.decide`

- 参数：`{ id, decision: "answer", answers: Record<string, string> }`（不得同时传 `message` 或 `sessionAllowId`）。
- 电脑端校验：`answers` 必须覆盖每一题的 `question`、不得含多余键或空值；`allowCustom: false` 的题目只接受选项标签（多选时为合法标签按 `", "` 拼接），`allowCustom: true` 的自定义文本滤除控制字符并限制 2000 字符内。
- 回写路径：直接走电脑端内核已有的 `Queue::decide` + `question_reply`，与在桌面岛上点选或输入完全同一条路径（Claude Code / ZCode 回 `PreToolUse` `updatedInput.answers`，OpenCode / MiMo 回 `{ answers: string[][] }`）。
- 授权、安全与兼容：
  - 回答与「允许」同级：须插件已获 `"allow-and-deny"` 或 `"allow-session-and-deny"` 授权，`"deny-only"` 与未授权返回 `not-permitted` / `permission-denied` 并记审计；受同一套 10 秒 5 次限速约束；岛关闭时已报到且获授权的插件同样接住提问。
  - 手机端回答走「批准前验证」（面容 / 指纹），沿用「看全问题与选项再答」、800 ms 防误触；标题、问题、选项与说明作为不可信内容全部经不可见字符显式标记处理。
  - 老版电脑不下发 `questions` 且 `canDecide: false`，新版手机自动退回「请在电脑上回答」；老版手机忽略 `questions`，照常显示「请在电脑上回答」。

## 输入栏快捷回复与斜杠命令：`control.slashCommands`（E113.19.31）

手机在可回复的会话输入栏上方展示单行横滑快捷回复条，并在输入框开头输入 `/` 时弹出该会话可用的斜杠命令清单（仅在电脑端有数据时显示）。

### 手机端快捷回复本机存储

- 快捷回复存在 App 文档目录 `Paths.document/fuyu-quick-replies-v1.json`（Web 端用 `localStorage` 键 `fuyu.quickReplies.v1`），不走网络也不依赖电脑端；重装前不丢失。
- 未自定义前按界面语言提供默认项（中文：`继续`、`重试`、`解释一下你的思路`、`先停下等我确认`；英文：`Continue`、`Retry`、`Explain your reasoning`、`Pause and wait for my confirmation`）；用户可在「设置 → 快捷回复」或输入栏快捷条末尾入口增、删、改、排序或恢复默认。
- 演示模式下的修改仅留内存，退出演示后自动恢复用户原有列表，不污染真实数据。

### 斜杠命令清单：`control.slashCommands`（可选）

- **能力判断与兼容**：新版手机桥在 `desktop.about.methods` 中列出 `control.slashCommands`。老版电脑没有该方法时，手机不调用、输入 `/` 不弹清单；新版手机桥连着老版浮屿（桌面 `agents.control/v1` 尚无 `slashCommands` 方法）时自动回退为空清单；老版手机 App 不调用该方法，双方完全兼容。
- **参数与校验**：`{ provider, sessionId }`（只接受合法会话标识，手机传入的额外字段如 `cwd` / 路径一律忽略或拒绝，由电脑端通过已核验会话的 `agents.control.probe` 获取本机工作目录）。
- **返回**：`{ provider, sessionId, commands: AgentSlashCommand[] }`，每项 `{ name, description, descriptions?: { "zh-CN", en }, source?: "builtin" | "project" | "user" }`。
- **电脑端来源与安全边界**（`src/desktop/ui/features/agent-status/host/slashCommands.mjs`）：
  - 调用方与 `agents.control/v1` 其余控制方法同受 `desktopControlAllowed` 授权把关，窗口调用、受限宿主与未授权插件一律拒绝（`forbidden`）。
  - 目前仅对 Claude Code（`claudeCode` / `claude`）返回内置常用命令与项目（`<cwd>/.claude/commands`）及用户（`$CLAUDE_CONFIG_DIR/commands` 或 `~/.claude/commands`）自定义 `.md` 命令的名称和 frontmatter `description`；其余代理不扫盘，直接返回空清单。
  - 自定义命令扫描从会话目录（`cwd`）或用户配置根目录逐级校验到 `commands`（任意一级目录或内部子目录、文件为符号链接一律跳过），`realpath` 校验严格限定在基准目录与 `commands` 根目录内，递归深度上限 2、最多 60 条；每个 `.md` 文件仅读取前 512 字节提取闭合 YAML frontmatter 中的顶层 `description`，没有则留空，**绝不退回读取或回传文件正文首行**。

## AI 用量与额度：`agents.usage` 与 `agents.quotaAlert`（E113.19.30）

手机桥新增可选只读方法 `agents.usage` 及可选事件 `agents.usageChanged`、`agents.quotaAlert`，将电脑端现有 `agents/v1` 的用量与额度数据透传给手机，供电脑页「AI 额度」卡片、会话页头部提醒及后续推送分类（E113.19.23）使用。数字一律来自电脑端，手机不自己估算。

### 读取各代理额度：`agents.usage`（可选）

- **能力判断与兼容**：新版手机桥在 `desktop.about.methods` 中列出 `agents.usage`。老版电脑没有该方法时，手机不调用、电脑页不显示「AI 额度」卡片、会话页不显示额度提示；新版手机桥连着缺少 `agents.usage` 的老版浮屿时自动回退为空清单；老版手机 App 不调用该方法并忽略新事件，双方完全兼容。
- **参数**：无参或可选 `{ refresh?: boolean }`（`refresh: true` 时透传给电脑端 `agents/v1.usage({ refresh: true })` 触发真实刷新；老版电脑端拒绝参数时手机端自动回退为无参重试）。
- **返回**：`{ agents: PhoneAgentUsage[], readAt: number, prefs?: { warnPercent: number, show: "used" | "remaining", hidden?: string[], codexOfficialUsage?: boolean } }`。每项 `PhoneAgentUsage`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `provider` | string | 代理标识（`claude` 归一为 `claudeCode`，`kimi` 归一为 `kimiCode`，`codex`、`antigravity`、`cursor`、`glm`、`workbuddy`、`dsh`、`openrouter`、`newapi`、`sub2api` 与接缝 `extra` 保留合法标识） |
| `updatedAt` | number \| null | 电脑端最近采集时间（毫秒时间戳） |
| `fiveHour` | `{ name, used, resetsAt } \| null` | 短周期窗口已用比例（0–100）与刷新时间（毫秒时间戳或 `null`；如 `gemini5h`、`day`）；跨过 `resetsAt` 的过期窗口自动过滤 |
| `sevenDay` | `{ name, used, resetsAt } \| null` | 每周窗口已用比例（0–100）与刷新时间（如 `gemini7d`）；同样过滤过期窗口 |
| `models?` | `{ name, used, resetsAt }[]` | 可选，按模型分池或计费周期窗口列表（如 `month`、`3p5h`、`3p7d`、`cursorAuto`、`cursorApi`、`mcpMonth`），无数据时省略 |
| `balance?` | `{ available?, wallets?, credits?, creditsLeft? }` | 可选，余额/积分型来源（E113.19.39）：`available?: boolean`、`wallets?: { currency, total, toppedUp?, granted? }[]`、`credits?: { today, sevenDay, total, totalTokens, sessions }`、`creditsLeft?: { remaining?, unlimited, updatedAt }`（WorkBuddy 国内版的可用积分，只带电脑内存里已有的结果，手机请求和 `refresh` 都不会触发查询；`unlimited` 为 `true` 时没有 `remaining`；读不到或开关关着时省略）；无有效余额或积分时省略 |
| `plan?` | string | 可选，套餐名称（如 `Max` / `Plus` / `Pro` / WorkBuddy `free` 等），无值时省略 |
| `stale?` | boolean | 可选，距 `updatedAt` 超过 15 分钟时为 `true`，否则省略 |
| `staleReason?` | string | 可选，仅在 `stale` 为 `true` 时附带原因码（`codexLocalOnly` / `codex` / `hud` / `statusline`），让手机端给出针对性指引 |
| `error?` | string | 可选，可操作的读取错误码（如 `tokenExpired`、`loginRequired`、`rateLimited`、`network`），未安装/未配置类错误（`noCredentials`、`noSessions`、`customEndpoint`）不下发 |

- **无空壳原则**：过滤过期窗口后，既无 `fiveHour`、又无 `sevenDay`、又无 `models`、又无有效 `balance`、又无可操作 `error` 的代理直接省略，不下发空壳。
- **电脑端覆盖范围**：直接读取桌面 `agents/v1.usage(params?)`，涵盖 Claude Code、Codex（遵循桌面 `codexOfficialUsage` 合并本地与 OAuth 用量）、Antigravity、Cursor、GLM、Kimi、WorkBuddy、DeepSeek Harness、OpenRouter、New API、Sub2API 以及通过 `agents.sources/v1` 注册的插件来源；支持 `{ refresh: true }` 强制刷新，并下发电脑端预警阈值、已用/剩余显示口径与桌面隐藏代理偏好。

### 变化通知与额度提醒事件：`agents.usageChanged`、`agents.quotaAlert`（可选）

- **监控策略**：手机桥仅在有手机在线连接或存在内部告警订阅者（供 E113.19.23 推送分类接入 `runtime.onQuotaAlert`）时，结合 `agents.changed`（最短 30 秒节流）与 60 秒轮询拉取 `agents/v1.usage()`；无连接且无订阅者时停止定时器。
- **`agents.usageChanged`**：`{ readAt: number }`，当轮询检测到任意代理的用量窗口变化时推送，手机端自动刷新电脑页与会话页。
- **`agents.quotaAlert`**：`{ provider, level: "low" | "exhausted", window: "fiveHour" | "sevenDay" | "model", windowName?, used, resetsAt, at }`：
  - 达到或超过 **80%** 发一次 `"low"`，达到 **100%** 发一次 `"exhausted"`；
  - 首次启动采集建立基线不重复播报旧状态，同一重置周期内每档最多触发一次；进入下一个重置周期（`resetsAt` 变化超过 60 秒）或回落到 **75%** 以下后重新武装。

### 手机端展示与「因额度用完停下」判断

- **电脑页**：在 `desktop.about.methods` 含 `agents.usage`（或本地存在加密缓存快照）时显示「AI 额度」宽卡（卡片展示精简摘要，下拉刷新会联动强制刷新，离线/冷启动时展示上次加密缓存并标明缓存时间）；点开详情可查看全部窗口、余额明细、WorkBuddy 积分说明、针对性过时指引、真实手动刷新，以及在「显示设置」里按电脑独立勾选与置顶 AI 代理、切换默认/最紧迫排序和已用/剩余口径（持久化在手机本地 `fuyu.usagePrefs.v1`）。
- **会话页头部**：当前会话代理最紧窗口已用比例达到或超过阈值时，头部右侧显示 44 pt 点按热区的提示胶囊（自动跟随已用/剩余口径），点开查看详情并可直接切换百分比口径。
- **失败原因与额度用完停下提示**（E113.19.39 升级）：会话为 `failed` 时，手机优先读取电脑端 `AgentSessionEntry.failureReason`：
  - `"quota"`：明确展示「额度用完，X 点刷新」（无 `resetsAt` 时写「额度用完，等待刷新」；余额类耗尽时写「账户余额已用完」），可点开查看额度详情；
  - `"rateLimit"`：展示「请求太频繁，X 点后再试 / 暂时停下了」，可查看额度详情；
  - `"network"`：展示「网络连接中断，这一轮停下了」，提示检查电脑网络后发消息重试；
  - `"stopped"`：展示「这一轮已手动停止」，提示直接发下一条消息继续；
  - `"other"`：保持普通失败表现，不误报成额度用完。
  - 连着没有 `failureReason` 的老版电脑（或该次失败无法判断原因）时，退回 E113.19.30 的判断：仅当电脑端用量显示该代理有未过期且 `used >= 100` 的窗口、余额已耗尽，或末条报错明确命中额度关键词时才提示额度用完，其余保持普通失败表现。

## 推送分类、按会话静音与正在看会话过滤（E113.19.23）

推送在原有「要审批（`approval`）」之外补齐「等你回复（`attention`，`working -> yourTurn`）」「任务完成（`done`，`working -> done`）」「出错中断（`error`，进入 `failed` 或电脑端 `Runtime.onQuotaAlert` 触发的 `exhausted` 额度用完事件）」共四类，全部沿用同一套端到端加密（`sealPush`）与盲服务器固定文案（`fuyu.push.title` / `fuyu.push.body`），服务器和推送通道看不到会话标题、代理名、正文或真实会话标识。

### 事实来源与同步：`push.register` / `push.setPrefs`

- **唯一事实来源在手机**：每台电脑的四类开关与已静音会话名单持久化在手机本机 `fuyu.push.v1`（按 `desktopId` 分组；2026-12-17 起新装（含从没存过这条记录的老用户）的总开关和保持连接默认开，登记要等用户点过说明卡，数据多可选字段 `version`，详见 [mobile-push.md](mobile-push.md)；四类默认全开，可按电脑分别关闭；每台电脑最多 200 条静音会话）。电脑端只按调用方 `deviceId` 缓存该手机下发的副本在 `devices.json` 对应设备的 `push` 字段内；手机取消推送登记（`push.unregister`）、解除配对（`device.unpair`）或在电脑端吊销（`revoke`）时，电脑端整条删除该设备的 `push` 记录，换手机或重装后无残留。
- **`push.register`**：在原有 `{ platform, token, environment?, language?, kinds? }` 之外新增可选字段：
  - `kinds?`：支持 `["approval", "attention", "done", "error"]`（省略时默认全四类）；
  - `mutedSessions?`：`{ provider: string; sessionId: string }[]`（最多 200 项，校验合法字符集与长度、拒绝路径穿越与控制字符并去重；静音仅抑制 `attention` / `done` / `error` 三类，始终放行会卡住代理的 `approval` 推送，除非用户显式关闭该电脑的「等你批准」总开关）；
  - `prefsVersion?`：新版手机传 `2`，用于区分「用户显式关掉 `attention`」与「老版手机不认识 `attention`」。
- **`push.setPrefs`（可选轻量更新）**：参数 `{ kinds?, mutedSessions?, prefsVersion? }`（至少给一项，只修改当前加密信道所属 `deviceId` 自己的记录，不访问外部推送网关、不重签 grant），用于在会话页切换静音或恢复静音时即时同步给电脑端。
- **零空转额度监听**：手机桥仅在至少有一台已注册推送且开启 `error` 分类的手机时订阅 `Runtime.onQuotaAlert`（仅对 `level: "exhausted"` 推送 E113.19.30 文案的加密通知，80% `low` 不触发中断推送）；无此类设备时自动取消订阅。

### 正在看的会话不重复提醒：`push.presence`

- 参数：`{ foreground: boolean, viewing?: { provider: string; sessionId: string } | null }`。
- `foreground: false`（切后台）时电脑端自动清除该连接的 `viewing`；`foreground: true` 且带具体 `viewing`（正在会话页看某条会话）时，电脑端仅抑制该会话本身（`claude` / `claudeCode` 等别名归一匹配）的锁屏提醒，其余会话仍可正常推送，同时手机前台通知策略仅对非当前会话放行顶部横幅、对当前会话保持静默并自动清理该会话旧通知；`foreground: true` 且不带 `viewing`（或 `viewing: null`，例如首页、审批页或老版手机）时保持原有全局前台抑制。

### 状态合并与防连响

- 同一条会话的状态推送（`attention` / `done` / `error`）先进入 **1.5 秒**发送前合并窗口，短时间内连续变化只保留最新状态发出；若窗口内会话恢复 `working` 或新到同会话审批，直接取消该条待发缓冲。
- 每条会话在电脑端内存中分配不透明随机 `collapseId`（绝不含明文 `provider` 或 `sessionId`）；同一会话在 **15 秒**冷却期内再次推送时复用该 `collapseId` 并将唤醒类型降为 `"update"`（原地静默替换，不连响）。

### 双向兼容

- **新版手机连老版电脑**：老版 `push.register` 白名单忽略未知分类 `"attention"` 与多余字段 `mutedSessions` / `prefsVersion`；老版 `push.presence` 忽略 `viewing`；老版没有 `push.setPrefs` 时返回 `UNKNOWN_METHOD`，手机静默忽略不报错。
- **老版手机连新版电脑**：老版手机注册时未传 `prefsVersion: 2` 且开启 `done` 时，电脑端自动将 `attention` 跟随 `done` 推送；老版手机不传 `viewing` 时保持原全前台抑制行为。

## 手机上的「本次编辑」（E113.19.42，取代 E113.19.32 的 `git.status` / `git.diff`）

电脑端不再有 `git.status` / `git.diff`：手机桥 0.35.0 删掉了全部相关代码，`desktop.about.methods` 里没有这两个方法，手机桥里没有任何调用 `git`、启动进程或按会话目录读文件的实现。旧版（0.30.0 到 0.31.1）曾经提供，因可被仓库内容诱导执行命令或越权读文件，0.32.6 起关闭，现在整体删除，理由和复审见 [方案](../mobile-session-changes-redesign.md)。

手机上的「本次编辑」不新增任何电脑端方法，也不新增数据：只把手机已经通过 `transcript.tail` / `transcript.subscribe` 收到的会话块里 `toolUse.edit`（见上文字段表，内核已做密钥打码并把每段文本截到 2 KiB）按文件归并。

- **范围**：只统计手机已加载的那部分对话；清单页写明这一点，并复用会话页「加载更早的」分页取更早的记录，不在后台翻完整条。默认只算上一次用户发言之后的编辑，可切换为整条已加载的对话。入口只在已加载的对话里有编辑时出现，并受手机端单一开关 `SESSION_EDITS_ENABLED` 控制。
- **归并**：按 `edit.path` 归到文件，失败的工具调用（结果 `isError`）不算；Codex 的 `apply_patch` 一个补丁改多个文件时，内核只给第一个文件的 `path`，手机端按补丁里的文件头（`*** Update File:` / `*** Add File:` / `*** Delete File:` 与 `diff --git`）拆到各自文件名下，`*** Move to:` 记在新路径名下并标「由原路径改名而来」。增减行数从 `oldText` / `newText` 或 `patch` 数出来。
- **上限**：文件最多 200 个、每个文件最多保留 50 次编辑，超出标「还有更多」；路径只当文字显示：不可见、控制和方向覆盖字符显示成可见转义（如 `\u{200B}`）而不是删掉，归并按原始路径，所以只差一个不可见字符的两个文件不会并成一行；过长的名字中间截断；路径不拿去请求或打开任何东西。每条编辑最多留 400 行、整个清单最多留 20,000 行，超出的只计数；手机端单段文本再按 4096 字符兜底。
- **截断**：内核截断时在文本末尾追加 `\n...[truncated]`，手机端据此标「内容较长，已截断」，数行数前先去掉这个标记。
- **不覆盖**：代理用命令行（`sed`、格式化工具、生成代码）间接改的文件不在这里；页面底部写明。
- **双向兼容**：老版手机 App 连新版电脑时，没有 `git.status` 声明，「改动」入口自然不出现；新版手机 App 连任何版本的电脑都能用，只要电脑发来的会话块带 `edit`，没有时入口不出现。

## 代理运行时防休眠、状态标记与唤醒地址准备（E113.19.33）

电脑端复用 `fuyu-kernel` 的 `system::keep_awake`（C243）实现：仅当代理会话处于活跃态（`running` / `waiting` / `approval`）且满足范围策略（默认「有手机连着时」，可在设置 → AI Agent → 防休眠切换为「只要有代理在跑」），且供电满足电池策略（笔记本用电池时默认不阻止，可在设置里开启「用电池时也保持唤醒」）时阻止系统睡眠（默认允许屏幕熄灭）。全程事件驱动，不新增轮询：代理状态由会话扫描同步，手机连接态复用审批在场登记（`@fuyu/mobile-bridge` 的 `approvals/v1 attend`），电源状态在代理忙时随每次会话扫描现读（`agent_status/notices` 每 1–3 秒一次，只剩审批在等时最长 10 秒，经 `report_agent_busy`，AI 代理插件关着时不算忙），不依赖「耳机与充电」提醒开着；`device_events` / `system_context` 读到变化时也会告诉它。浮屿正常退出或进程异常崩溃时，Windows `SetThreadExecutionState` 随线程释放、macOS `IOPMAssertion` 由 `powerd` 随进程回收，不会残留防休眠锁。

### 协议字段与事件

- **握手 `welcome`（可选 `wake`），配对码 `wk` 已停发（2026-12-17 起，安全复审 N-04）**：配对码会被截图和转发，网卡 MAC 可用来长期追踪设备，所以新版手机桥只经加密的 `welcome.wake` 下发，不再写进配对码；手机解码配对码时仍接受老码里的 `wk`。电脑端从非回环、非虚拟局域网 IPv4 网卡提取 `{ mac, broadcast }`（最多 4 项，仅接受合法单播 MAC 与私有网段定向广播 / `255.255.255.255`）。手机端将校验通过的条目持久化到 `PairedDesktop.wake`，重连时优先用 `welcome.wake` 覆盖刷新；安卓端电脑页离线且连着 Wi-Fi / 局域网时提供「尝试叫醒电脑」，经原生模块 `FuyuPush.sendWakePacket` 发送标准 102 字节 UDP 魔术包（`SO_BROADCAST` 至各定向广播与 `255.255.255.255:9`）并退避轮询重连，走蜂窝网络时提示需连同一局域网。iOS 端因发 UDP 广播需要苹果受限权限 `com.apple.developer.networking.multicast`，在向苹果申请批准前不向 `ios.entitlements` 添加该键，并由常量开关 `IOS_WAKE_ON_LAN_MULTICAST_ENTITLED = false` 默认隐藏 iOS 入口（获批配置权限后再打开）。
- **`desktop.about.keepAwakeActive?: boolean`**：新版手机桥从 `system-control/v1.keepAwakeStatus()` 读取当前实际防休眠状态并附在 `desktop.about` 中；老版 `keepAwake` 字段继续表示手机桥自己的手动开关。
- **`desktop.keepAwake`（可选事件）**：载荷 `{ active: boolean, agentActive?: boolean, manualActive?: boolean }`。手机桥订阅 `system-control/v1` 的 `changed` 事件（仅响应 `kind === "keepAwake"`），状态变化时去重推送。手机电脑页在线且 `active === true` 时显示「保持唤醒中」标记；离线时提示「电脑可能睡眠或关机了」并指引去电脑端「设置 › AI Agent › 防休眠」查看。

### 双向兼容

- **新版手机连老版电脑**：老版没有 `wk` / `welcome.wake` 时手机跳过保存；老版没有 `keepAwakeActive` 与 `desktop.keepAwake` 时，手机退回读 `builtin:system` 的 `keepAwake` 或 `desktop.about.keepAwake`，离线提示照常工作。
- **老版手机连新版电脑**：新版配对码不再带 `wk`，老版手机本来就只在握手 `welcome.wake` 到达后才刷新，没有 `wk` 时照常；老版忽略握手中的 `wake`、`desktop.about.keepAwakeActive` 以及未知事件 `desktop.keepAwake`，一切照常。

## 手机上新建会话（E113.19.20）

允许已配对手机在电脑后台无界面启动新的 AI 会话（首版仅支持 Claude Code），详细威胁分析与安全模型见 [mobile-new-session-design.md](../mobile-new-session-design.md)。

### 能力声明与三层把关

- `desktop.about.features` 新增可选标记 `"agents.newSession"`，`methods` 列出 `agents.newSessionOptions`、`agents.newSession` 与 `agents.newSessionLog`。是否真正可用以 `agents.newSessionOptions` 返回 `allowed: true` 且至少有一个目录和一个代理为准。
- **默认全关，三层把关**：
  1. **Rust 内核**（`fuyu-kernel/src/plugin_kernel/mobile_new_session_grants.rs`、`mobile_new_session_log.rs`、`mobile_new_session_paths.rs` 与 `agent_status/control/new_session.rs`）：开关、已允许的手机 `deviceId` 及绑定的配对身份（`devices.json` 公钥 SHA-256 指纹 + `pairedAt`）、已允许的目录清单（128 位随机不透明 `id`、最多 20 个）、已允许代理清单与权限档上限（默认 `default`，仅放行 `default` / `plan`；电脑端可显式调高至 `acceptEdits`，绝不接受 `bypassPermissions` / `auto` / `dontAsk`）均存于内核 `mobile-new-session-grants.json`；每次查选项、查日志和启动前均核对 `devices.json` 仍配对且指纹与 `pairedAt` 一致（不一致或读盘失败一律失败关闭为 `DEVICE_NOT_ALLOWED`），文件损坏、版本不对或数据目录不可用一律按全关处理且不落盘到临时目录；仅 `settings` 窗口可开启或扩大授权（`main` 仅允许关停或撤销，放宽判断与写入在同一把锁内原子完成）。勾选及每次启动前重新 `canonicalize` 路径并核对非根目录/家目录/其他用户家目录/系统目录/`~/Library`/`AppData`/`~/.config`/`~/.kube`/`~/.docker`/浮屿数据目录/代理配置目录/网络路径（Windows 与 macOS 均大小写不敏感比对）、核对未发生符号链接替换、核对已在 `~/.claude.json` 信任。
  2. **桌面控制服务**（`agents.control/v1` 的 `newSessionOptions` / `startSession` / `forgetDevice` / `newSessionLog`）：通过 `mobileGatewayOnly` 仅放行来自 `market` / `dev` / `builtin` 且不在受限宿主的 `@fuyu/mobile-bridge` 宿主，其他调用方（含获 `computer:control` 授权的第三方插件和所有窗口）一律拒绝且不调 Rust。
  3. **手机桥**（`@fuyu/mobile-bridge` 0.37.0+）：严格字段白名单拒绝 `path` / `cwd` 等多余字段、按设备限频（含被拒请求）、要求必填 `clientId`、强制校验审批权限（不能批准改动的手机无法使用 `acceptEdits`）、传配对时确认的 `pairedName`、并在解除配对（`revoke` / `device.unpair`）或带配对码换钥匙重配时通知内核移出名单并停止该设备仍在运行的新建会话。

### RPC 方法

| 方法 | 参数 | 返回 |
|---|---|---|
| `agents.newSessionOptions` | `{}`（不接受多余字段） | `{ allowed: false }`（未开、本机不在名单或无可用目录/代理时，不泄露任何清单）或 `{ allowed: true, dirs: { id, label, path }[], agents: { provider, permissionModes, effortOptions? }[], limits: { minIntervalMs, perTenMinutes, perDay, maxRunning } }`（`path` 仅用于显示，家目录前缀已替换为 `~`） |
| `agents.newSession` | `{ dirId, provider, text, permissionMode?, effort?, clientId }`（`dirId` ≤ 64，`provider` ≤ 32，`text` 非空 ≤ 32 KB 且不含 `\n`/`\t` 以外控制字符，`clientId` 必填 ≤ 64；出现任何额外字段回 `BAD_PARAMS`） | `{ accepted: true, provider, sessionId, pending?: true }` 或 `{ accepted: false, errorCode, message?, retryAfterMs? }` |
| `agents.newSessionLog` | `{ limit?: number }`（1–50） | `{ entries }`，仅当总开关开启且当前手机配对身份在授权名单中时返回该手机自己的精简记录（`at`、`dirLabel`、折叠 `~` 后的 `dirPath`、`provider`、`permissionMode`、`accepted`、`pending`、`errorCode?`，不含电脑绝对路径、正文、哈希或内部 ID）；关闭或取消勾选后返回空数组 |

### 错误码、限流与留痕

- 错误码：`NEW_SESSION_NOT_ALLOWED`、`DEVICE_NOT_ALLOWED`、`DIR_NOT_ALLOWED`、`DIR_CHANGED`、`DIR_GONE`、`DIR_NOT_TRUSTED`、`AGENT_NOT_ALLOWED`、`AGENT_NOT_INSTALLED`、`PERMISSION_MODE_NOT_ALLOWED`、`BAD_TEXT`、`BAD_PARAMS`、`RATE_LIMITED`、`TOO_MANY_RUNNING`、`SPAWN_FAILED`、`DESKTOP_TOO_OLD`、`PERMISSION_DENIED`。
- 限流与并发：单台手机两次新建间隔 ≥ 30 秒、10 分钟最多 3 次、24 小时最多 20 次；被拒请求按设备每分钟最多 10 次且同类拒绝每分钟最多落盘 1 条；整台电脑同时运行的手机新建进程最多 2 个；24 小时内同一 `(deviceId, clientId)` 持久化幂等去重；限流计数与幂等表独立持久化于 `mobile-new-sessions.json`，不受被拒请求刷屏或清空审计影响（文件损坏时重启保守冷却 30 秒）。
- 进程与留痕：内核在锁内完成校验与限流占位后释放授权锁再启动并等待会话出现（避免阻塞关停/解绑），仅从绝对 `PATH` 项找 `claude` 并 `canonicalize` 后按固定常量参数表起 `claude -p --session-id <uuid-v4> --output-format stream-json --verbose --include-partial-messages --permission-mode <mode>`，首句走标准输入写入后关闭管道，不进命令行与环境变量；Windows 只认 `claude.exe` 不认 `.cmd`/`.bat`；Unix 独立进程组（`process_group(0)`）以便 `control.interrupt`、取消勾选、解绑和关停选项整组结束；每次新建在岛上用内核清洗截断后的设备名弹非抢焦点提醒并写入成功/失败分桶的 `mobile-new-sessions.json`（成功 200 条、失败 100 条，不存正文）。
- 手机端：单页表单仅从电脑清单选目录（无路径输入），提交前始终强制系统生物/锁屏认证（不受审批设置开关影响），断线禁用且**永不进入离线待发队列**；入口受 `NEW_SESSION_ENABLED` 开关常量门控（待独立安全审查通过后开启）。

### 双向兼容

- **新版手机连老版电脑**：老版 `desktop.about.features` 不含 `"agents.newSession"` 且无新方法，手机端入口隐藏、操作记录页静默跳过 `agents.newSessionLog`。
- **新版手机桥连老版浮屿**：桌面 `agents.control/v1` 缺少 `startSession` 时，`agents.newSessionOptions` 回 `{ allowed: false }`，`agents.newSession` 回 `{ accepted: false, errorCode: "DESKTOP_TOO_OLD" }`。
- **老版手机连新版电脑**：老版不调新方法，一切照常。

## 锁屏与灵动岛实时进度（E113.19.29）

详细架构见 [mobile-live-activity-design.md](../mobile-live-activity-design.md)。一台电脑同一时间最多一条实时活动；内容沿用与推送相同的密钥派生但与普通推送做 AAD 域分离（`sealLivePush`，AAD `fuyu-live/1|<desktopId>|<deviceId>`），服务器与推送通道只看到密文信封与固定本地化键，不接触电脑名、代理名或会话标题。

### 协议与中继扩展

- **`agents.sessions`（可选字段 `activityKind`）与内核 `activity` 订阅**：电脑端内核仅在 `light === "working"` 时将当前工具名归类为枚举 `"reading" | "editing" | "running" | "searching" | "thinking"`（其余省略，手机端回退 `"working"` /「处理中」），不透传工具名和参数。工具类别变化仅在有手机订阅实时进度（`agents/v1` 的 `activity` 事件经 `agents.watch` 传 `activity: true`）时触发且按会话至少去抖 5 秒，无人订阅时零额外事件。
- **`push.register` / `push.setPrefs`（可选字段 `live`）**：`live?: { enabled: boolean; level?: "basic" | "title"; supported?: boolean }`。完整 `push.register` 未传 `live` 时不沿用旧值；默认仅一级（`level: "basic"`，不含会话标题）；选 `level: "title"` 时电脑端和手机本地启动路径共用 `redactPushText` 先经密钥打码再截断至 24 字。`supported` 由手机原生能力 `readLiveSupport().supported` 动态上报。
- **`push.liveOrder`（新增方法）**：无参数，返回 `{ boot: string, seq: number }`。`boot` 是手机桥本次启动生成的随机标识，`seq` 从 1 起单调递增，与远程实时进度推送共用同一个计数器；手机本地更新实时进度前先取一个并随载荷带上（`boot` 与 `seq` 要同时出现才算有序），安卓按（电脑，会话）记水位，`boot` 变化即重置。老电脑回 `UNKNOWN_METHOD` 时手机退回按 `ts` 判断。远程载荷同样带 `boot`。手机桥只把「连着且手机 App 在前台」当作本地通道，手机转后台或断开时对最新状态补发一次远程更新（仍受同会话 5 分钟节流）。
- **`push.liveToken`（新增方法）**：参数 `{ activityId, token, environment?, frequentPushes? }`。手机前台本地启动 iOS Live Activity 后上报更新令牌，电脑向中继 `/v1/push/grant` 申请用途隔离的 `purpose: "la"` 授权码（普通推送授权与实时活动授权互不串用，混用回 403 `GRANT_PURPOSE_MISMATCH`）；活动结束、切换网关或关闭开关时吊销并清除旧授权。
- **中继 `/v1/wake`**：
  - iOS：`kind: "la-update" | "la-end"`，带入签名保护的 `live: { event, timestamp, staleDate?, dismissalDate?, relevanceScore?, priority?, alert? }`，由中继拼装 APNs `apns-push-type: liveactivity`、`apns-topic: <bundle>.push-type.liveactivity`、`content-state: { e: envelope }`，不带 `apns-collapse-id`；普通更新与等你状态不带重复响铃的 `alert`；APNs 普通授权传 `kind: "live"` 直接返回 400。
  - Android：沿用现有 FCM 纯数据消息，支持 `kind: "live"`（高优先级），密文载荷含 `kind: "live"`、单调序号 `seq` 与状态枚举，由原生 `Notices.kt` 按 `seq`（兜底 `ts`）丢弃乱序旧包，在 `fuyu.live` 渠道静默渲染进行中进度通知（10 分钟无更新自动超时撤掉，关闭开关或会话结束立即撤掉，Android 16 起申请提升显示，用户划掉后同轮不重复弹）。
  - 自托管 webhook 收到 `la-update / la-end / live` 时仅在显式带 `live.alert` 时附带文案，不误当普通告警。
- **中继配置提示**：实时进度桶与审批/告警桶各自按 `maxPushPerDevicePerWindow` 计窗口额度，同一授权的总吞吐是两者之和；FCM 实时进度不受每日上限约束，只受 `FUYU_PUSH_MAX_LIVE_PER_DEVICE_PER_HOUR` 约束，设为 0 即不限量；撞到小时上限时 429 的 `retryAfter` 仍是窗口秒数，手机桥靠指数退避兜底。
- **额度隔离、节流与优先级**：中继对实时进度（`la-update`、`la-end`、`live`）使用完全独立的限流桶（不消耗审批/告警的每日和每分钟额度）；手机桥中实时进度走独立异步队列，普通审批始终优先且不等待实时进度。手机已连着电脑时走加密本地通道更新、不发远程推送；断开时同一会话远程更新最多每 5 分钟一条（`done` / `error` 立即结束）；收到中继 429 时按 `Retry-After` 指数退避，退避期间审批推送照常发送。常规更新 `priority: 5`，等你 / 出错 / 完成用 `priority: 10`（每小时每设备最多 6 条高优，超限降级为 5）。

### 双向兼容

- **新版手机连老版电脑**：老版忽略 `push.register` 中的 `live` 字段，`push.liveToken` 回 `UNKNOWN_METHOD` 手机静默忽略；`agents.sessions` 缺 `activityKind` 时手机回退「处理中」。
- **新版手机桥连老版中继**：老版中继对 `purpose: "la"` 或 `kind: "la-update" | "live"` 回 400 时，手机桥返回 `RELAY_TOO_OLD` / 标记 `liveRelayUnsupported` 并停发，不影响原有普通推送。
- **老版手机连新版电脑**：老版不传 `live`，电脑端不发实时活动推送；老版忽略 `agents.sessions` 中的 `activityKind`。

## 类型

手机和手机桥共用的类型在 `packages/mobile-client/src/protocol.d.mts`（从 `mobile-client` 的入口导出），桌面那份由 Rust 生成（`packages/plugin-services/src/generated/rust.d.mts`）。
