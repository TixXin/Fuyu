---
status: proposed
last_reviewed: 2026-12-17
---

# 岛关着时手机也能看到各家额度：要不要让内核定时刷新

来源：问题单 [Q-49](../investigations/mobile/phase2-issues.md)（2026-12-15 记，原话「Antigravity、Cursor、GLM、Kimi 等的用量只有在岛上看过对应面板后才有缓存；岛关着或从没打开过时，手机上仍看不到这几家」）。本文只出方案，不含实现；方案任务 [E113.19.55](/docs/tasks/0-archive/E/E113.19.55.md) 已归档，待第 9 节拍板后另建实现任务。

## 结论先说

1. **Q-49 写下时的描述，在 `f864085fd`（2026-12-17 01:25，已在 `origin/main`）之后基本不再成立。** 现在 `agents.usage` 在缓存没有或已过期时会自己去取 Antigravity、GLM、Kimi、WorkBuddy、DeepSeek Harness 和三个中转站，不再要求岛上先开过面板（`host_usage.rs` 的 `read_extra_usages`）。仍然取不到的只有两类：没在用量环里打开过的 Cursor，以及电脑上没有对应登录或密钥的家。这一点我只读了代码，**没有在假电脑或真机上复现验证**，实现前第一步应当先验。
2. 当前机制其实已经是「手机桥按需拉」：手机桥每 60 秒调一次 `agents.usage`（有手机连着，或开了额度推送时），内核顺带把过期的缓存取回来。所以「内核定时刷新」不需要新增常驻线程或定时器，缺的是**节奏和退避**：现在 Antigravity、GLM、Kimi、DeepSeek 的缓存只有 60 秒，错误结果也只缓存 60 秒，限流和服务端报错时每分钟重试，没有退避。
3. **推荐做法（方案 C）**：不新增线程，不新增手机协议；给内核里这几家的「非强制读取」加一层后台口径的节奏（成功 5 分钟、失败翻倍退避到 1 小时）、只对「已有登录或密钥」的家联网、Cursor 在 macOS 上只续命已经成功过的、不新增任何钥匙串弹窗；设置里加一个总开关。需要用户拍板的点见末尾。
4. 如果用户仍想要「手机没连着、也没开额度推送时电脑也定时刷」，才需要方案 A（内核自己的定时任务）；它多出的联网和唤醒没有谁在看，不推荐。

## 1 现状

「谁触发」一栏：界面 = 岛上 `useAgentUsages` 每 30 秒；手机 = 手机桥的 `agents.usage`（见第 2 节）。缓存都是进程内存里的 `static`，**重启岛就清空**，没有落盘（`data-storage.md` 第 86 行写 GLM/Kimi 只在内存；Antigravity、Cursor、中转站、DeepSeek、WorkBuddy 的缓存在该文件里没有登记，是文档缺口）。下表的「过期」指 `CACHE_MS`（同一份缓存多久内直接复用）；另有总上限：`cached_*()` 读到超过 15 分钟（`claude_usage/mod.rs` 的 `MAX_CACHED_AGE_MS`）就丢弃。

