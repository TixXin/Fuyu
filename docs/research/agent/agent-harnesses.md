# 接入更多 AI 代理：Antigravity、WorkBuddy、DeepSeek Harness、opencode

> 2026-12-23 WorkBuddy 的可用积分重新查过（#2460）：除了拿令牌，还有一条不碰令牌的本机通道。下面「套餐与剩余额度」里「剩余额度只有联网接口」「不画圆环」的结论以 [workbuddy-credits-balance.md](workbuddy-credits-balance.md) 为准，接不接等用户定。

> 2026-11-17 追加五家代理（Grok CLI、Factory Droid、Kimi Code、DeepSeek Harness、TRAE / TRAE CN）岛上审批全网调研与开源项目横向对比（issue #737），见文末「五家代理岛上审批复查与开源项目横向对比」一节。

> 2026-11-15 追加豆包（issue #312，任务 B29），见下面「豆包」一节，结论在那一节开头。其他国内编程代理（Qoder、CodeBuddy Code、Qwen Code、ZCode、Kimi Code 等）见 [china-coding-agents.md](china-coding-agents.md)。

> 2026-11-14 追加 opencode（issue #349，任务 B30），见下面「opencode」一节，结论在那一节开头。

> 日期：2026-11-13。问题：Agent 页的会话列表能不能接入 Antigravity、WorkBuddy、DeepSeek Harness，本地和 SSH 都行不行，用量环能不能扩到这三家（issue #155）。范围：三家的官方文档、GitHub 仓库和 issue、社区文章；Atoll（macOS 刘海岛）读 Antigravity 额度的源码；本机 `~/.workbuddy`（WorkBuddy 5.3.8 留下的 17 个会话文件）。本机没装 Antigravity 和 DeepSeek Harness，zcm6 上三家都没装，所以只有 WorkBuddy 5.3.8 的会话格式是看过真实文件的，其余按文档。相关任务：B23（B23.1 本文，B23.2 WorkBuddy，B23.3 Antigravity）。

## 结论

| | 本地会话列表 | 「等你」 | SSH | 用量环 | 从岛上应答审批 |
|---|---|---|---|---|---|
| WorkBuddy（国内版） | 能，格式和 Claude Code 很像 | 能，钩子有 `PermissionRequest` 和 `Notification` | 不适用，只有桌面版 | 没有接口，只有每条记录消耗的积分 | 社区实测能在钩子里阻塞应答 |
| Antigravity | 能，`brain/<id>/.system_generated/logs/transcript.jsonl`；格式未核实 | 不能：钩子没有等待或审批事件 | CLI 能跑 Linux，但要 glibc ≥ 2.28（未核实），zcm6 跑不了 | 能读 5 小时和每周额度，但靠不公开的本地 RPC | `PreToolUse` 能返回 `allow` / `deny` / `ask` |
| DeepSeek Harness | 会话是 zstd 压缩的 JSONL，要解压 | 不能：钩子桥不支持 `PermissionRequest` / `Notification` | 是 Node 程序，能跑服务器 | 只有账户余额，不是额度窗口 | 钩子桥的 `PreToolUse` 只认 deny / ask |

建议（用户 2026-11-13 定）：