| 家 | 数据从哪取 | 谁触发 | 缓存与过期 | 密钥或登录态 |
|---|---|---|---|---|
| Claude Code | 状态栏转存 / claude-hud 快照 / `~/.claude.json` 的 `cachedUsageUtilization`，都缺或旧了再补查 Claude Code 或 Anthropic OAuth 接口，仍没有新的就用桌面应用的 `plan-usage-history.json`（`agent_status/merged_usage.rs`，`claude_usage/fallback.rs`，`agent_status/claude_desktop_usage.rs`） | 内核（`claude-usage` 线程 `claude_usage/mod.rs` 的 `start`，仅「直接向 Anthropic 查询」打开时；补查按请求）；手机 `refresh` 时额外调 `refresh_claude_usage` | 内存；补查至少隔 15 分钟，失败 15 分钟起翻倍到 2 小时（`data-storage.md` 第 82 行） | 只读 Claude Code 的凭据文件或钥匙串，不刷新 |
| Codex | 本机 rollout 记录里的 `token_count`（`agent_status/codex_usage.rs`），可选再问 OpenAI（`codex_oauth_usage.rs` 的 `read_merged`，设置 `codexOfficialUsage`） | 请求时读，不联网的那一半很便宜 | 本地读文件；联网那一半见该文件 | 只读 Codex 的登录文件 |
| Antigravity | 先探本机 `language_server` 进程的本地接口（`antigravity.rs` 的 `fetch`、`discover_servers`，2 秒超时），不行再用保存的令牌打 `daily-cloudcode-pa.googleapis.com` / `cloudcode-pa.googleapis.com`（8 秒超时） | 界面（`getAntigravityUsage`，`useAgentUsages.ts` 的 `OTHER_READERS`）；手机请求（`host_usage.rs:read_extra_usages`，**缓存没有就取，不看是否启用**） | `antigravity.rs`：`CACHE_MS` 60 秒，强制刷新最短间隔 10 秒；错误也记缓存 | 令牌读自 Antigravity 自己的文件（`read_saved_token`，限 64 KiB），不碰钥匙串 |
| Cursor | 读 Cursor 的 `state.vscdb`（SQLite，只读）取令牌，打 `api2.cursor.sh/.../GetCurrentPeriodUsage`（`cursor.rs`，15 秒超时） | 界面（`getCursorUsage`）；手机请求：**只有缓存还在，或用量环里 `cursor` 打开了才取**（`host_usage.rs` 的 `cursor_task`，`plugin_provider_enabled`） | `cursor.rs`：`CACHE_MS` 5 分钟，强制最短间隔 60 秒；令牌哈希变了就作废 | 令牌可能是 Cursor 加密存的：Windows 用 DPAPI；**macOS 读钥匙串里 Cursor 的 `Cursor Safe Storage` 条目**（`cursor_token.rs` 的 `decrypt_with_keychain`），可能弹授权框，**未实测** |
| GLM | 保存的密钥或 `~/.claude/settings.json` 里指向 bigmodel / z.ai 的令牌（`plan_config.rs`），打 `open.bigmodel.cn` 或 `api.z.ai` 的额度接口（`plan.rs`，15 秒超时） | 界面（`getPlanUsage("glm")`）；手机请求：缓存没有时若 用量环开了 `glm` 或 找到配置密钥 或 钥匙串里有保存的密钥就取（`read_plan_extra_with`） | `plan.rs`：`CACHE_MS` 60 秒，强制 10 秒；没有密钥的结果记 5 分钟（`MISSING_KEY_CACHE_MS`，`mod.rs:22`） | 钥匙串 `com.tixxin.fuyu.plan-usage`（用户名 `glm`，浮屿自己的条目），或 Claude Code 设置文件 |
| Kimi | 同上，打 `api.kimi.com/coding/v1/usages`（`plan.rs`） | 同 GLM | 同 GLM | 同 GLM（用户名 `kimi`） |
| WorkBuddy | 读本机会话文件（`workbuddy.rs`，最多 256 个、每个 4 MiB） | 手机请求每次都调 `get_hover_usage`（无前置条件，`read_local_hover_extra`） | `CACHE_MS` 30 秒，强制 2 秒；不联网 | 无 |
| WorkBuddy 可用积分（B132） | 本机正在运行的 WorkBuddy 国内版（`workbuddy_balance/`） | 只有界面：Agent 页打开着，或收起条用量环的悬停卡片正显示它；手机请求不触发 | 5 分钟，强制 60 秒；失败翻倍退避到 1 小时 | 无 |
| DeepSeek Harness（`dsh`） | 本机凭据文件 + `api.deepseek.com/user/balance`、`platform.deepseek.com/...get_user_summary`（`dsh.rs`、`dsh_credentials.rs`） | 同 WorkBuddy | `CACHE_MS` 60 秒，强制 10 秒 | 读 DSH 自己的目录 |
| OpenRouter / New API / Sub2API | 保存的密钥打各自地址（`relay.rs`） | 手机请求：缓存没有时钥匙串里有保存的密钥才取（`read_relay_extra_with`） | `CACHE_MS` 5 分钟，强制 10 秒 | 钥匙串 `com.tixxin.fuyu.relay-balance`（`data-storage.md` 第 39 行） |