- **这一轮内置 WorkBuddy 国内版（B23.2）和 Antigravity（B23.3）**，做到会话列表、标题、亮灯和品牌图标。WorkBuddy 能做到三态；Antigravity 只有运行中 / 完成两态。
- WorkBuddy 国际版（`~/.workbuddy-ai`）是另一个产品，钩子写进去没人实测成功过，会话格式也没找到，这一轮不做。
- DeepSeek Harness 是开发者预览版，会话要解压、钩子缺等待事件，这一轮只记录，等它稳定或有人在用时再定是内置还是写插件。2026-11-13 追加（B24）：参考 flyl1u/fly-island 的接法内置了，不解压会话、不用钩子，读 DSH 自己写的投影检查点（`storages/session_projcache/sessions/<id>.json`，普通 JSON），能做到三态（等你来自 `userQuestions` 里打开的提问），见 [agent-status-hooks.md](../../features/agent-status-hooks.md#deepseek-harness)。
- SSH、用量环、从岛上应答审批这一轮都不做，做法记在下面，以后照着做。

## 详细

### WorkBuddy

**两个产品**：`~/.workbuddy` 是国内版 WorkBuddy，`~/.workbuddy-ai` 是国际版 WorkBuddy AI，不是同一个产品的新旧两代 [6]（未核实，来自 issue 讨论）。国内版最新正式版 5.9.3（2026-10-27），灰度 5.11.0（2026-11-03）[8]。没有 Linux 官方下载入口，社区找到了腾讯 CDN 上的 deb / rpm（5.6.2）[9]，没有服务器或无头版本，所以 SSH 不适用。

**会话文件**（国内版，本机 5.3.8 实测）：

- `~/.workbuddy/projects/<编码后的 cwd>/<sessionId>.jsonl`，一行一条记录，每条都带 `sessionId`、`cwd`、`timestamp`（毫秒）。
- 记录类型：`message`（`role` 是 `user` / `assistant`，`status` 是 `completed` / `incomplete`，内容是 `input_text` / `output_text`）、`function_call` / `function_call_result`（`name`、`callId`）、`reasoning`、`file-history-snapshot`、`ai-title`（`aiTitle` 就是标题）。
- 模型在 `providerData.requestModelName`（如 `Kimi-K3`、`Hy3`）。
- `~/.workbuddy/sessions/<pid>.json` 是活动进程登记：`pid`、`sessionId`、`cwd`、`lastHeartbeat`、`version`，和 Claude Code 的 `~/.claude/sessions` 一样，能判断会话是否已退出，也可用于跳转时追踪会话进程链（A15 补齐 `~/.workbuddy/sessions`、`~/.workbuddy-ai/sessions` 与 `$WORKBUDDY_CONFIG_DIR/sessions`，并将 `workbuddy` / `workbuddy ai` / `workbuddyai` 纳入多窗口评分与隐藏主窗口兜底恢复）。
- 判断状态：最后一条是 `function_call` 或没有结果的工具调用时算运行中；最后一条是 `assistant` 的 `completed` 消息时算这一轮结束。

国际版有 `sessions/` 目录，没见到 `projects/`，格式没找到 [6]。

**钩子**：官方文档和实测不一致。

- 官方文档 [5] 写的是 `~/.codebuddy/settings.json` 和工作区的 `.codebuddy/settings.json`，格式和 Claude Code 相同；事件有 `SessionStart`、`SessionEnd`、`PreToolUse`、`PostToolUse`、`UserPromptSubmit`、`Stop`、`PreCompact`；公共字段 `session_id`、`transcript_path`、`cwd`、`hook_event_name`。
- 社区实测 [7]：写在 `~/.workbuddy/settings.json` 的 `hooks` 下才会触发，改完要完全退出 WorkBuddy 再启动。实测触发的还有 `PermissionRequest`（dontAsk 模式下不触发）和 `Notification`（见过 `idle_prompt`），能在钩子里阻塞，等用户点允许或拒绝再回传。
- `Stop` 的输入没有 `session_id` [7][10]。对我们影响不大：完成状态从会话文件读，钩子只用来亮「等你」。

**用量**：没有接口。每条记录的 `providerData.rawUsage.credit` 是单次消耗的积分，剩余额度要用户自己填 [11]。用量环不做。

**套餐与剩余额度**（2026-11-25 追加，B75，#853；本机 WorkBuddy AI 桌面版实测，国内版按同一份代码推断，未实测）：

- **套餐类型有本地明文**：`<配置目录>/storage/skeleton/account-snapshot.json`，结构 `{"primary": {"version": 1, "uid", "nickname", "type": "personal" | "enterprise" | "ioa", "editionType", "isPro", "isAdmin", "savedAt"}}`，不含凭据。WorkBuddy 自己只认 4 KB 以内、`savedAt` 30 天内的快照。`editionType` 在客户端里的取值是 `free`（体验版，旧数据可能是 `experience`）、`pro_trial`、`pro`、`youth`、`advanced`、`flagship`、`buddyonevip`、`ultimate`、`exclusive`；本机体验版账号是 `free`、`isPro: false`。
- **剩余额度只有联网接口**：个人账号 `POST /billing/meter/get-user-resource-summary`（返回 `Packages[]` 的 `PackageCode`、`CycleTotalCapacity`、`CycleRemainCapacity`、`CycleUsedCapacity`，以及 `SubscriptionPackageCode`、`SubscriptionPackageName`、`IsPaidUser`；客户端把各包相加得「剩余 / 总额」），明细在 `get-user-resource-paid-packages` / `get-user-resource-free-packages`；企业账号 `POST /v2/billing/meter/get-enterprise-user-usage`（`limit_num`、`used_num`，`-1` 为不限）。结果只在内存里，磁盘上没有缓存（搜过配置目录全部 JSON、`workbuddy.db` 与 `local_storage/`）。本地 `workbuddy.db` 的 `session_usage.credit_json` 只记每个会话消耗的积分；`wb-product-config.json` 里的 `credits: "x1.33"` 是模型倍率，不是余额。
- **请求要登录令牌**：`Authorization: Bearer <token>`，令牌由 WorkBuddy 自己的凭据保护加密存放（配置目录的 `keyblob` 加一把对称密钥，旧版用 Electron `safeStorage`），并被它的文件保护列为受保护路径。浮屿不破解别家刻意加密的凭据，所以只显示套餐名和本地已用积分，不画剩余额度圆环；剩余额度请用户在 WorkBuddy「账户 → 积分」里看。WorkBuddy 以后把额度写进本地文件或开放本地接口时再接圆环。

### Antigravity

**三个产品**：App、IDE、CLI（替代了 Gemini CLI）。数据目录分别是 `~/.gemini/antigravity`、`~/.gemini/antigravity-ide`、`~/.gemini/antigravity-cli` [1]。

**钩子** [1]：

- 位置：全局 `~/.gemini/config/hooks.json`，工作区 `.agents/hooks.json`，三个产品都读。
- 格式：`{"<钩子名>": {"enabled": true, "<事件>": [...]}}`。`PreToolUse` / `PostToolUse` 的元素是 `{"matcher": "<工具正则>", "hooks": [{"type": "command", "command": "...", "timeout": 30}]}`，其余事件直接写 handler 列表。超时单位是秒，默认 30。
- 事件只有 6 个：`SessionStart`、`PreToolUse`、`PostToolUse`、`PreInvocation`（每次调模型之前，可以当「这一轮开始」）、`PostInvocation`、`Stop`（带 `terminationReason`，后台任务还在跑时 `fullyIdle` 为 false）。
- **没有** `Notification` 或 `PermissionRequest`，所以看不出它在等用户确认，「等你」做不了。
- 输入（camelCase）：`conversationId`、`workspacePaths[]`、`transcriptPath`、`artifactDirectoryPath`、`modelName`、`lastUserInput`。属于哪个产品要从 `transcriptPath` 反推。2026-11-13 用 `agy` CLI 1.5.8 实测：输入里其实有 `cwd`（Windows 反斜杠路径），还有 `hookEventName`；`workspacePaths` 是 `C:/...` 正斜杠写法；PreInvocation 多 `invocationNum`，Stop 多 `fullyIdle`、`terminationReason`、`error`。
- `PreToolUse` 能在 stdout 返回 `decision`（`allow`、`deny`、`ask` 等），所以以后可以做成从岛上应答审批：钩子阻塞，等岛上点了再回答。

**会话文件**：

- 记录在 `<数据目录>/brain/<conversationId>/.system_generated/logs/transcript.jsonl` [1]；CLI 1.5.8 实测文件名是 `transcript_full.jsonl`。每行的格式没找到文档，B23.3 要做成读不懂的记录就跳过。
- 标题：2026-11-17 在 macOS 桌面版和 CLI 核实，主会话都在各自数据目录的 `annotations/<id>.pbtxt` 里实时写入 `title:"..."`（手动改名和自动生成的标题同步更新，归档时带 `archived:true`），`conversation_summaries.db` 的 `title` 与之一致；子代理会话（`parent_conversation_id` 非空）没有标题，且 `transcript.jsonl` 第 0 步固定是 `SYSTEM_MESSAGE`（主会话第 0 步是带 `<USER_REQUEST>` 的 `USER_INPUT`）。钩子的 `lastUserInput` 只给最新一轮输入，多轮回复「继续」时会被覆盖，所以标题应优先读 `annotations/<id>.pbtxt`，还没生成时退回 transcript 首条 `USER_INPUT`。

**用量**：`/usage` 按模型组（Gemini、第三方模型）给出 5 小时和每周两个窗口，显示剩余量 [2]，和现在的用量环正好对得上。Atoll 的做法 [14]：

1. 找命令行里含 `language_server` 的 Antigravity 进程，从参数取 `--csrf_token` 和端口；桌面版端口是 0，要查进程实际在听哪个端口。
2. `POST http(s)://127.0.0.1:<端口>/exa.language_server_pb.LanguageServerService/RetrieveUserQuotaSummary`（失败再试 `GetUserStatus`），请求头带 `x-codeium-csrf-token`，返回 `groups[].buckets[]`，每个桶有 `bucketId`（`gemini-5h`、`gemini-weekly`、`3p-5h`、`3p-weekly`）、`remainingFraction`、`resetTime`。
3. 岛没开时用凭据里的 token 调 `cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary`。

这些都是内部接口，随版本可能失效。2026-11-17（B25，#170）在 macOS 真机（Antigravity 2.32.2）核实并落地：`language_server` 同时监听本地 HTTP 与 HTTPS 环回端口，明文 HTTP 端口可直接响应 `RetrieveUserQuotaSummary`（`gemini-5h`、`gemini-weekly`、`3p-5h`、`3p-weekly`）与 `GetUserStatus`（套餐名如 `Pro`）；未运行时只读 `~/.gemini/jetski-standalone-oauth-token` 或 `~/.gemini/oauth_creds.json` 调 `daily-cloudcode-pa.googleapis.com`（`retrieveUserQuotaSummary` 只回 `3p-*` 时补调 `fetchAvailableModels` 取 Gemini 5 小时配额），接口变更时提示「接口失效」而不显示 `0%`。2026-12-23 在同一台 Mac 上核实（`agy` 1.6.4）：`jetski-standalone-oauth-token` 已经没有了，`oauth_creds.json` 是旧 Gemini CLI 留下的、早就过期，`agy` 的登录在 `~/.gemini/antigravity-cli/antigravity-oauth-token`（`token.access_token`、`token.expiry`，有效 1 小时，`agy` 运行时自己续）；`agy usage --output-format json` 给出同样四个窗口（`command.data.groups[].buckets[]` 的 `id`、`remaining_fraction`、`reset_time`），不建会话、token 用量为 0。

**Linux**：CLI 用 `install.sh` 装到 `~/.local/bin/agy` [3]。官方只给 App 和 IDE 写了 Linux 要求（glibc ≥ 2.28）[4]，社区说 CLI 也要 2.28，另有说法是 2.17 也行，互相矛盾（未核实）。zcm6 是 CentOS 7、glibc 2.17，大概率跑不了。

### DeepSeek Harness（dsh）

- 仓库 `deepseek-ai/deepseek-harness`，MIT，2026-08-13 建，开发者预览版，最新 tag `dsh-v0.2.2-rc.3`（2026-11-13）[15]。`npx @deepseek-ai/dsh web` 在 `127.0.0.1:3080` 起 Web UI；另有 Electron 桌面版。Node 能跑的地方都能跑，所以能上服务器。
- 数据在 `$DSH_HOME`（默认 `~/.dsh`）。会话在 `sessions/--<规范化的 cwd>--/<编码后的 id>/session.v3.jsonl.zstd`，默认是带校验的 zstd 帧拼接，不能按行直接读，写的时候有 `session.lock` [15]。
- 钩子桥 `@deepseek-ai/dsh-hooks-claude-code` 在 `cordis.yml` 里挂载，读一份 Claude Code 格式的钩子配置，支持 `SessionStart`、`UserPromptSubmit`、`PreToolUse`（只认 deny / ask）、`PostToolUse`、`Stop`、`SubagentStart`、`SubagentStop`；`transcript_path` 恒为空；不支持 `PermissionRequest`、`Notification`、`SessionEnd` [15]。
- 审批：内部服务，结果有 `allowed-once` / `rejected` / `cancelled` / `unavailable`，会话日志里有 `approval/asked` / `approval/decided` 事件 [15]。所以以后「等你」可以从解压后的会话日志读出来。
- 本地 HTTP API `POST /api/<namespace>/<method>`，要认证 [15]。社区文章提到的 `dshctl` 在仓库里没找到。
- 用量：DeepSeek API 按量付费，只有余额 `GET https://api.deepseek.com/user/balance`（`balance_infos[].total_balance`）[16]，不是额度窗口，放不进用量环。

最省事的接法是写一个现成的钩子脚本：用钩子桥的 `SessionStart` / `UserPromptSubmit` / `Stop` 调本地 API `PUT /v1/agent-status/{source}` 上报（见 [agent-status-hooks.md](../../features/agent-status-hooks.md)「其他工具」），能做到运行中 / 完成两态和会话名，不用改岛的代码。要做到会话列表和「等你」，就要内置：解压 zstd（要加依赖）、读 `approval/asked`。

### SSH（以后做）

现在的远程读取（`remote_fetch.rs`）是一条长连接加一段 `sh` 脚本，把远端会话文件的头尾拉回 `remote-sessions/<主机>/`，按家目录的结构摆好，再交给本地扫描读。新工具只要会话文件是纯文本，就只需要在脚本要拉的目录里加上它的目录；远端钩子照现有做法把输入写成文件，放进 `~/.fuyu/agent-notifications/`。

- WorkBuddy：没有服务器版，不做。
- Antigravity CLI：加 `~/.gemini/antigravity-cli/brain/`；钩子写进远端的 `~/.gemini/config/hooks.json`。前提是服务器的 glibc ≥ 2.28。
- DeepSeek Harness：会话是 zstd，远端脚本只用 `head` / `tail` 拉不了，要远端有 `zstd` 解压后再拉，或者整个文件拉回来在本地解压。

## opencode（2026-11-14 追加）

> 日期：2026-11-14。问题：岛能不能接入 opencode（issue #349），会话列表、三态、等你、审批、回复标记、用量、SSH、跳转各能做到哪一步。范围：opencode 仓库 `anomalyco/opencode`（原 `sst/opencode`，226k star，查询日期 2026-11-14）的 `main`（提交 `d432a06`，即 v2.3.0，2026-11-13 发布）和 v1.19.5 标签（2026-10-28 发布）的源码与 `CHANGELOG.md`，仓库里的自述文档 `packages/core/src/plugin/skill/opencode.md`；cc-connect 的 README。本机没装 opencode，下面全部**按文档和源码，未实测**。相关任务：B30。

### 结论

opencode 现在有两条线同时在发：**2.x**（2.0 在 2026-10 初发布，最新 v2.3.0）和仍在维护的 **1.x**（最新 v1.19.5）。两条线的会话都在同一个 sqlite 文件 `~/.local/share/opencode/opencode.db` 里，但表不同；2.x 启动时把 1.x 的会话导进新表（导入后旧表删不删未核实）。2.x 改成了「后台服务 + 客户端」：TUI、桌面版、`opencode serve`、VS Code 扩展都连同一个后台服务，服务把地址、pid 和密码写在 `~/.local/state/opencode/service.json`。

推荐做法（分两步，和 B31 之后的代理列表对齐）：

1. **会话列表和三态：读 sqlite**（2.x 读 `session_v2`，1.x 读 `session` / `message`），只读打开，不装任何东西，TUI、桌面版、serve、IDE 的会话都在里面。2.x 的会话表直接有 `time_busy`、`time_idle`、`idle_outcome`（`succeeded` / `failed` / `interrupted`），三态不用自己猜。代价是岛要加一个 sqlite 依赖（Rust 侧现在没有，推荐 `rusqlite` 的 `bundled` 特性）。
2. **等你和在岛上审批：2.x 直接调后台服务的 HTTP 接口**，不写插件：从 `service.json` 取地址和密码（Basic 认证），`GET /api/permission/request` 列出所有待批的请求，`POST /api/session/:sessionID/permission/:requestID/reply` 回 `once` / `always` / `reject`；想要实时就订阅 `GET /api/event` 的 SSE（`permission.asked`、`permission.replied`、`session.execution.*`）。TUI 里照样弹框，谁先回谁算。1.x 没有这个服务，要等你只能装一个 1.x 插件（`permission.ask` 钩子 + `event` 钩子写事件文件），建议先不做 1.x 的等你和审批。

岛屿插件（写事件文件）这条路能做，但 2.x 和 1.x 的插件接口互不兼容（官方说 2.x 唯一有意的破坏性改动就是服务端 API 和插件 API），要写两份，2.x 的插件还要按 Effect 4 的约定打包；而它能拿到的东西 2.x 的 HTTP 接口都有。所以不推荐作为主路线，只在要支持 1.x 的「等你」时再写。

| 功能 | 预计能做到 | 说明 |
|---|---|---|
| 会话列表、标题、模型、目录 | ✓ | 2.x：`session_v2.title`、`model`（JSON，`providerID` / `id` / `variant`）、`directory`、`time_updated`；1.x：`session` 表同名字段。子代理会话有 `parent_id`，列表里应过滤或挂到父会话下 |
| 最近提问和回复 | ✓ | 2.x：`session_message` 按 `seq` 取最后的 `user` / `text` 类消息，`data` 是 JSON；1.x：`message` / `part` 两表 |
| 运行中 / 完成 / 出错 | ✓ 2.x，◐ 1.x | 2.x：`time_busy > coalesce(time_idle, 0)` 为运行中，否则按 `idle_outcome` 分完成 / 出错 / 中断。1.x：运行状态只在内存里，只能从最后一条 assistant 消息有没有 `time.completed`、`error` 推断 |
| 判断会话已退出 | ◐ | 2.x 会话属于后台服务而不是 TUI，服务退出时正在跑的会话记为 `interrupted` 原因 `shutdown`，但这种情况**不写** `time_idle`，会一直像在运行；要用 `service.json` 的 pid 判断服务还在不在。1.x 没有进程登记，只能靠超时 |
| 「等你」 | ✓ 2.x（服务在跑时），✗ 1.x | 见上面第 2 步。不开服务的 `--standalone` TUI 用的是私有服务，不写 `service.json`，看不到 |
| 在岛上审批 | ✓ 2.x，✗ 1.x 先不做 | 2.x 用 HTTP 回复，不用挂起钩子；1.x 的 `permission.ask` 钩子能把 `output.status` 改成 `allow` / `deny`，要写插件 |
| 在岛上回答提问 | ◐ 1.x（2026-12-01，B100.7） | 1.x 的 `question` 工具在 TUI、桌面版默认开着，插件能收到 `question.asked`、用 `POST /question/{requestID}/reply` 回答（v1.19.6 源码），已接；2.x（`dev` 分支）把提问换成了 `form` 接口（`GET /api/form`），还没发版定型，没接 |
| 回复标记 | ✓ | 全局提示词文件 `~/.config/opencode/AGENTS.md`（`XDG_CONFIG_HOME` 优先），改完不用重启 |
| 用量环 | ◐ | 只有用 OpenCode Go 订阅时才有额度窗口：`GET /api/experimental/usage/limits` 返回 `rolling` / `weekly` / `monthly` 三个窗口的 `percent` 和 `resetsAt`，和用量环对得上；用自己的 API key 时只有每个会话的 token 和花费（`session_v2.cost`、`tokens_*`），没有额度 |
| SSH 远程 | ◐ | CLI 有 linux-x64 / arm64 和 musl 版。会话在 sqlite 里，现在的 `head` / `tail` 拉取脚本拉不了，要整个 `opencode.db`（连同 `-wal`）拉回来再读，或者远端有 `sqlite3` 时在远端查好再拉；远端服务的 HTTP 接口要转发端口才能用。glibc 要求未核实 |
| 点会话跳过去 | ◐ | 进程名 `opencode`（Windows `opencode.exe`），但 2.x 的会话由后台服务跑，服务进程不是用户看的窗口，要找连着它的 TUI 终端；桌面版是 Electron 应用「OpenCode」，注册了 `opencode://` 协议，但没找到打开指定会话的链接（只见到 `opencode://open`）；VS Code 扩展只有「打开终端」的命令 |
| cc-connect | ✓ 按 README | cc-connect 的 README 列出支持 OpenCode，配置细节未核实 |

做不到或这一轮不做的：1.x 的「等你」和审批（要写 1.x 插件；2026-11-15 B34 已做，见下面「1.x 插件（B34 核实）」）；`--standalone` TUI 的等你和审批；跳到具体会话；用自己 API key 时的用量环；不转发端口时的远程等你和审批。

### 形态

- **CLI / TUI**：`opencode`，Bun 编译的单个可执行文件，装法有安装脚本、npm、Homebrew 等 [17]。2.x 的 TUI 是客户端，连本机后台服务；`opencode --standalone` 起一个只给自己用的私有服务 [18]。
- **后台服务**：2.x 新增，`opencode service status` / `restart` 管理，会话、配置、插件、权限、工具执行都在服务里 [18]。登记文件 `service.json`（正式渠道；其他渠道是 `service-<渠道>.json`），在 `$XDG_STATE_HOME/opencode/`，默认 `~/.local/state/opencode/`，内容 `{id, version, url, pid, password}`，权限 0600；默认端口 49374（0xC0DE），Windows 上是 28894 [19]。`opencode serve` 和桌面版自带的 CLI 也走这个服务。
- **桌面版**：Electron，产品名 OpenCode，用自带的 CLI 启动或复用同一个后台服务 [20]。
- **VS Code 扩展**：`sdks/vscode`，在编辑器里开终端跑 TUI [21]。
- **结论**：2.x 的几种形态共用一个服务、一个数据库、一份配置；会话来自哪种形态在库里分不出来（未核实，没找到相关字段）。

### 数据位置

所有平台都按 XDG 目录，Windows 也是 `%USERPROFILE%\.local\share\opencode`，不用 `%APPDATA%` [22]：

| | 默认位置 | 说明 |
|---|---|---|
| 数据 | `~/.local/share/opencode/`（`XDG_DATA_HOME`） | `opencode.db`；`log/opencode.log` |
| 配置 | `~/.config/opencode/`（`XDG_CONFIG_HOME`） | `opencode.json(c)`、`cli.json`、`AGENTS.md`、`plugin(s)/` |
| 状态 | `~/.local/state/opencode/`（`XDG_STATE_HOME`） | `service.json` |

数据库文件名：环境变量 `OPENCODE_DB` 优先；正式渠道（latest / beta / prod，2.x 还有 dev / next）是 `opencode.db`，其他渠道是 `opencode-<渠道>.db` [23]。1.x 早期把会话存成 JSON（`storage/session/info/*.json`、`storage/session/message/<会话>/*.json`、`storage/session/part/...`），后来的版本启动时把它们迁进 sqlite [24]；现在两条线都不再写 JSON。

### 会话表

**2.x**（表 `session_v2`）[25]：

- `id`、`project_id`、`parent_id`（子代理会话）、`directory`（Windows 上存成正斜杠）、`title`、`version`、`agent`、`model`（JSON）、`cost`、`tokens_input` / `output` / `reasoning` / `cache_read` / `cache_write`、`time_created` / `time_updated`（毫秒）、`time_archived`。
- 运行状态：`session.execution.started` 时写 `time_busy`；`succeeded` / `failed` / `interrupted` 时写 `time_idle` 和 `idle_outcome`；原因为 `shutdown` 的中断不写 [26]。
- 消息在 `session_message`（`session_id`、`type`、`seq`、`data` JSON），类型有 `user`、`text`、`tool`、`shell`、`synthetic`、`system`、`skill`、`agent-switched`、`model-switched` 等 [27]；工具调用等细节在 `session_part`。

**1.x**（表 `session`、`message`、`part`）[28]：`session` 的字段和 2.x 基本相同，但没有 `time_busy` / `time_idle`；运行状态（`idle` / `busy` / `retry`）只在内存里，通过事件 `session.status`、`session.idle` 发出 [29]。消息的 `data` 是 1.x 的消息 JSON：assistant 消息有 `time.created` / `time.completed`、`finish`、`error`、`modelID` / `providerID`。

2.x 导入时按 id 判断 `session` 里的会话是否已在 `session_v2`，所以同一个库里两张表可能都有同一个会话（导入后旧表删不删未核实）；读的时候以 `session_v2` 为准，`session` 只读 `session_v2` 里没有的 id。

### 插件和事件

**2.x**：插件用 `Plugin.define({ id, setup })`，在 `setup` 里通过 `ctx.<领域>.hook(...)` 注册 [30]。和岛有关的：

- `ctx.event.subscribe({ types })`：订阅服务的全部事件，包括 `session.execution.started` / `succeeded` / `failed` / `interrupted`、`session.idle`、`session.status`、`permission.asked`、`permission.replied`、`session.created` / `updated` / `deleted` [31]。
- `ctx.permission.hook("evaluate", ...)`：每次判定权限时调用，可以把 `effect` 改成 `allow` / `deny` / `ask`，回调是异步的，所以能挂起等结果 [32]；`ctx.permission.reply(...)` 回复已经弹出的请求。
- `ctx.session.hook("experimental.idle", ...)`：会话要空闲前调用，实验性 [30]。
- 插件放在 `~/.config/opencode/plugin(s)/` 或项目的 `.opencode/plugin(s)/`，或写进配置的 `plugins` 字段；改完配置自动重新加载，不用重启 [18][33]。

**1.x**：插件是导出一个异步函数，返回钩子对象：`event`（所有总线事件）、`permission.ask`（`output.status` 可改成 `allow` / `deny`）、`tool.execute.before` 等 [34]。放在 `~/.config/opencode/plugin(s)/*.{ts,js}`。2.x 不加载 1.x 插件 [18]。

**1.x 插件（B34 核实，2026-11-15，对照 v1.19.5 源码并在 Mac 上实测 1.19.5）**：

- 插件类型里声明了 `permission.ask`，但 1.19.5 的权限模块不调用它，改 `output.status` 没有用。能用的是 `event` 钩子：`permission.asked` 的内容是 `{id, sessionID, permission, patterns, metadata, always, tool}`，`permission.replied` 是 `{sessionID, requestID, reply}`。更老的 1.x 发的是 `permission.updated`（`{id, sessionID, type, pattern, title, metadata}`）和 `{sessionID, permissionID, response}`。
- 插件拿到的 `client` 连的是本进程的服务（TUI、`serve` 都一样，自带认证），回复用 `POST /session/:id/permissions/:permissionID`（`{response}`）或 `POST /permission/:requestID/reply`（`{reply, message}`，能带拒绝理由）。
- 插件放 `~/.config/opencode/{plugin,plugins}/*.{ts,js}` 自动加载。1.19.5 认默认导出 `{id, server}`（文件插件必须有 `id`），也认旧式的具名函数导出。
- `--standalone` 是 2.x 的：TUI 起子进程 `opencode serve --stdio --port 0`，随机密码只放在子进程的环境变量 `OPENCODE_PASSWORD`，地址只写到管道，外面拿不到。

**HTTP 接口代替钩子（2.x）**：所有接口都要 Basic 认证（密码来自 `service.json`）[35]。

- `GET /api/event`：SSE，可用 `types` 过滤；官方说明它是「易失」的，消费慢了会断流，断开期间的事件会丢 [36]。所以只用来提速，状态仍以数据库为准。
- `GET /api/permission/request`：所有待批请求；`GET /api/session/:id/permission`、`POST /api/session/:id/permission/:requestID/reply` [37]。
- `GET /api/session`、`GET /api/session/active`；`GET /api/experimental/usage/limits` [37]。

### 用量

`/api/experimental/usage/limits` 只对登录了 OpenCode Console、订阅 OpenCode Go 的用户有数据：`go.rolling` / `weekly` / `monthly` 三个窗口，每个有 `percent`、`limited`、`resetsAt`；另有工作区设的月度花费上限 `budgets` [38]。用自己的模型 key 时没有额度，只有会话表里累计的 token 和花费。接口带 `experimental`，随版本可能变。

### 其他

- **全局提示词文件**：`~/.config/opencode/AGENTS.md`，加上项目里从当前目录往上找到的 `AGENTS.md` [39]。回复标记写进全局这份即可。
- **Linux CLI**：安装脚本提供 linux-x64 / arm64，检测到 musl 时装 musl 版，老 CPU 装 baseline 版 [17]。glibc 版的最低要求没找到（未核实），zcm6（CentOS 7，glibc 2.17）能不能跑要实测。
- **cc-connect**：README 的支持列表里有 OpenCode [40]，具体怎么接（ACP 还是 `opencode run`）未核实。
- **跳转**：见结论表。2.x 的会话执行在服务进程里，岛要找的是连着服务的 TUI 进程，进程名同为 `opencode`，命令行里能看到会话 id 的情况未核实。

### 接入时要注意

- 只读打开数据库（`mode=ro`），opencode 开了 WAL，读的时候要能看到 `-wal` 里还没合并的写入，不要只复制 `.db` 文件本身。
- 数据库权限是 0600，岛和 opencode 同一个用户运行，读得到。
- 2.x 的 `session.directory` 在 Windows 上是正斜杠，比较路径前先规范化。
- `service.json` 里有密码，岛只在内存里用，不写日志、不推送到手机。

## 豆包（2026-11-15 追加）

> 日期：2026-11-15。问题：Agent 页能不能接入「豆包」（issue #312），豆包旗下哪种形态能当 harness 接：豆包桌面版、TRAE / TRAE CN（IDE）、TRAE CLI，以及其他字节系的编程代理；每种的会话、三态、钩子、等你和审批、用量、Windows 和 macOS 的差别。范围：本机 `/Applications/Doubao.app`（2.24.10，App Store 版）的安装包结构；TRAE 官方文档 docs.trae.ai（钩子两页）和 docs.trae.cn（TRAE CLI 2.0 各页）；GitHub 上读写 TRAE 数据的第三方项目（deja-vu、CodeIsland、perch、tokscale）；8 月下旬字节整合 TRAE 的报道。本机没装 TRAE 和 TRAE CLI，除豆包桌面版的安装包外都**按文档和第三方源码，未实测**。相关任务：B29。

### 结论

先理清名字：2026-08-24 字节把 TRAE 和扣子并入豆包，**TRAE IDE 和 TRAE CLI 继续作为编程产品、纳入豆包品牌**，另出了办公代理「豆包工作」（来源 43）。所以用户说的「支持豆包」，能落地的是豆包旗下的编程代理 TRAE，豆包聊天客户端本身不是编程代理。

| 形态 | 谁能用 | 会话能不能读 | 运行中 / 完成 | 等你 | 在岛上审批 | 用量 | 判断 |
|---|---|---|---|---|---|---|---|
| 豆包桌面版（聊天客户端） | 所有人 | ✗ 对话存在云端；本地只有浏览器缓存，且 macOS 的 App Store 版在沙盒容器里，外部进程读不了 | ✗ | ✗ | ✗ | ✗ | 不接 |
| 豆包工作（办公代理客户端） | 所有人 | 未核实，没找到本地数据的说明 | 未核实 | 未核实 | 未核实 | 未核实 | 不接，不是编程代理 |
| **TRAE / TRAE CN（IDE，含 SOLO、Agent 模式）** | 所有人，个人免费版也有 | ◐ 本地会话库是 SQLCipher 加密的，读不了；会话只能**从钩子攒出来**（和岛上 Antigravity 的做法一样），装钩子之前的会话看不到 | ✓ 钩子 | ✓ `Notification` 的 `permission_prompt` | ✓ `PreToolUse` 能挂起、回 `allow` / `deny` / `ask` | ✗ 只有账号级用量，走官方接口 | **推荐接** |
| TRAE CLI 2.0（`traecli`） | **只有 TRAE 企业版旗舰版** | ✓ Codex 格式的 rollout JSONL | ✓ | ✓ 钩子（Codex 格式，未核实） | 未核实 | 未核实 | 第二步再做，能复用 Codex 的解析 |
| TRAE CLI 1.x（内部叫 CoCo） | 已进入弱维护 | ✓ `events.jsonl` | ◐ | ✗ 未调研 | ✗ 未调研 | ✗ | 不接 |
| trae-agent（字节开源的 Python 研究项目） | 所有人 | ◐ 只有跑完写到工作目录的轨迹 JSON | ✗ 没有钩子 | ✗ | ✗ | ✗ | 不接 |

**推荐：接 TRAE IDE（国际版和 TRAE CN 一起），用钩子。** 理由：用户群最可能在用的是免费的 TRAE / TRAE CN；它的钩子是 Claude Code 格式的六个事件，岛的钩子脚本和审批流程基本能直接复用；会话列表靠钩子存下的输入拼出来，Antigravity 已经是这么做的（`agent-antigravity/`），有现成的路子。名字在岛上显示为「TRAE」，用 TRAE 的图标；要不要在名字里带「豆包」由用户定。

能做到的：

| 功能 | 预计 | 说明 |
|---|---|---|
| 会话列表、品牌图标 | ◐ | 从钩子攒：`SessionStart` 建会话，`session_id` 做键，`cwd` / `workspace_roots` 做目录。只有装钩子之后、且钩子在跑的会话 |
| 标题、最近提问和回复 | ◐ | 钩子输入没有 `transcript_path`，没有会话文件可读；标题用第一次 `UserPromptSubmit` 的 `prompt` 截断，最近回复用 `Stop` 的 `last_assistant_message`。TRAE CN 另有 `~/.trae-cn/memory/projects/**/session_memory_*.jsonl`，第一条记录的 `intent` 可当标题（perch 这样做，来源 48；只读结构，未实测） |
| 运行中 / 完成 | ✓ | `UserPromptSubmit`、`PreToolUse`、`PostToolUse` 记运行中，`Stop` 或 `Notification` 的 `idle_prompt` 记完成 |
| 「等你」 | ✓ | `Notification` 的 `notification_type` 为 `permission_prompt`、`ask_user_question`、`document_review`、`browser_interaction` 时。注意 `Notification` 是异步的，输出被忽略 |
| 在岛上审批 | ✓ | `PreToolUse` 挂起等岛的结果，回 `hookSpecificOutput.permissionDecision`；`timeout` 默认 30 秒、可在 `hooks.json` 里调。限制：TRAE 的工具在「手动确认」模式时，回 `allow` 也还要用户在 TRAE 里点（文档原话的意思），所以岛上只能可靠地「拒绝」，「允许」只在 TRAE 设成自动执行时生效 |
| 当前工具、待办、模型、权限模式、上下文 token | ◐ / ✗ | 当前工具从 `PreToolUse` 的 `tool_name`（`RunCommand`、`Edit` 等）拿；钩子里没有模型、权限模式、待办和 token |
| 判断会话已退出 | ◐ | 只能看 TRAE 进程在不在（macOS `Trae.app` / `Trae CN.app`，CN 的 bundle id 是 `cn.trae.app`，来源 47），分不清单个会话 |
| 点会话跳过去 | ◐ | 只到 TRAE 窗口，没找到打开指定会话的链接 |
| 回复标记 | ◐ 未核实 | 个人规则文件，第三方文章说是 `~/.trae/user_rules.md`（来源 51），官方没写路径；CN 版是不是 `~/.trae-cn/` 未核实。`Stop` 的 `last_assistant_message` 能拿到回复正文，标记能认 |
| 用量环 | ✗ | 本地没有额度文件；tokscale 是登录后调官方接口同步（来源 49）。和其他几家一样等插件平台第 3 版（#170） |
| SSH 远程 | — | IDE 没有 Linux 无头形态；它自己的 SSH 远程开发是 IDE 连服务器，钩子在本机跑（未核实） |
| cc-connect | ✗ 未调研 | |

工作量估计：和 Antigravity 那次差不多，**约 1.5–2 天**。新模块 `trae.rs`（钩子安装、从钩子存下的输入拼会话、等你）、`HARNESSES` 和前端 `AGENTS` 各一行、品牌图标、`hooks/` 三份脚本加 `trae` 分支、审批 `Agent` 枚举加一项和答复格式（`hookSpecificOutput.permissionDecision`，和 Claude Code 基本一样）、单元测试、文档。真机实测要用户装 TRAE 或 TRAE CN 后做，本机 Mac 现在没装。

要用户定的：

1. 接 TRAE IDE（推荐），还是等 TRAE CLI，或两个都要？TRAE CLI 2.0 只给企业旗舰版，个人用户用不到。
2. 国际版 TRAE 和 TRAE CN 算一家显示，还是分成两家（两个开关、两个名字）？推荐算一家，会话卡片上标国际版 / CN。
3. 「允许」受 TRAE 自身确认模式限制，岛上审批先只做「拒绝 / 交回 TRAE」，还是照样给「允许」按钮、在说明里写明限制？
4. 名字显示「TRAE」还是「豆包 TRAE」？

### 豆包桌面版（本机看过安装包）

- `Doubao.app` 2.24.10，bundle id `com.bot.neotix.doubao`，App Store 版（带 `_MASReceipt`），开了 App 沙盒和应用组 `96L78H6LMH.group.com.bot.neotix.doubao`。界面是自带的 Chromium（`Doubao Browser.app`，内核 147）加载 doubao.com 的网页，注册了 `doubao://` 协议；另带 `mcp-helper`、`command_helper`，说明能在本机跑 MCP 和命令，但这些是聊天里的工具，不是写会话文件的编程代理。
- 数据不在任务里写的 `~/Library/Application Support/Doubao`，而在沙盒容器 `~/Library/Containers/com.bot.neotix.doubao/Data/` 和组容器 `~/Library/Group Containers/96L78H6LMH.com.bot.neotix.doubao/`。在本机终端里 `ls` 这两处都报 `Operation not permitted`：macOS 的「App 数据」保护不让别的应用读沙盒容器，岛来读也一样会被拦，除非用户给岛「完全磁盘访问权限」。官网下载的非 App Store 版放哪未核实。
- 对话存在云端（登录豆包账号后多端同步），本地只有浏览器缓存（LevelDB / IndexedDB 一类），没有可解析的会话格式，没有钩子、审批和用量接口。**结论：不接**。能做的最多是「豆包在运行」这种进程级提示，没有意义。
- Windows 版未看，按同样的结构推断也是 Chromium 外壳 + 云端对话，未核实。

### TRAE / TRAE CN（IDE）

- **形态**：国际版 TRAE（trae.ai）和国内版 TRAE CN（trae.cn），VS Code 分支。2026 年 TraeWork 和 TraeCode 合并成新 TRAE，有 Agent 模式和 IDE 模式，桌面、网页、手机三端（来源 44）。网页和手机上发起的任务跑在云端，岛看不到。
- **会话存储**：现在的版本把对话存在用户数据目录下的 `ModularData/ai-agent/database.db`，SQLCipher 加密；老版本存在 `User/globalStorage/state.vscdb`、`workspaceStorage/*/state.vscdb` 的 `ItemTable`，键 `memento/icube-ai-agent-storage[-<user-id>]`，里面有 `sessionId`、`title`、`createdAt`、`updatedAt`、`messages`，新版本里已经没有对话（来源 45）。用户数据目录按 VS Code 分支的习惯是 macOS `~/Library/Application Support/Trae`（或 `Trae CN`）、Windows `%APPDATA%\Trae`（或 `Trae CN`），未核实。**结论：本地会话读不了，只能靠钩子。**
- **钩子**（来源 42，官方文档）：
  - 配置：全局 `~/.trae/hooks.json`（Windows `%userprofile%/.trae/hooks.json`），项目 `<项目>/.trae/hooks.json`；TRAE CN 用 `~/.trae-cn/hooks.json`（来源 47，CodeIsland 实测）。顶层 `"version": 1`，`hooks.<事件名>` 下是带 `matcher` 的组，组里 `command`、`timeout`（秒，默认 30）；`Stop` 的组另有 `loop_limit`。
  - 六个事件：`SessionStart`（`source` 只有 `startup`）、`UserPromptSubmit`（`prompt`）、`PreToolUse`（`tool_use_id`、`tool_name`、`llm_tool_name`、`tool_input`）、`PostToolUse`（多 `tool_response`）、`Stop`（`stop_hook_active`、`loop_count`、`last_assistant_message`）、`Notification`（`notification_type`、`message`、`tool_use_id`）。驼峰写法的旧事件名不触发（来源 47）。没有 `SessionEnd`、`PermissionRequest`、子代理事件。
  - 公共输入：`session_id`、`cwd`、`hook_event_name`、`workspace_roots`；**没有 `transcript_path`**。CodeIsland 实测还带 `agent_id`、`agent_type`，主会话也带（CN 版主代理见过 `solo_agent`）。环境变量 `TRAE_PROJECT_DIR`，兼容 `CLAUDE_PROJECT_DIR`。
  - 输出：退出码 0 解析 stdout 的 JSON，2 是阻断（`PreToolUse` 时等于 `deny`），其他忽略；`PreToolUse` 回 `hookSpecificOutput.permissionDecision` = `allow` / `deny` / `ask`、`permissionDecisionReason`、`updatedInput`。多个钩子并行时按 `deny` > `ask` > `allow` 取。工具本身是手动确认模式时，`allow` 不跳过确认。
  - 执行环境：macOS / Linux 用 bash，Windows 用 PowerShell。**钩子默认可能在沙箱里跑**（设置 → Hooks 的执行方式有「沙箱中运行」和「本地自动运行」两种），沙箱里的文件访问受限，岛的钩子要写岛的数据目录，可能要用户切到「本地自动运行」，未核实默认值。
  - 启用：在设置 → Hooks 里新建时要点过安全提示才启用；岛直接写 `hooks.json` 后 TRAE 认不认、要不要用户再点一次，未核实（CodeIsland 是直接写文件的）。
  - **和 Claude Code 钩子的关系**：TRAE 能「导入 Claude Code 的钩子」（设置里的开关，读 `~/.claude/settings.json` 和项目的 `.claude/settings*.json`）。用户打开这个开关时，岛装给 Claude Code 的钩子会在 TRAE 里也跑起来，输入是 TRAE 的格式（没有 `transcript_path`），会被岛当成 Claude Code 会话。接入时钩子脚本要能认出是 TRAE（例如有 `workspace_roots` 或 `agent_type` 字段）再分家。
- **用量**：账号级的请求次数 / 额度在官方后台，本地没有文件；tokscale 的 Trae 支持是登录后调官方接口同步成 `~/.config/tokscale/trae-cache/sessions/*.json`（来源 49）。
- **跳转**：进程和窗口是 `Trae` / `Trae CN`；没有打开指定会话的链接（perch 也只能激活应用，来源 48）。
- **Windows 和 macOS**：钩子格式一样，路径换成 `%userprofile%`，命令用 PowerShell 跑；其余未核实。

### TRAE CLI

- **2.0**（命令 `traecli`，第三方见到的别名 `traex`）：官方写明**仅 TRAE 企业版旗舰版客户可用**（来源 46）。macOS、Linux、Windows 都有（Windows 建议 WSL2，原生版首次启动要初始化沙箱），装法是 `install_v2.sh` / `install_v2.ps1`。配置 `~/.trae/traecli.toml`，键名是 Codex 的（`approval_policy`、`default_permissions`、`[mcp_servers.*]`、`[projects."<路径>"] trust_level`），`TRAE_HOME` 能改目录；支持 ACP 和 `traecli exec --json`。
  - 会话：第三方见到的是 `~/.trae/cli/sessions/YYYY/MM/DD/rollout-<ts>-<uuid>.jsonl`、`archived_sessions/`、`history.jsonl`，**是闭源的 codex-rs 分支写的 Codex rollout**，记录类型 `session_meta`、`event_msg`、`response_item`、`turn_context`，`originator` 是 `codex-tui`；0.201.4 起多了 `item_completed`、`history_mutation`（来源 45）。TRAE 会把运行时注入的内容写成 `role=user` 的 `response_item`，不能直接当用户提问。官方文档写的配置目录 `~/.trae` 和第三方见到的 `~/.trae/cli` 对不上，未核实。
  - 钩子：`~/.trae/cli/hooks.json`，Codex 格式，项目目录要先「信任」钩子才生效（来源 45、46）。
  - 判断：能复用岛的 Codex 解析，会话列表、三态、等你预计都能做，还能做 SSH 远程。但只有企业旗舰版能用，受众小，放第二步。
- **1.x**（内部叫 CoCo，已弱维护，启动 2.0 时会提示迁移）：会话在 macOS `~/Library/Caches/coco/sessions/<id>/events.jsonl`、Linux `~/.cache/coco/sessions/`，字段 `message.message.{role, content}`、`created_at`，真实提问带 `extra.is_original_user_input: true`（来源 45）。不接。

### 其他字节系

- **trae-agent**（GitHub `bytedance/trae-agent`）：开源的 Python 研究型代理，命令也叫 `trae-cli`，和上面的 TRAE CLI 不是一个东西；只把轨迹写成 JSON（`--trajectory-file`），钩子还只是提案（来源 50）。不接。
- **豆包工作**：办公代理，有自己的桌面客户端，和飞书打通，Mac 上能控制电脑；没找到本地数据的说明，未核实。不是编程代理，不接。
- **用豆包模型跑别家代理**：火山方舟的编程套餐让 Claude Code、Codex 等用豆包模型，这种情况岛已经按 Claude Code / Codex 显示，不用另接。

## pi（pi-coding-agent / PiDeck）（2026-11-17 追加）

> 日期：2026-11-17。问题：Agent 页接入 `@earendil-works/pi-coding-agent`（仓库 `earendil-works/pi`）及基于它的桌面端 `PiDeck` / `PiCove`（issue #745），摸清形态、会话 JSONL 格式、extension 生命周期、全局提示词、窗口跳转及通用第三方代理接入方式。范围：`earendil-works/pi` 文档与源码、pi.dev 扩展文档、PiDeck / PiCove 仓库说明、#745 用户提供的 Windows 11 + pi 1.5.2 真实会话首行样本。本机没装 pi，**按文档与用户样本，未实测**。相关任务：B71。

### 结论

- **形态**：开源终端 CLI（`@earendil-works/pi-coding-agent`，命令 `pi`），以及把它当内核用的开源 Electron 桌面客户端 `PiDeck`（后改名 `PiCove`）[52][55]。两种形态共用同一套会话与配置目录 `~/.pi/agent`（环境变量 `PI_CODING_AGENT_DIR` 直接指向该目录，而非父级 `~/.pi`）[52][53]。
- **会话**：树状 JSONL，路径 `~/.pi/agent/sessions/<编码后的 cwd>/<ISO 时间>_<session-id>.jsonl` [52][54]：
  - 首行 `{"type":"session","version":3,"id":"<uuid>","timestamp":"<ISO>","cwd":"<路径>"}`。
  - 标题记录 `{"type":"session_info","id":"...","parentId":"...","timestamp":"...","name":"<自定义标题>"}`（对应 `/name`、`--name` 或 `pi.setSessionName()`）[54]。
  - 模型与思考档位记录：`{"type":"model_change","provider":"...","modelId":"...","model":"..."}`、`{"type":"thinking_level_change","thinkingLevel":"low|medium|high|max|auto"}` [52][54]。
  - 上下文压缩记录：`{"type":"compaction",...}` [54]。
  - 消息记录：`{"type":"message","id":"...","parentId":"...","timestamp":"...","message":{"role":"user"|"assistant"|"toolResult",...},"stopReason":"toolUse"|"stop"|"end_turn"|"error",...}`。助手工具调用块为 `{"type":"toolCall","id":"...","name":"bash|read|write|edit","arguments":{...}}`；工具结果为 `role: "toolResult"`（带 `toolCallId`、`toolName`、`content`、`isError`）；token 统计在 `usage`（`input`、`output`、`cacheRead`、`cacheWrite`、`totalTokens`）[54]。
- **扩展（钩子）**：全局扩展目录 `~/.pi/agent/extensions/*.ts` 或 `*.js`（由 `jiti` 加载）[53]。默认导出 `export default function (pi)`，通过 `pi.on(event, handler)` 订阅生命周期 [53]：
  - `session_start`（`event.reason` 为 `startup` / `new` / `resume` / `fork` / `reload`，`ctx.cwd`、`ctx.sessionManager.getSessionId()` / `getSessionFile()`）
  - `agent_start`、`agent_end`
  - `tool_call`（`event.toolName`、`event.toolCallId`、`event.input`，返回 `{ block: true, reason }` 可阻断工具执行；注意 pi 核心默认不设每次工具调用的确认弹窗，`tool_call` 对所有工具调用都会触发，岛上阻塞审批需按显式开关 `FUYU_PI_APPROVAL=1` 启用，避免默认拦下每次 `read`）
  - `session_shutdown`（`event.reason` 为 `quit` / `reload` / `new` / `resume` / `fork`）
- **全局提示词文件**：`~/.pi/agent/AGENTS.md`（或 `PI_CODING_AGENT_DIR/AGENTS.md`）[52]。
- **用量**：自带多模型 BYOK，无统一官方订阅额度接口，会话内只计 token 与估算 `cost` [54]。
- **SSH 远程**：Node CLI 可跑在 Linux 服务器上，会话是纯 `.jsonl` 文件，可直接加入 `RemoteFiles` 拉取 `~/.pi/agent/sessions`。
- **跳转**：扩展在 `session_start` / `session_shutdown` 写 `agent-sessions/<id>.json`（记 `process.pid`），可沿进程链定位终端；无进程链时优先找运行中的 `PiDeck` / `PiCove` 桌面窗口，否则按目录名和标题匹配终端。

## 五家代理岛上审批复查与开源项目横向对比（2026-11-17 追加，issue #737）

> 日期：2026-11-17。问题：issue #737 提出为 Grok CLI（B57）、Factory Droid（B58）、Kimi Code（B52）补上岛上审批，为 DeepSeek Harness（DSH）补上「允许」，并为 TRAE / TRAE CN 扩充拦截工具、解决手动确认模式下还要在 TRAE 里再点一次的问题。本节通过全网搜索与开源灵动岛 / 桌宠项目源码对比，核实每家的上游源码与协议边界。范围：上游仓库 `deepseek-ai/deepseek-harness`、`MoonshotAI/kimi-code`，官方文档 `docs.factory.com`、`docs.trae.ai` / `docs.trae.cn`，本机 Grok CLI 1.0.77 随附文档 `~/.grok/docs/user-guide/`，以及五个主流开源同类项目（查询日期均为 2026-11-17）：`wxtsky/CodeIsland`（2,585 star）[56]、`Octane0411/open-vibe-island`（2,084 star）[57]、`erha19/ping-island`（1,145 star）[58]、`rullerzhou-afk/clawd-on-desk` [59]、`cdxiaodong/dsh-island` [60]。

### 结论与横向对比总表

先看五个开源项目与浮屿在这五家代理上的「岛上审批」实况对比：

| 代理 | CodeIsland (2.5k★) [56] | Open Island (2.0k★) [57] | Ping Island (1.1k★) [58] | Clawd on Desk [59] | 浮屿现状 | 全网调研后的结论与建议 |
|---|---|---|---|---|---|---|
| **DeepSeek Harness (DSH)** | **支持允许 / 拒绝 / 交回**（靠 Cordis 插件 `dsh-island` 监听 `approval/request` waterfall）[60] | 未接入 | 未接入 | **支持允许 / 拒绝 / 交回**（靠内置 Cordis 插件 `dsh-clawd-bridge` 监听 `approval/request` waterfall）[59] | 仅拒绝 / 交回（挂官方实验桥接包 `dsh-hooks-claude-code` 拦 `PreToolUse`） | **强烈建议升级**：放弃官方 `dsh-hooks-claude-code`（DSH 0.2.1+ 已不再默认内置，且源码只认 `deny`/`ask`）[61]，改由浮屿在 `~/.fuyu/dsh-plugin/` 生成几十行原生 Cordis 插件监听 `approval/request`（`prepend: true`），即可完整支持 **`allowed-once`（允许）/ `rejected`（拒绝）/ `next()`（交回 DSH）**，且只在真需要审批时触发 [62] |
| **Factory Droid (B58)** | 无审批（只按 5s 超时挂 `PreToolUse`，且 `HookServer` 只把 `PermissionRequest` 路由到审批卡）[56] | 无审批（CLI 只对 `PermissionRequest` 等 24h，而 Droid 无此事件）[57] | 未接入 | 未接入 | 只亮「等你」 | **可做（建议补上）**：Droid 官方文档支持在 `PreToolUse` 返回 `hookSpecificOutput.permissionDecision: "allow" \| "deny" \| "ask"`，其中 `allow` 明确跳过用户确认框 [63]。浮屿 `claude_compat.rs` 已有 `Reply::PreToolUse`，对副作用工具（如 `Bash\|Execute\|Edit\|Write\|MultiEdit`）开启即可 |
| **TRAE / TRAE CN (B29)** | **IDE 版无审批**（`.trae/hooks.json` 全部 5s 超时，不路由 `PreToolUse`；仅企业版 `traecli-next` 有 `PermissionRequest`）[56] | 仅作为终端跳转目标，未接钩子 [57] | 仅窗口跳转，未接审批 [58] | **无审批**（明确标 `State-only: stdout is always {}`）[59] | 已支持 `RunCommand` 的 `PreToolUse` 审批（`allow`/`deny`/`ask`） | **浮屿已领先同类**：<br>1. **扩工具**：将 `trae.rs` 的 `APPROVED_TOOLS` 从 `RunCommand` 扩至写/改/删文件与 MCP 工具（不拦只读工具）。<br>2. **免二次点击**：TRAE 官方文档写明工具设为「手动确认」时钩子 `allow` 无法跳过 IDE 确认框 [42]；需在设置/文档引导用户将 TRAE 设为「自动执行」，由岛的 `PreToolUse` 充当唯一审批门（Allow 直接跑、Deny 拦、交回 TRAE 回 `ask` 才在 IDE 弹窗）。<br>3. **顺手修一个坑**：CodeIsland PR #341 实测发现 TRAE 主会话所有事件都带 `agent_id`（如 `solo_agent`、`builder_v3`）[47]，浮屿应忽略 TRAE 的 `agent_id` 以免被误判为子代理 |
| **Grok CLI (B57)** | **无审批**（`hooks/codeisland.json` 全事件 5s 超时，只观察）[56] | **无审批**（文档写明 `PreToolUse` fire-and-forget，`no permission round-trip`）[57] | 未接入 | **无审批**（文档写明 `Grok has no blocking PermissionRequest hook, so Allow/Deny stays in the Grok TUI`）[59] | 只亮「等你」 | **建议不做（维持现状）**：所有开源项目一致放弃。原因已在本机 Grok 1.0.77 文档核实：① 无 `PermissionRequest`；② `PreToolUse` 的 `allow` 仅代表「钩子不拦」，**不会替用户批准**，默认模式下终端照样弹框；③ Grok 的 `ls`、`git status` 等只读命令也走 `run_terminal_command`（在步骤 4 才免确认，而 `PreToolUse` 在步骤 1），挂阻塞钩子会导致每次只读命令都卡在岛上 [64] |
| **Kimi Code (B52)** | **无审批**（`ConfigInstaller.swift` 注释写明无阻塞 `PermissionRequest`，`PreToolUse` 5s 超时只观察）[56] | **无审批**（不装 `PermissionRequest`，45s 超时）[57] | **无审批**（只做状态跟踪，另有 `KimiAppHookGuard` 守护桌面版配置）[58] | **无审批**（`kimi-hook.js` 将 `PermissionRequest` 映射为 `notification` 动画，无 Allow/Deny）[59] | 只亮「等你」 | **建议不做（维持现状）**：所有开源项目一致放弃。核对了 `MoonshotAI/kimi-code` 最新源码：① `agentExternalHooksService.ts` 中 `PermissionRequest` 是 `fireAndForget`；② `runHook.ts` 的 `structuredOutput()` 里 `if (hookSpecificOutput?.permissionDecision !== 'deny')` 一律只返回普通放行，继续走 `AgentPermissionGate` 弹终端确认框；③ Kimi 插件系统（`docs/en/customization/plugins.md`）只打包 Skills / Agents / MCP / 同样的 Hooks，没有进程内权限拦截 API [65] |

---

### 逐家源码级证据与实现细节

#### 1. DeepSeek Harness（DSH）：为什么换成原生 Cordis 插件就能彻底解决「允许」

1. **现有方案为什么卡死在「只能拒绝」**：
   - 浮屿目前生成的 `fuyu-dsh-hooks.json` 依赖 `@deepseek-ai/dsh-hooks-claude-code` 桥接包。
   - 查 `deepseek-ai/deepseek-harness` 主分支 `packages/experimental/hooks-claude-code/src/index.ts`（第 251–258 行）[61]：
     ```ts
     ctx.on('tools/pre-execute', async (exec, next): Promise<PreToolDecision> => {
       const merged = await runPoint('PreToolUse', exec.name, preToolPayload(exec), ...)
       if (merged.decision === 'deny') return { kind: 'deny', ... }
       if (merged.decision === 'ask') return { kind: 'ask', ... }
       return next()
     })
     ```
     桥接包监听的是 `tools/pre-execute`（工具执行前），而不是审批服务；且它只处理 `deny` 和 `ask`，返回 `allow` 时只调 `next()` 进入后续流程，因此根本无法替用户批准审批。
   - 此外，DSH `v0.2.1-alpha.1` 升级指南写明：CLI 与运行时已不再默认捆绑 `@deepseek-ai/dsh-hooks-claude-code`，用户若想挂载它还必须手动安装两个实验包（`dsh-hooks-claude-code` 与 `dsh-hook-protocol`）[61]。
2. **开源项目验证过的正确路径（原生 Cordis 插件接入 `approval/request`）**：
   - 查 `deepseek-ai/deepseek-harness` 的 `packages/interaction/user-approval/src/types.ts` [62]：DSH 的审批服务通过 Cordis waterfall 事件 `'approval/request'` 分发，签名为 `(req: ApprovalRequestEvent, next: () => Promise<ApprovalOutcome>) => Promise<ApprovalOutcome>`，返回值枚举为 `'allowed-once' | 'rejected' | 'cancelled' | 'unavailable'`。
   - `rullerzhou-afk/clawd-on-desk`（`hooks/dsh-clawd-bridge/lib/index.js`）[59] 与 `cdxiaodong/dsh-island`（`src/index.ts`）[60] 均直接写了一个极简 Cordis 插件：
     - 用 `ctx.inject(['approval'], (approvalCtx) => { approvalCtx.on('approval/request', handler, { prepend: true }) })` 挂在审批链最前面；
     - 当 DSH 真正需要用户审批时才触发（携带 `req.toolName`、`req.callId`、`req.reason`、`req.agent?.session?.id`、`req.agent?.session?.header?.cwd` 以及 `req.signal`）；
     - 岛上点「允许」返回 `'allowed-once'`，点「拒绝」返回 `'rejected'`，点「交回 DSH」或超时/未开审批则调用 `next()` 无缝落回 DSH 自己的网页或桌面审批弹窗；
     - 若用户在 DSH 界面里先点了或者取消了回合，`req.signal` 会立刻触发 `abort`，插件即可中断向岛发起的 HTTP 请求，关闭岛上卡片。
3. **对浮屿的落地建议**：
   - 像 `opencode` 1.x（`fuyu-opencode-plugin.js`）和 `pi`（`fuyu-island.js`）一样，由浮屿「安装/修复」在 `~/.fuyu/dsh-plugin/` 下写出 `package.json` 和 `index.js`（纯 ESM，零外部 npm 依赖），既可由用户或 `dsh plugin add` 挂载到 profile，也能保留 `session/created`、`session/event`、`turn/end` 的状态灯写入，把 DSH 的岛上审批补齐为完整的「允许 / 拒绝 / 交回 DSH」。

#### 2. Factory Droid（B58）：唯一一家适合直接用 `Reply::PreToolUse` 补齐的 CLI

1. **上游与同类项目核实**：
   - Factory 官方文档 `docs.factory.com/cli/configuration/hooks-guide` [63] 明确规定：Droid 的 `PreToolUse` 支持在 stdout 输出：
     ```json
     {
       "hookSpecificOutput": {
         "hookEventName": "PreToolUse",
         "permissionDecision": "allow",
         "permissionDecisionReason": "..."
       }
     }
     ```
     其中 `"allow"` 会**直接放行工具并跳过用户的交互确认框**（与 Claude Code 的 `PreToolUse` 语义相同，而与 Grok CLI 不同），`"deny"` 阻断并将原因传回模型，`"ask"` 交回终端让用户确认。
   - `wxtsky/CodeIsland` 和 `Octane0411/open-vibe-island` 之所以没给 Droid 做审批，是因为它们的通用 Claude 适配只把 `PermissionRequest` 路由到审批卡，而 Droid 没有 `PermissionRequest` 事件 [56][57]。
2. **对浮屿的落地建议**：
   - 浮屿在 B56 已经在 `claude_compat.rs` 中预留了 `Reply::PreToolUse(&'static str)` 和 `pre_tool_use_response`（见 `src/desktop/tauri/src/agent_approval/decision.rs` 第 286 行）。
   - 只需在 `droid.rs` 将 `SPEC.reply` 设为 `Reply::PreToolUse("^(Bash|Execute|RunCommand|Edit|Write|MultiEdit)$")`（只拦命令与写文件类工具，不拦 `Read`/`Grep`/`Glob`），并在 `decision.rs` 的 `Agent` 枚举和 `hooks/fuyu-agent-approval.*` 脚本中加入 `droid`，即可支持「允许 / 拒绝 / 交回终端」。

#### 3. TRAE / TRAE CN（B29）：扩充工具范围 + 避免 `agent_id` 误判 + 说明自动模式配合法

1. **同类项目对比**：
   - `wxtsky/CodeIsland`（对 TRAE IDE 只设 5 秒超时观察）和 `rullerzhou-afk/clawd-on-desk`（stdout 固定回 `{}`）都**没有**给 TRAE IDE 做岛上审批 [56][59]，浮屿目前已支持 `RunCommand` 的 `PreToolUse` 审批，走在最前面。
   - 但 `CodeIsland` 的 PR #341（`TraeHookPayloadTests.swift`）[47] 揭示了一个重要的真机细节：**TRAE 和 TRAE CN 的主会话在每个钩子事件里都会附带 `agent_id`**（例如内置的 `"solo_agent"`、`"builder_v3"` 或自定义 agent id）。在 Claude Code 里 `agent_id` 只在子代理事件出现；浮屿的 `decision.rs`（`HookInput::from_value`）和 `Activity::parse` 会读取 `agent_id`，需要确保 TRAE 路由下不会因为 `agent_id` 把主会话的审批或完成事件误当成子代理。
2. **关于 #737 提的两个诉求**：
   - **「覆盖其他工具调用」**：可以把 `src/desktop/tauri/src/agent_status/trae.rs` 的 `APPROVED_TOOLS` 从 `"RunCommand"` 扩充为覆盖命令、写改删文件与 MCP 的正则（例如 `"^(RunCommand|Bash|Write|Edit|MultiEdit|StrReplace|CreateFile|DeleteFile|WriteToFile|ReplaceInFile|mcp__.*)$"`），同时避开 `Read`/`View`/`Grep`/`Glob`/`List` 等只读工具，防止每次读文件都弹窗。
   - **「手动确认模式下 TRAE 里还要再点一下」**：核查 TRAE 官方文档（`docs.trae.ai` / `docs.trae.cn`）[42]，TRAE 的权限优先级规定：当用户在 TRAE 内把工具设为「手动确认」时，`PreToolUse` 钩子返回 `allow` 只代表钩子通过，**TRAE 仍会弹出 IDE 确认框**（只有 `deny` 能直接拦住）。这是 TRAE 客户端自身的安全限制，任何外部钩子回包都无法强行绕过。但反过来，只要用户在 TRAE 里开启**「自动执行（Auto Run）」**并打开浮屿的「在岛上审批」：
     - 每次匹配的工具调用先停在浮屿岛上；
     - 在岛上点 **允许**（回 `allow`）→ TRAE 自动执行，**不再需要去 TRAE 里点第二次**；
     - 在岛上点 **拒绝**（回 `deny`）→ 直接拦截；
     - 在岛上点 **交回 TRAE**（回 `ask`）→ 触发 TRAE 的确认框（因为 `ask` 优先级高于自动执行）。
     建议在文档与设置提示里把这一配对用法写清楚。

#### 4. Grok CLI（B57）：全网一致不做，上游机制决定无法替批

1. **上游文档与开源实现双重确认**：
   - 本机 Grok CLI `1.0.77` 的官方文档 `~/.grok/docs/user-guide/10-hooks.md`（第 415 行）与 `22-permissions-and-safety.md`（第 125–138 行）[64] 写得非常明确：
     1. Grok 没有 `PermissionRequest` 钩子；
     2. `PreToolUse` 在权限流水线第 1 步执行，返回 `allow` **只表示「钩子不拦截（not blocked）」，绝不会替用户自动批准原本需要确认的调用**（第 5 步照常弹终端确认框）；
     3. Grok 的只读 shell 命令（`ls`、`cat`、`git status`、`git diff`、`rg` 等）全部走同一个 `run_terminal_command`（别名 `Bash`）工具，要到流水线第 4 步才按内置只读白名单免确认。如果在第 1 步 `PreToolUse` 挂岛上阻塞审批，连每一次 `ls` 和 `git status` 都会把会话卡死在岛上等用户点，而真正危险的命令在岛上点完「允许」后回终端还要再点一次。
   - `CodeIsland`、`Open Island`、`Clawd on Desk` 三家开源项目全部因此将 Grok CLI 设为只观察状态 + `Notification(permission_prompt)` 提醒，不做岛上审批 [56][57][59]。
2. **结论**：维持现状（只亮「等你」），不在 `PreToolUse` 硬挂阻塞审批。

#### 5. Kimi Code（B52）：全网一致不做，上游源码确认不支持外部批准

1. **上游源码与插件系统核查**：
   - 查 `MoonshotAI/kimi-code` 最新主分支源码 [65]：
     1. `packages/agent-core-v2/src/features/externalHooks/agent/agentExternalHooksService.ts`（第 467–480 行）：`PermissionApprovalRequested` 事件触发 `PermissionRequest` 钩子时调用的是 `this.fireAndForget('PermissionRequest', ...)`，完全不读取钩子输出；
     2. `packages/agent-core-v2/src/features/externalHooks/internal/runHook.ts`（第 180–211 行）：`PreToolUse` 调用的 `structuredOutput()` 中写死 `if (hookSpecificOutput?.permissionDecision !== 'deny') return result;`，即除了 `deny`（和退出码 2）变成 `action: 'block'` 外，返回 `allow` 或任何其他值都只算「钩子未阻断」，随后进入 `AgentPermissionGate`（`permissionGateService.ts` 第 61 行）继续执行 `this.toolApproval.requestToolApproval(...)` 弹出终端确认框；
     3. 查 `docs/en/customization/plugins.md` [65]：Kimi Code 的插件系统仅用于分发 `SKILL.md`、自定义 agent、MCP server 和与 `config.toml` 同构的外部命令钩子，**没有**提供像 opencode / DSH / pi 那样的进程内 JS 权限拦截扩展点。
   - `CodeIsland`、`Open Island`、`Ping Island`、`Clawd on Desk` 四家开源项目在 Kimi Code 上也全部只做状态展示与等待提醒，没有任何一家做出 Allow 审批 [56][57][58][59]。
   - （附注：`erha19/ping-island` 的 `KimiAppHookGuard.swift` [58] 发现 Kimi 桌面版内置的 `kimi-code` 内核配置在 `~/Library/Application Support/kimi-desktop/daimon-share/daimon/runtime/kimi-code/config.toml`，且每次启动会被 `daimon` 重写，这是桌面版状态接入的参考线索，但同样不能做审批。）
2. **结论**：维持现状（只亮「等你」），在 #737 回复中附上 `MoonshotAI/kimi-code` 的源码依据。

## 各家能批 / 能答复查（2026-12-01 追加，issue #1333）

> 日期：2026-12-01。问题：任务 B100.7 要把「只能看」的代理升级到能在岛上审批、能在岛上回答它们自己的提问工具（Claude Code 的 `AskUserQuestion` 这一类），按用户量排序，先做钩子机制确定能做到的。范围：本机装着的 Cursor 3.32.4、WorkBuddy AI（内带 CodeBuddy Code 2.176）、Grok CLI 1.0.92、Antigravity CLI（agy）、DeepSeek Harness 桌面版 0.2.2-rc.1 的安装包；Qwen Code、Qoder CLI 1.1.103（npm 包）、ZCode、TRAE、Droid、DSH、Kimi Code、opencode、Copilot CLI 的源码或文档（版本和提交见来源 [66]–[79]）。只读，没跑任何一家，**都没在真岛实测**。相关任务：B100.7。

### 结论

排序按公开的 star 数、下载量和媒体口径粗排，只作先后参考。「能看」指会话列表、状态灯、等你，十八家都有（opencode、MiMo 没有状态灯，见 harnesses.md）。

| 代理（大致按用户量） | 能批 | 能答 | 能答的依据 / 卡在哪 |
|---|---|---|---|
| Claude Code | ✓ | ✓ | `PreToolUse` 挂 `AskUserQuestion`，回 `updatedInput.answers` |
| Codex | ✓ | ✗ | `request_user_input` 不经过 `PreToolUse`：openai/codex 里只有 shell、apply_patch、MCP 等少数 handler 带 `pre_tool_use_payload` [78] |
| Cursor | ◐ | ✗ | `AskQuestion` 不在钩子的工具名表里（`hooks-exec/dist/tool-names.js`），直接进 App 自己的界面 [66] |
| Copilot CLI | ✓ | ✗ | `ask_user` 没有答案字段，`modifiedArgs` 只能改问题；答案只能经 SDK 的 `onUserInputRequest` 或 `session.ui.handleHumanUserInput` 进来，要 SDK 或无头服务起的会话，用户终端里的会话用不上 [67] |
| Antigravity（agy） | ✗ | ✗ | 审批：只有 `PreToolUse`，没有 `PermissionRequest`，挂它会拦住 TURBO 模式和只读命令，2026-11-24 已移除。提问：`ask_question` 的答案走它自己的 `RespondToAskQuestion` 通道，不走工具参数 [75]；B118 起只用 `PreToolUse` / `PostToolUse(ask_question)` 亮「等你」，参数 `questions[]`（`question`、`options`、`is_multi_select`，取自本机 agy 转录里的工具文档，2026-12-11） |
| opencode | ◐ | ◐ | 1.x 已接（插件收 `question.asked`，调 `POST /question/{requestID}/reply`）[79]；2.x（`dev` 分支）把提问换成了 `form` 接口，还没发版定型 |
| TRAE / TRAE CN | ◐ | ✗ 大概率 | 文档写钩子的 allow 盖不过「手动确认」；`AskUserQuestion` 收不收 `answers` 不知道（闭源）[72] |
| Qoder CLI | ✓ | ◐ 能做没做 | `PermissionRequest` 回 `decision.behavior: allow` 加 `updatedInput.answers` 能答，但钩子和 Qoder 自己的提问框赛跑，框会先闪一下；`thread-session` 路径不跑钩子 [69] |
| Kimi Code | ✗ | ✗ | 审批：`PermissionRequest` 是 fire-and-forget，`PreToolUse` 只认 deny。提问：`AskUserQuestion` 总是开自己的界面，要当会话宿主（ACP、KAP）才能答 [74] |
| CodeBuddy Code | ✓ | ✗ | 工具把审批换成「总是问」，`PreToolUse` 要等用户在界面里答完才跑；预填 `answers` 只对 SDK / stream-json 的 `canUseTool` 或 ACP 宿主有效 [68] |
| Qwen Code | ✓ | ✗ | `updatedInput` 会套用，但提问框照样弹，答案只从框里来 [70] |
| WorkBuddy | ✓ | ✗ | 和 CodeBuddy 同一套代码，WorkBuddy 自己就是 SDK 宿主 [68] |
| Droid | ✓ | ✗ | `AskUser` 只有 `questionnaire` 一个字段；答案只能经 JSON-RPC `droid.ask_user`、SDK 或云端接口 [71] |
| Grok CLI | ✗ | ✗ | 审批：钩子回 allow 只表示不拦，没有阻塞的 `PermissionRequest`。提问：`ask_user_question` 的输入只有 `questions`，答案只经 ACP（`x.ai/ask_user_question`）[73] |
| DeepSeek Harness | ✓ | ◐ 能做没做 | 插件监听 `user-questions/request` 瀑布能答，见下面「DSH」；没接的原因也在那里 |
| ZCode | ✓ | ✓ | 和 Claude Code 一样，`PreToolUse` 的 allow 跳过它自己的提问框，已接 [76] |
| MiMo Code | ✓ | ◐ | 复用 opencode 1.x 插件，已接（假定 MiMo 保留了 opencode 的 `question` 工具） |
| pi | ◐ | ✗ | 没有提问工具 |

验收里「再多至少 2 家能在岛上审批」做不到：审批还是 ✗ 的只剩 Antigravity、Kimi Code、Grok CLI，三家都是上游没有能挂起等结果的审批钩子（Antigravity 的 `PreToolUse` 能挡，但 2026-11-24 因为拦 TURBO 和只读命令移除了，要不要做成可选项得用户定）。◐ 的几家（Cursor、opencode、TRAE、pi）缺的那部分也卡在上游。

「Claude Code 以外至少 1 家能作答」做到了：opencode 1.x、MiMo Code（提交 b592f2e8a）和 ZCode（提交 719e4b8f9），都没在真岛实测（#179）。

### DSH

源码 `deepseek-ai/deepseek-harness` 的 `master` 分支 [77]：

- `ask_user_question` 工具调 `ctx.userQuestions.ask` / `askTimed`，再按代理分发 cordis 瀑布事件 `user-questions/request`（`ctx.waterfall(scopeTarget(agent, agent), ...)`），请求是 `{questions:[{id, question, detail?, header?, options?:[{label, description?}], multiSelect?, intent?}], agent?, signal?, wait?:{callId, timed?}}`。监听者回 `{answers:[{id, selected:string[], custom?}]}` 就答了，调 `next()` 交给下一个（桌面版的界面也是这条瀑布上的一个监听者）。
- `intent.kind` 是 `plan-review`（计划审阅）或 `approval`（CUA 审批）的也走这条事件，要原样交给 `next()`。
- 新版的提问是限时的（`askTimed`）：没有客户端认领（`attachWait`）时宿主自己的计时在走，到点后瀑布的 `signal` 中止，工具返回 `{pending: true, callId}`，之后只能从 DSH 界面以「迟到的回复」作答。插件像审批那样前置拦下并等岛上答复时，DSH 界面拿不到这个请求，时间一到岛上卡片就关、问题转到 DSH 界面里；要两边都能答，得自己调 `next()` 和岛上的答复赛跑。
- 没接的原因：按代理分发的瀑布上，用根 `ctx.on` 注册的监听收不收得到，没核实；限时等待、和 DSH 界面赛跑这两处都只能在真机上核对；本机装的是 0.2.2-rc.1（2026-11-13），和 `master` 的提问实现是不是一版也没核实。DSH 排在用户量后段，留作后续：改 `hooks/fuyu-dsh-plugin.js`，加 `/dsh/question` 路由（请求和回包可仿 opencode 的 `/opencode/question`），测试另开 `tests/unit/plugin/dsh-plugin-questions.test.mjs`（现有测试文件 305 行）。

### Qoder

能答但框会闪，没接：`PermissionRequest` 钩子在 Qoder 弹出自己的提问框之后才回来，岛上答了框才关。要接就在 `claude_compat.rs` 给 Qoder 加一个提问路由、`PermissionRequest` 回包里带 `updatedInput.answers`，先在真机上看闪一下能不能接受。

## 来源

1. Antigravity Hooks 文档：https://antigravity.google/docs/hooks/
2. Antigravity CLI `/usage`：https://antigravity.google/docs/cli/commands/usage/
3. Gemini CLI 迁移到 Antigravity CLI：https://github.com/google-gemini/gemini-cli/discussions/27274
4. Antigravity 入门（系统要求）：https://antigravity.google/docs/getting-started/
5. WorkBuddy Enterprise Hooks 文档：https://cloud.tencent.com/document/product/1831/134517
6. teamai-cli #1273（`~/.workbuddy-ai` 与 hooks，2026-11-10 仍未解决）：https://github.com/Tencent/teamai-cli/issues/1273
7. WorkBuddy 桌宠的 hooks 实测（社区）：https://developer.cloud.tencent.com/article/2713175
8. WorkBuddy 更新记录（查询日期 2026-11-13）：https://www.workbuddy.cn/docs/workbuddy/Changelog
9. 社区整理的 WorkBuddy Linux 包：https://github.com/ziyue67/workbuddy-linux
10. TencentDB-Agent-Memory #1741（Stop 钩子没有 `session_id`）：https://github.com/TencentCloud/TencentDB-Agent-Memory/issues/1741
11. workbuddy-usage-dashboard：https://github.com/zhuofupan/workbuddy-usage-dashboard
12. agentgrep #176（Antigravity CLI 的会话存储，社区）：https://github.com/tony/agentgrep/issues/176
13. antigravity-conversation-fix（App / IDE 的会话存储，社区）：https://github.com/FutureisinPast/antigravity-conversation-fix
14. Atoll `AntigravityUsageProvider.swift`：https://github.com/Ebullioscopic/Atoll
15. DeepSeek Harness 仓库（`packages/util/home-paths`、`packages/session/session-persistence-jsonl`、`packages/experimental/hooks-claude-code`、`docs/subsystems/approval.md`、`docs/api-gateway.md`）：https://github.com/deepseek-ai/deepseek-harness
16. DeepSeek 余额接口：https://api-docs.deepseek.com/api/get-user-balance
17. opencode 安装脚本 `install`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/install
18. opencode 自述文档 `packages/core/src/plugin/skill/opencode.md`（v2.3.0，含「Service」「V1 to V2 migration」「Plugins」几节）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/core/src/plugin/skill/opencode.md
19. `packages/cli/src/services/service-config.ts`、`service-registration.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/cli/src/services/service-config.ts
20. 桌面版 `packages/desktop/README.md`、`electron-builder.config.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/desktop/README.md
21. VS Code 扩展 `sdks/vscode/package.json`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/sdks/vscode/package.json
22. `packages/util/src/global-roots.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/util/src/global-roots.ts
23. `packages/cli/src/database-path.ts`（v2.3.0）；1.x 的 `packages/core/src/database/database.ts`（v1.19.5）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/cli/src/database-path.ts
24. 1.x 的 JSON 迁移 `packages/opencode/src/storage/storage.ts`（v1.19.5）：https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/storage/storage.ts
25. 2.x 会话表 `packages/core/src/session/sql.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/core/src/session/sql.ts
26. `packages/core/src/session/projector.ts`（v2.3.0，`projectIdle`、`Execution.Started`）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/core/src/session/projector.ts
27. `packages/schema/src/session-message.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/schema/src/session-message.ts
28. 1.x 会话表 `packages/core/src/session/sql.ts`（v1.19.5）：https://github.com/anomalyco/opencode/blob/v1.19.5/packages/core/src/session/sql.ts
29. 1.x 运行状态 `packages/opencode/src/session/status.ts`（v1.19.5）：https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/session/status.ts
30. 2.x 插件接口 `packages/plugin/src/README.md`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/plugin/src/README.md
31. `packages/plugin/src/promise/event.ts`、`adapter.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/plugin/src/promise/adapter.ts
32. `packages/plugin/src/promise/permission.ts`、`packages/schema/src/permission.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/plugin/src/promise/permission.ts
33. 插件目录名 `packages/core/src/plugin/source-directory.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/core/src/plugin/source-directory.ts
34. 1.x 插件接口 `packages/plugin/src/index.ts`、`packages/opencode/src/config/plugin.ts`（v1.19.5）：https://github.com/anomalyco/opencode/blob/v1.19.5/packages/plugin/src/index.ts
35. `packages/server/src/middleware/authorization.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/server/src/middleware/authorization.ts
36. `packages/protocol/src/groups/event.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/protocol/src/groups/event.ts
37. `packages/protocol/src/groups/permission.ts`、`session.ts`、`usage.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/protocol/src/groups/permission.ts
38. `packages/schema/src/usage-limits.ts`、`packages/core/src/usage-limits.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/schema/src/usage-limits.ts
39. `packages/core/src/config/plugin/instruction.ts`（v2.3.0）：https://github.com/anomalyco/opencode/blob/d432a06b9c07bab0be4e8d642173b1cb14137f11/packages/core/src/config/plugin/instruction.ts
40. cc-connect README（查询日期 2026-11-14）：https://github.com/chenhg5/cc-connect
41. opencode 发布记录（v2.3.0 2026-11-13，v1.19.5 2026-10-28，查询日期 2026-11-14）：https://github.com/anomalyco/opencode/releases
42. TRAE 钩子配置参考、用钩子自动化（查询日期 2026-11-15）：https://docs.trae.ai/ide/hook-configuration-reference ，https://docs.trae.ai/ide/automate-actions-with-hooks
43. TRAE、扣子并入豆包（21 财经，2026-08-25）：https://m.21jingji.com/article/20260825/herald/959868d794e53db709962399c070a072.html
44. TraeWork 和 TraeCode 合并为新 TRAE：https://docs.trae.ai/ide/traework-to-traecode-data-migration
45. deja-vu #4680（TRAE CLI 2.0 的 rollout、1.x 的 CoCo 会话、IDE 会话库加密）：https://github.com/vshulcz/deja-vu/issues/4680
46. TRAE CLI 2.0 文档（概述、快速开始、升级、权限与沙箱、配置文件、环境变量，查询日期 2026-11-15）：https://docs.trae.cn/cli_about-trae-code-cli-2 ，https://docs.trae.cn/cli_get-started-with-trae-cli-2 ，https://docs.trae.cn/cli_upgrade-trae-cli ，https://docs.trae.cn/cli_config-file
47. CodeIsland #341（TRAE CN 钩子路径、事件名、`agent_id`、bundle id）：https://github.com/wxtsky/CodeIsland/pull/341
48. perch #1（从 TRAE CN 钩子和 memory 文件拼会话）：https://github.com/sbwkl/perch/pull/1
49. tokscale README（Trae 用量同步）：https://github.com/junhoyeo/tokscale
50. trae-agent 仓库与钩子提案 #397：https://github.com/bytedance/trae-agent ，https://github.com/bytedance/trae-agent/issues/397
51. TRAE CN 个人规则 `user_rules.md`（第三方文章，路径未经官方核实）：https://gitcode.csdn.net/6aa0de041a35784c84208747.html
52. pi (`@earendil-works/pi-coding-agent`) 仓库与配置目录文档（查询日期 2026-11-17）：https://github.com/earendil-works/pi ，https://pi.dev
53. pi Extension API（`session_start`、`agent_start`、`agent_end`、`tool_call`、`session_shutdown`）：https://pi.dev/docs/extensions
54. pi SessionManager 与树状 JSONL 事件结构（`session`、`session_info`、`model_change`、`thinking_level_change`、`message`）：https://github.com/TixXin/fuyu/issues/745
55. PiDeck / PiCove 桌面端：https://github.com/earendil-works/pi
56. CodeIsland 仓库（`Sources/CodeIsland/ConfigInstaller.swift`、`Sources/CodeIsland/HookServer.swift`、`Sources/CodeIslandCore/HookIntake.swift`、`Tests/CodeIslandCoreTests/TraeHookPayloadTests.swift`，查询日期 2026-11-17）：https://github.com/wxtsky/CodeIsland
57. Open Island (`open-vibe-island`) 仓库（`docs/hooks.md`、`Sources/OpenIslandHooks/OpenIslandHooksCLI.swift`、`Sources/OpenIslandCore/GrokHooks.swift`、`Sources/OpenIslandCore/KimiHookInstaller.swift`，查询日期 2026-11-17）：https://github.com/Octane0411/open-vibe-island
58. Ping Island 仓库（`PingIsland/Models/ClientProfile.swift`、`PingIsland/Services/Hooks/KimiAppHookGuard.swift`、`PingIslandTests/KimiIntegrationTests.swift`，查询日期 2026-11-17）：https://github.com/erha19/ping-island
59. Clawd on Desk 仓库（`docs/guides/supported-agents.md`、`docs/guides/dsh-setup.md`、`hooks/dsh-clawd-bridge/lib/index.js`、`hooks/kimi-hook.js`、`hooks/grok-hook.js`、`hooks/traecode-hook.js`，查询日期 2026-11-17）：https://github.com/rullerzhou-afk/clawd-on-desk
60. dsh-island 仓库（`src/index.ts`、`README.md`，查询日期 2026-11-17）：https://github.com/cdxiaodong/dsh-island
61. DeepSeek Harness `hooks-claude-code` 源码与 0.2.1 升级指南（`packages/experimental/hooks-claude-code/src/index.ts`、`docs/upgrade-guide/v0.2.1-alpha.1/experimental-package-composition/guide.zh.md`，查询日期 2026-11-17）：https://github.com/deepseek-ai/deepseek-harness/blob/main/packages/experimental/hooks-claude-code/src/index.ts
62. DeepSeek Harness `user-approval` 服务源码（`packages/interaction/user-approval/src/types.ts`、`src/index.ts`、`README.md`，查询日期 2026-11-17）：https://github.com/deepseek-ai/deepseek-harness/blob/main/packages/interaction/user-approval/src/types.ts
63. Factory Droid Hooks 文档（`PreToolUse` 与 `permissionDecision`）：https://docs.factory.com/cli/configuration/hooks-guide
64. Grok CLI 1.0.77 本地文档（`~/.grok/docs/user-guide/10-hooks.md` 第 415 行、`22-permissions-and-safety.md` 第 125–180 行，查询日期 2026-11-17）
65. Kimi Code CLI 源码与插件文档（`packages/agent-core-v2/src/features/externalHooks/agent/agentExternalHooksService.ts`、`internal/runHook.ts`、`src/agent/permissionGate/permissionGateService.ts`、`docs/en/customization/hooks.md`、`docs/en/customization/plugins.md`，查询日期 2026-11-17）：https://github.com/MoonshotAI/kimi-code
66. Cursor 3.32.4 安装包（`/Applications/Cursor.app/Contents/Resources/app/extensions/cursor-agent-host/dist/agent-host-daemon/dist/bin/daemon.cjs` 的 `createAskQuestionTool`，钩子工具名表 `hooks-exec/dist/tool-names.js`，查询日期 2026-12-01）
67. Copilot CLI 钩子文档 https://docs.github.com/en/copilot/reference/hooks-configuration ；github/copilot-cli 的 `changelog.md` 和 issue #1128；microsoft/copilot-sdk 的 `docs/hooks/pre-tool-use.md`、`go/internal/e2e/ask_user_e2e_test.go`（查询日期 2026-12-01）
68. WorkBuddy AI 安装包内的 CodeBuddy Code 2.176（`/Applications/WorkBuddy AI.app/Contents/Resources/app.asar.unpacked/cli/dist/codebuddy-lite-wb.mjs`，查询日期 2026-12-01）
69. Qoder CLI 1.1.103 npm 包 https://cdn.jsdelivr.net/npm/@qoder-ai/qodercli@1.1.103/bundle/qodercli.js 与钩子文档 https://docs.qoder.com/cli/hooks.md （查询日期 2026-12-01）
70. Qwen Code 源码（提交 f074366，`packages/core/src/tools/askUserQuestion.ts` 第 198–251 行、`packages/core/src/core/coreToolScheduler.ts` 第 5000–5014 行）：https://github.com/QwenLM/qwen-code
71. Droid 文档（Factory-AI/factory 的 `docs/reference/ask-user-tool.mdx`）与 https://docs.factory.com/reference/hooks-reference （查询日期 2026-12-01）
72. TRAE 钩子配置参考：https://docs.trae.cn/ide_hook-configuration-reference.md （查询日期 2026-12-01）
73. Grok CLI 1.0.92 本地文档（`~/.grok/docs/user-guide/10-hooks.md`、`03-keyboard-shortcuts.md`）与二进制 `~/.grok/downloads/grok-1.0.92-macos-aarch64` 里的字符串（查询日期 2026-12-01）
74. Kimi Code 源码（MoonshotAI/kimi-code 提交 8bf8ba3，`packages/agent-core-v2/src/agent/tools/ask-user-question/askUserQuestionTool.ts`、`packages/agent-core-v2/src/features/externalHooks/agent/agentExternalHooksService.ts`）：https://github.com/MoonshotAI/kimi-code
75. Antigravity CLI 本机二进制 `~/.local/bin/agy`（内嵌文档里的 `PreToolUse` 约定，`ask_question_handler`、`RespondToAskQuestion` 字符串，查询日期 2026-12-01）
76. ZCode 源码（zai-org/ZCode 提交 a4b4445，`apps/zcode-cli/packages/core/src/` 下的 `tool/handlers/ask-user-question.ts`、`tool/executor/hook-flow.ts` 的 `applyPreToolPermissionDecision`、`tool/executor/call-runner.ts`、`permission/service.ts`）：https://github.com/zai-org/ZCode
77. DeepSeek Harness 源码（`master` 分支，`packages/interaction/user-questions/src/index.ts`、`src/types.ts`、`docs/subsystems/user-questions.md`、`packages/interaction/tool-ask-user/src/index.ts`，查询日期 2026-12-01）：https://github.com/deepseek-ai/deepseek-harness
78. Codex 源码（openai/codex，带 `pre_tool_use_payload` 的工具 handler，查询日期 2026-12-01）：https://github.com/openai/codex
79. opencode v1.19.6 源码（`packages/opencode/src/tool/registry.ts`、`question` 工具与 `POST /question/{requestID}/reply`）：https://github.com/anomalyco/opencode