补充事实：

- 手机路径返回的是 `AgentUsages`（`claude`、`codex`、`extra` 三块，`host_usage.rs`），宿主服务入口是 `src/desktop/tauri/src/agent_status/host.rs` 的 `usage_for_host`（`#[host_service("agents.usage", timeout_ms = 60000)]`）。
- 界面这一侧：`src/desktop/ui/features/agent-status/useAgentUsages.ts` 每 30 秒（`REFRESH_MS`）经 `visibilityInterval` 读，只在面板挂载、页面可见时才跑；读的是同一份内核缓存（Tauri 命令 `get_antigravity_usage` 等在 `src/desktop/tauri/src/claude_usage/mod.rs`，直接转给 `fuyu_kernel::claude_usage`）。所以界面和手机共用缓存，这也是 Q-49 当初的由来：缓存是界面「顺手」填的。
- 凡是读钥匙串的路径都有「没有密钥记 5 分钟」的保护（commit `66e8a67c4`），避免没配密钥时反复读钥匙串。

## 2 为什么手机看不到（精确到代码路径）

按时间线分两层。

**Q-49 提出时（`4f25549e2`，12-15）**：`agents.usage` 只读 `cached_extra_usages()`（`host_usage.rs:192`），它对每家只调 `cached_*()`，没有缓存就什么都不返回；缓存只会被界面的 `getAntigravityUsage` 等命令填。岛关着或面板没开过，缓存就是空的，手机拿到的 `extra` 里没有这几家。

**现在（`f864085fd` 之后）**：`usage_for_host` 改调 `read_extra_usages(force)`（`host.rs:85`），缓存没有就实际去取。手机能看到哪些，取决于手机桥有没有去问：

1. 手机桥 `createUsageMonitor`（`plugins/v3/official/mobile-bridge/src/agentUsage.ts`）在「有手机在线（`active()`）或有额度推送监听者」时每 60 秒（`USAGE_POLL_MS`）调一次 `readUsageForPhone`，不带 `refresh`，也就是只触发缓存缺失时的取数。接入点是 `runtime.ts` 的 `createUsageMonitor({... active: () => current.activeSessions().length > 0 ...})` 和 `syncQuotaPush`。
2. 手机下拉刷新带 `refresh: true`（`handlers.ts:217-219`），内核对所有家强制取。
3. 仍然没有数据的情形：
   - Cursor：用量环里没打开 `cursor`、且内存里没有缓存时，`cursor_task` 直接返回 `None`。用户即使登录了 Cursor，手机上也没有。重启岛后缓存清空，同样如此，直到手机用 `refresh: true` 才会取一次（`host_usage.rs` 的 `cached.is_some() || cursor_enabled` 分支，`refresh` 为真时 `cached.is_none() && !cursor_enabled` 仍返回 `None`，**也就是下拉刷新也取不到**，需要实现时确认并修正）。
   - 没有手机连着、也没开额度推送：没有人调 `agents.usage`，当然也没有任何刷新；这是预期的，没有读者。
   - 手机刚连上时第一次 `agents.usage` 要等联网结果（各家并发，最慢约 15 秒，宿主服务超时 60 秒）。手机端有加密缓存快照可先显示（`mobile-agent-protocol.md` 第 455 行），但**手机的缓存也只有它上次看到的**。
   - 岛上「`switched_on`」（Agent 状态总开关，`agent_status/host.rs:29` 的 `switched_on`）关着时 `agents.usage` 直接报错，所有家都看不到。这是总开关，不在本任务范围。

所以「岛关着」本身不是障碍：岛窗口关掉、内核照常跑，手机桥照常问。真正的缺口是第 3 条的 Cursor，以及下一节的节奏问题。

## 3 现有节奏的问题（为什么单说「定时」不够）

读代码得出，**未实测**：

- 手机连着时，监视器每 60 秒读一次，而 Antigravity、GLM、Kimi、DeepSeek 的 `CACHE_MS` 恰好是 60 秒。判断是 `now - asked_at < CACHE_MS`（例如 `plan.rs:487`），到点基本就算过期，于是**每分钟都联网一次**，对应域名见第 5 节。
- 失败也写进缓存，TTL 同样 60 秒（`plan.rs:513-519` 失败分支仍写缓存；`antigravity.rs:105` 起同）。限流（`UsageErrorKind::RateLimited`）、网络错误、`Http` 错误都会每分钟重试，没有退避。凭据类错误（`TokenExpired`、`LoginRequired` 等，`is_credential_error`）读缓存时被丢弃，等于每次请求都重新带着已知失效的令牌去打服务端。
- Antigravity 每次取之前先扫进程：`discover_servers` 里 `pids_matching_name("language_server")` 加每个进程的命令行和监听端口（`antigravity.rs`），再试本地接口，最后才走云端。每分钟一次的进程枚举对笔记本不是零成本，开销**未量**。
- 手机桥监视器只在「手机连着或开了额度推送」时才跑，所以空闲电脑不受影响；但开着额度推送的用户，岛关着也每分钟联网。

## 4 备选做法

| | A 内核定时刷新 | B 只在有手机连着且手机请求时懒刷新（只读缓存，缺失才取，现状的另一种收紧） | C 把刷新逻辑下沉到内核但仍由请求触发（带节奏与退避） |
|---|---|---|---|
| 做法 | 内核起一个定时任务，按间隔对选定几家取数，写同一份缓存；手机和界面只读 | 去掉手机的主动轮询以外的一切，`agents.usage` 只在手机明确请求（连上、下拉）时取 | 保留请求触发，在内核对「非强制读取」加后台口径：长一点的 TTL、失败退避、只对已配置的家联网 |
| 联网次数（手机连着时，每家） | 同间隔，如 5 分钟一次；**手机没连着、没开推送也照样联网** | 手机连上一次 + 下拉各一次，其余为零；连着时数字最旧 | 5 分钟一次（成功），失败 5、10、20…至 60 分钟；没人问为零 |
| 常驻开销 | 一个定时器或线程，常驻，每个间隔醒一次；Antigravity 还要枚举进程 | 无新增 | 无新增线程；沿用手机桥监视器的 60 秒检查，只是内核更常直接回缓存 |
| 实现量 | 中到大：新增调度、开关、与手机桥监视器协调（两边都在定时，要避免重复联网）、退出清理 | 小：删轮询或改手机端 | 中：改内核几处 TTL 与失败写缓存逻辑，加退避状态，加设置项，补测试 |
| 岛关闭场景覆盖 | 完整，包括手机没连着时额度推送的及时性不依赖手机桥 | 差：连着期间数字旧，额度推送（要靠监视器发现变化）会失灵 | 完整：只要手机连着或开了额度推送，就按退避节奏更新 |
| 隐私 / 外连 | 最多：没人看也联网 | 最少 | 少：只在有读者时联网 |
| 风险 | 新常驻，需按 `fuyu-memory` 论证；与手机桥监视器双重定时 | 回退 E113.19.30 已做好的推送 | 改 TTL 会影响界面（界面强制读不受影响，非强制读变慢） |

## 5 推荐：方案 C，A 留作备选

### 5.1 哪几家

- 后台口径节奏对：Antigravity、Cursor、GLM、Kimi、OpenRouter、New API、Sub2API、DeepSeek Harness 的联网部分。WorkBuddy 只读本机文件，不联网，保持现状（30 秒缓存，读文件便宜）；国内版的可用积分（B132）不在后台查，手机请求也只带内存里已有的结果。
- Claude Code 和 Codex 不动：它们已有自己的节奏和退避（`data-storage.md` 第 82、84 行，和 `claude-usage` 线程）。
- **只对「已经有登录或密钥」的家联网**：沿用现在 `read_plan_extra_with`、`read_relay_extra_with` 的前置判断，不新增「去找别人的凭据」的路径。Cursor 现在是「缓存在或用量环开了」才取，建议改成「用量环开了，或手机桥设置里打开了『同步 Cursor 额度』，或上一次取成功过」；见拍板点 3。

### 5.2 间隔与退避

只作用于**非强制读取**（`refresh == false`，手机监视器和界面 30 秒轮询走这条）；`refresh == true`（手机下拉、界面手动刷新）仍然最短 10 秒间隔，立即取。

| 项 | 建议值 | 说明 |
|---|---|---|
| 成功后的缓存 | 5 分钟 | 与现有 Cursor、中转站一致；Antigravity、GLM、Kimi 由 60 秒提到 5 分钟 |
| 失败（网络、`Http`、`InvalidResponse`、`EndpointChanged`） | 5 分钟起翻倍，上限 60 分钟 | 参照 Claude 补查的 15 分钟起翻倍到 2 小时（`data-storage.md` 第 82 行）；成功一次清零 |
| `RateLimited` | 尊重服务端 `Retry-After`，没有就按失败退避 | 现在 `plan.rs` 失败分支不看 `Retry-After`，**未核实各家是否返回该头** |
| 凭据类错误（`NoCredentials`、`TokenExpired`、`LoginRequired`、`Forbidden`） | 不联网，等本地登录态变化（令牌哈希变了，各家已有 `token_hash` / `print` 比较）或手动刷新 | 避免拿着失效令牌每分钟打服务端 |
| 抖动 | 各家起点错开（按家加 0 到 30 秒固定偏移） | 避免同一秒并发 6 个请求 |

界面的 30 秒轮询仍然存在：界面读到的是 5 分钟的缓存，数字会变得比现在旧。界面上用量环的数字滞后最多 5 分钟是可接受的吗，见拍板点 2。若不接受，界面可继续用「强制读取」口径但不超过 60 秒，这样界面开着时仍然更勤，手机口径独立。

### 5.3 触发条件

- 不新增触发源。继续用手机桥监视器的条件：`active()`（有手机在线）或有额度推送监听者（`runtime.ts` 的 `syncQuotaPush`，由 `pushNotifier.onNeedsQuota` 决定，开了「额度提醒」推送且有绑定设备时才成立）。
- 手机刚连上的首次读取：先返回缓存（含已过期的，标 `stale`），后台刷新完成后经 `agents.usageChanged` 通知手机，**不让首次响应等联网**。这需要内核返回「过期但可用」的数据，现在 `cached_*()` 超过 15 分钟就丢；建议后台口径放宽到 6 小时仍返回并带 `updatedAt`，手机桥已有 `stale` 逻辑（`agentUsage.ts` 的 `USAGE_STALE_MS`）会正确标注。

### 5.4 失败处理

- 失败保留上一次成功的数字并带 `error`（`plan.rs`、`antigravity.rs` 现状已如此），手机端已能显示（`error` 经 `cleanUsageError`）。
- 退避状态存内存，重启清零（与现有缓存一致）。不落盘。
- 连续失败达到上限后，不再自动联网，只在手动刷新或登录态变化时恢复。

### 5.5 密钥读取：不新增钥匙串弹窗

- GLM、Kimi、中转站：读的是浮屿自己的钥匙串条目（`com.tixxin.fuyu.plan-usage`、`com.tixxin.fuyu.relay-balance`），这些条目由浮屿创建，读取一般不弹框；而且已有「没有密钥记 5 分钟」的保护。**一般不弹框是常识判断，未在本机实测**；按项目约定，实测钥匙串前要先向用户说明会弹什么、征得同意。
- Antigravity：读它自己的文件，不碰钥匙串。
- Cursor：Windows 用 DPAPI，不弹框。**macOS 上读 Cursor 的 `Cursor Safe Storage` 钥匙串条目，属于别的应用的条目，可能弹授权框**（`cursor_token.rs:43`）。建议：后台口径下 Cursor 在 macOS 上**只在上次前台读取已经成功过**（说明用户已授权过「始终允许」或令牌是明文）时才续取，从不由后台首次触发；这样不会新增弹窗。上次成功与否可由内存里有没有 `token_hash` 判断，重启后清空则等界面或手机下拉第一次触发。
- 不新增「去读 Claude Code 之外的别家凭据」的路径。

### 5.6 是否新增常驻线程（`fuyu-memory` 口径）

**不新增。** 按 `fuyu-memory`「加定时器、轮询、事件」一节逐项评估：

- 常驻页面或窗口：无。
- Rust 后台线程或轮询循环：无新增；定时来源仍是手机桥插件宿主里已有的 60 秒 `schedule`（`runtime.ts` 的 `options.schedule`），只在有手机或推送订阅时才排。已有的 `claude-usage` 线程（`claude_usage/mod.rs:301`）不动。
- 事件 `emit`：沿用 `agents.usageChanged`，只在内容摘要变了时发（`usageDigest`，已实现），符合「只在内容变了时发」。
- 缓存无上限：这几家各一个条目（`HashMap` 的键是固定的几家），无增长。
- 估算：每 60 秒一次进插件宿主的调用加一次内核判断，缓存命中时是几次内存读取，可忽略；5 分钟一次真联网，每次几个 HTTP 请求加（Antigravity）一次进程枚举。**以上是按代码推断，没有量过，实现后按 `fuyu-memory` 的测法在正式构建里量一次**（Mac 用 `footprint`，Windows 用 `scripts/perf/sample-memory.ps1`）。

若选方案 A（内核自己定时），代价：一个 tokio 定时任务或一条线程（线程栈虚拟 2 MiB、常驻约几十 KB，估计值，未量），每个间隔醒一次；5 分钟间隔约每天 288 次，每次含 Antigravity 的进程枚举和最多 6 个域名的请求。它与手机桥监视器重复定时，需要二者协调，建议不选。

### 5.7 默认开还是关，设置项放哪

- **默认开**，但只覆盖「已有登录或密钥」的家（上文 5.1），且仅在有手机连着或开了额度推送时才发生。理由：这是对 E113.19.39 / `f864085fd` 已有行为的收紧（现在每分钟，改后 5 分钟加退避），不是新增外连；默认关会让用户觉得手机上没有数据。
- Cursor 的新增条件（手机桥设置打开）**默认关**，因为它读别的应用的令牌。
- 设置项：
  - 总开关「手机在后台也刷新各家额度」放在用量环的内置插件 `claude-usage` 设置里（`plugins-v3/plugins.yml` 里 `- id: claude-usage` 的 `config`，键如 `backgroundRefresh`，默认 `true`，和默认值相同的不写；`features/claude-usage/usageConfig.ts` 的 `USAGE_CONFIG_DEFAULTS` 同步加默认值）。内核已有 `builtins::config("claude-usage")`（`host_usage.rs` 的 `read_extra_usages` 在用），读取方式现成。
  - 手机桥设置页在「额度推送」旁加一行说明和跳转，不另存一份。
  - 设置改后 `pnpm settings:index`（项目约定）。

## 6 联网与隐私影响

按现状（每分钟）与建议（5 分钟加退避）对比；**以下域名均来自代码，未逐家抓包核实**。

| 家 | 域名 | 带什么 | 触发前提 |
|---|---|---|---|
| Antigravity | `daily-cloudcode-pa.googleapis.com`、`cloudcode-pa.googleapis.com`（本地接口优先，不出本机）| 保存的令牌（Antigravity 自己的） | 手机连着或开了额度推送，本机有 Antigravity 登录 |
| Cursor | `api2.cursor.sh` | Cursor 登录令牌 | 同上，且用量环或手机桥设置打开了 Cursor |
| GLM | `open.bigmodel.cn` 或 `api.z.ai`（由密钥来源决定）| 保存的或配置里的 API Key | 同上，且有密钥 |
| Kimi | `api.kimi.com` | 同上 | 同上 |
| 中转站 | `openrouter.ai` 或用户填的中转站地址 | 保存的 Key | 同上，且存了 Key |
| DeepSeek Harness | `api.deepseek.com`、`platform.deepseek.com` | DSH 本地凭据 | 同上，且本机有 DSH 凭据 |

新增的后台外连：**没有新的域名**。这些域名现在已经因为界面轮询和手机监视器被访问。变化是：次数下降、失败后退避、凭据失效后不再每分钟重试。唯一新增：Cursor 对「手机在、界面没开过」的情形将被取一次（受设置约束）。

用户怎么知道和关掉：

- 设置里的总开关（5.7）用一句话写明「手机连着或开了额度推送时，每隔几分钟用你已保存的登录或密钥向各家官方接口查额度」，列出家名。
- 用量环和手机桥已有的「只显示哪几家」不等于不联网：隐藏的家现在仍会取（`prefs.hidden` 只影响显示，`host_usage.rs` 的 `read_extra_usages` 不看 `hidden`）。建议后台口径跳过被用户在手机或电脑上隐藏的家，这一点要在实现里补，见拍板点 4。
- 现有的外连说明文档要补：`docs/architecture/data-storage.md` 里 Antigravity、Cursor、中转站、DeepSeek、WorkBuddy 的用量缓存目前没有行，实现时一并补上；有隐私说明页的话同步（`docs/` 下未检索到集中的外连清单，**未核实**，实现时再查）。

## 7 对契约的影响

- Tauri 命令：不变（`get_antigravity_usage`、`get_cursor_usage`、`get_plan_usage`、`get_hover_usage` 签名和返回结构都不动）。
- host_service：`agents.usage` 的参数（`refresh?: boolean`）和返回（`AgentUsages`）不变；不改 `#[host_service]` 就不需要 `pnpm gen:rust-types`。如果为 5.3 的「返回过期数据」加字段，必须是可选字段并重新生成类型。
- 手机协议：`agents.usage`、`agents.usageChanged`、`agents.quotaAlert` 不变（`mobile-agent-protocol.md` 第 419 行起）。老手机 App、老手机桥、老浮屿的组合不受影响：行为变化只在电脑内核一侧，数据形状不变，缓存更旧时现有 `stale` 标注已经生效。
- 设置键：新增 `claude-usage` 插件配置键 `backgroundRefresh`；旧版本没有这个键时按默认 `true` 处理，不需要迁移。
- 对外契约清单里的 `localStorage` key、窗口 label、数据目录文件名：无变化。

## 8 分步实现与测试

0. **先验证 Q-49 现状**（不写代码）：用假电脑（`scripts/mobile/fake-desktop.mjs`、`scripts/mobile/fake-desktop/`）只能造手机侧的数据，造不出内核的缓存；真正的内核路径要在一台电脑上：清空缓存（重启岛）、不打开用量环面板、手机连上，看 `agents.usage` 的 `extra` 里有没有 Antigravity、GLM、Kimi。这需要真机，按项目约定由 AI 在两台真机上测，同台只一个会话、测完还原；Mac 上的 Cursor 钥匙串行为要先向用户说明会弹什么再测。
1. **内核：节奏与退避**（`claude_usage/` 下各家的 `read`）。抽一个小的退避状态（成功清零、失败翻倍、上限 60 分钟、凭据类错误停联网），每家复用；非强制读取走 5 分钟，强制读取保持 10 秒（Cursor 60 秒）。已有的每家 `*_tests.rs`、`cache_tests.rs` 里补：成功后 5 分钟内不联网、失败后按退避、凭据错误不重试、强制读取绕过退避。
2. **内核：Cursor 条件与「过期仍可用」**（`host_usage.rs`）。`cursor_task` 按 5.1/5.5 改条件；`refresh` 为真且无缓存时也要取（修第 2 节指出的缺口）；后台口径返回过期数据的上限放宽。`host_usage_tests.rs` 补对应用例，包括「用户在用量环里隐藏了某家就不取」。
3. **设置项**：`claude-usage` 的 `backgroundRefresh`（`usageConfig.ts` 默认值、设置界面一行文案中英文、`pnpm settings:index`）。
4. **手机桥**：只需在手机连上首次读取时接受「先给缓存再等后台更新」；若这一步要改手机桥，升版本并更新 `CHANGELOG.md`（遵循官方插件流程，改前加载 `fuyu-official-plugin` skill）。协议文档只在行为描述处补一句。
5. **文档**：`data-storage.md` 补缺的缓存行；`mobile-agent-protocol.md` 的「AI 用量与额度」一节补节奏说明；本文 `status` 改为 `implemented`。
6. **量内存与外连**：正式构建里，手机连着 30 分钟，前后对比联网次数（日志里数各家请求数）和进程内存，写进 `docs/investigations/performance/` 对应文件（`fuyu-memory`「量内存」一节）。

测试方法（遵守项目约定，不在本机跑 cargo）：

- Rust 单测：`pnpm heavy -- cargo test --manifest-path src/desktop/tauri/Cargo.toml -p fuyu-kernel claude_usage` 和 `... agent_status::host_usage`，一律转远程。改了只在 macOS 编的代码（`cfg(target_os = "macos")`，如 Cursor 钥匙串路径）则提交前在 Mac 上跑一次 `FUYU_HEAVY_REMOTE=off pnpm heavy -- cargo clippy --manifest-path src/desktop/tauri/Cargo.toml -p fuyu --all-targets -- -D warnings`。
- 提交前 `pnpm test:changed`；开发中不跑全量。
- 手机侧：`tests/unit/mobile/` 里已有 `mobile-agent-usage-prefs.test.mjs` 一类用例，改手机桥时补；假电脑的 usage 场景用来验证「某家被后台刷新后手机收到 `agents.usageChanged`」。
- 退避和时钟相关的测试用注入的 `now`（各家 `cached_with(now, ...)` 已有这种写法）而不是真等。

## 9 需要用户拍板的点

1. **要不要做方案 A（内核自己定时，不管手机连没连）？** 推荐：不做，选方案 C。理由：没人看的时候联网和唤醒是纯成本；额度推送要靠手机桥监视器发现变化，它本来就按订阅者在跑。
2. **界面的数字允许滞后到 5 分钟吗？** 推荐：界面保持不超过 60 秒的强制读取口径，只把手机和推送口径放慢到 5 分钟加退避；这样岛上体验不变，改动只影响手机连着的联网频率。
3. **Cursor 要不要在手机连着时自动取？** 推荐：默认关，设置里单独打开；macOS 上只续命已经成功读取过的，不由后台首次触发，避免新增钥匙串弹窗。
4. **用户在手机或电脑上隐藏的家，后台还要不要联网？** 推荐：不联网（隐藏即不需要）；现在会联网，这是对现状的一处收紧。
5. **默认开还是关？** 推荐：总开关默认开（只作用于已有登录或密钥的家，次数比现在少），Cursor 一项默认关。
6. **后台口径可返回「过期数据」的上限？** 推荐 6 小时，手机端用现有 `stale` 标注；用户若更想「宁可没有也别显示旧数」，改为 15 分钟（即现状）。

## 10 发现的不在本任务范围里的问题

- `data-storage.md` 缺 Antigravity、Cursor、WorkBuddy、DeepSeek、中转站用量缓存的登记行（只有 GLM/Kimi 和 Claude/Codex）。
- 现在失败结果和限流结果同样只缓存 60 秒，没有退避；凭据失效时每分钟还会带旧令牌访问服务端（第 3 节），这是现状问题，不依赖是否采纳本方案，建议单独记一条。
- `usage_for_host` 里 `refresh` 为真时 Cursor 在「没缓存、用量环没开」时仍返回空（第 2 节），属于现有逻辑缺口，手机下拉刷新也取不到 Cursor。
- 手机桥监视器在「手机没连着、开了额度推送」时每 60 秒联网一次，推送用户的岛即便关着也在后台联网；这与默认关的隐私预期可能不符，应在推送设置页说明（本方案的设置项文案顺带覆盖）。
- 本任务文件 `docs/tasks/0-archive/E/E113.19.55.md` 的 scope 和验收写了登记进 `docs/README.md`，按本次要求没有改它，留给提交者决定。
