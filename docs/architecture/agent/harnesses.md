# 各家 AI 代理的接入现状

岛接了二十一家 AI 代理（harness）：Claude Code、Codex、WorkBuddy（国内版和 WorkBuddy AI）、Antigravity、DeepSeek Harness（DSH）、opencode，钩子照抄 Claude Code 的三家 Qoder、CodeBuddy Code、Qwen Code（B48），TRAE、TRAE CN（B29），ZCode（B53）、Kimi Code（B52）、MiMo Code（B54）、Grok CLI（B57）、GitHub Copilot CLI（B55）、Droid（B58）、pi（B71）、Cursor（编辑器 Agent）、豆包桌面端（B109）和 Hermes（B109），另支持通用的第三方代理文件与会话目录接入（`third_party.rs`，B71）。除 Claude Code 和 Codex 外，各家与通用第三方各有一节在后面。这张表记每家有哪些形态、数据在哪，以及每项功能做到哪一步。改了哪家的哪一项，就在同一个提交里改这里。接入新的一家或给已有功能扩一家，按 `.claude/skills/fuyu-agent-harness/SKILL.md` 的清单走。

各家要声明哪些东西、以后怎么改成描述文件，见 [Agent 接入协议](harness-protocol.md)（B76）。Qoder、CodeBuddy、Qwen Code 已经只有描述文件 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/harnesses/<id>.json`，由 `build.rs` 生成模块（B77）。

核对日期：2026-12-01（按 `main` 上的代码）。这份文档是各家接入细节的唯一来源：[agent-status-hooks.md](../../features/agent-status-hooks.md) 只写用户看得到的行为并链到这里，[contracts.md](../contracts.md) 只记对外契约（文件路径格式、标记格式、命令），每项功能在 Windows / macOS 上做到哪一步只记在 [platforms.md](../platforms.md)。各家的调研和来源见 [agent-harnesses.md](../../research/agent/agent-harnesses.md)。标「未实测」的项都列在实测清单 #179 里。

## 形态和数据位置

| | CLI | 桌面 App | IDE 扩展 | 几种形态是不是一套数据 | 岛读哪里 |
|---|---|---|---|---|---|
| Claude Code | 有 | 有（Code 页、Cowork） | VS Code | CLI、VS Code 扩展、SDK 共用 `~/.claude`（会话里的 `entrypoint` 区分）；App 的 Code 页正文也写在 `~/.claude/projects`（`entrypoint` 是 `claude-desktop`），App 另在 `<Claude 数据目录>/claude-code-sessions/<组织>/<账号>/local_<id>.json` 存标题、模型、档位（按 `cliSessionId` 对上）；Cowork 每个会话一个独立的 `.claude`，不读 `~/.claude/settings.json` | `~/.claude/projects`、`~/.claude/sessions`；Code 页的 `local_*.json`（只取标题、模型、档位，`claude_desktop.rs`）；Cowork 不读 |
| Codex | 有 | 有 | VS Code | 共用 `~/.codex`（或 `CODEX_HOME`），形态看会话的 `originator`（`session_host.rs`）；2026-11-12 起历史迁进 sqlite，老会话的 rollout 文件已不在 | `~/.codex/state_5.sqlite` 的 `threads` 为主（只读，`codex_threads.rs`），列出的 rollout 照旧读；rollout 已不在的会话读 `thread_history_1.sqlite`；`session_index.jsonl` 的名字；库不在或表不对时退回只扫 `~/.codex/sessions` 最近两天 |
| WorkBuddy | 无 | 有（国内版、WorkBuddy AI） | 无 | 只有桌面版；国内版 `~/.workbuddy`、WorkBuddy AI `~/.workbuddy-ai`（应用启动 CLI 时把 `WORKBUDDY_CONFIG_DIR` 设成它）都读，格式相同，显示成同一家（B49） | `~/.workbuddy/projects`、`~/.workbuddy/sessions`、`~/.workbuddy-ai/projects`、`~/.workbuddy-ai/sessions` |
| Antigravity | 有（`agy`） | 有 | 有（IDE） | 三种共用钩子配置（浮屿写在自己的插件目录 `~/.gemini/config/plugins/fuyu/`，B121）；CLI 另有 `~/.gemini/antigravity-cli/settings.json`（`statusLine`）；数据目录分开（`antigravity`、`antigravity-ide`、`antigravity-cli`），程序：IDE 是 `Antigravity IDE.exe` / `Antigravity IDE.app`，2.0 和改名前的旧版是 `Antigravity.exe` / `Antigravity.app` | 钩子存下的输入 `agent-antigravity/`、`<数据目录>/annotations/<id>.pbtxt`（标题与归档状态）、`antigravity-statusline.json`（CLI 状态栏上下文窗口快照）及钩子指出的 `transcript_full.jsonl`（首句兜底、子代理跳过、最近回复、当前工具、上下文 token 与模型）；远程镜像同步 `.fuyu/agent-antigravity/`、`.gemini/antigravity-cli/annotations/` 与 `.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript*.jsonl` 首尾 |
| DSH | 无（Node 程序，能跑在服务器上） | 有（官方版、anywhere-labs 的 DSH Desktop / Beta / NEXT、dshed 等） | 无 | 几处存储按会话 id 合并，新的为准；分不出会话属于哪个桌面版 | 投影检查点，按顺序找这些目录：`DSH_HOME`、`DSH_DESKTOP_NEXT_HOME`（`~` 开头会展开，相对路径不读）；`~/.dsh`、`~/.dsh-beta`、`%APPDATA%\dsh-desktop\harness`；dshed 的 `<AppData>\dshed\dsh`；DSH NEXT、DSH Desktop Beta、DSH Desktop 在应用里选的目录（读它们 `<AppData>` 下的指针文件）。`<AppData>` 在 macOS 上是 `~/Library/Application Support` |
| opencode | 有（`opencode`，2.x 起 TUI 是后台服务的客户端） | 有（Electron，OpenCode） | VS Code（开终端跑 TUI） | 2.x 几种形态共用一个后台服务（`~/.local/state/opencode/service.json`）和一个库；1.x 没有后台服务 | `~/.local/share/opencode/opencode.db`（`XDG_DATA_HOME`、`OPENCODE_DB` 优先），只读打开；2.x 读 `session_v2`/`session_message`/`session_part`，1.x 读 `session`/`message`/`part`，同一 id 以 2.x 为准 |

远程（SSH）只考虑有 CLI、能在 Linux 服务器上跑的形态：Claude Code、Codex、Antigravity CLI、DSH。Antigravity 官方写的 glibc ≥ 2.28 是给 App 和 IDE 的，CLI 的要求没写，未核实；安装脚本另有 musl 版的包。WorkBuddy 没有 CLI、无头版或服务器版，不做远程。opencode 有 Linux CLI，但会话在 sqlite 里，现在的拉取脚本拉不了，还没做。

## 功能矩阵

✓ 已做，◐ 部分，✗ 没做，— 不适用。括号里是跟进的 issue。

| 功能 | Claude Code | Codex | WorkBuddy | Antigravity | DSH | opencode |
|---|---|---|---|---|---|---|
| 会话列表、标题、品牌图标 | ✓ | ✓ | ✓ | ✓ 子代理会话、归档会话不列 | ✓ | ✓ 未实测（#179）；子代理会话、归档会话不列 |
| 设置里单独显示 / 隐藏 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| 「安装/修复」装钩子 | ✓ | ✓ | ✓ 开始、结束、等授权、审批，未实测（#179） | ✓ 开始、结束、提问（`ask_question` 的 `PreToolUse` / `PostToolUse` 只观察，回 `{}`，不装审批钩子） | ✓ 生成零依赖 Cordis 插件 `dsh-plugin/`（B72.1），尚无自定义 `cordis.patch.yml` 时自动写入挂载项，否则给出挂载片段，未在真岛实测（#179） | ✓ 1.x 插件 `plugin/fuyu-island.js`（opencode 配置目录下），只管等你和审批；2.x 不用，靠后台服务的 HTTP 接口 |
| 状态灯卡片的一行、钩子是否装好 | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ 没有状态灯；后端已报插件状态（absent / notInstalled / outdated / current），设置页不显示、插件过期也不提示 |
| 改名后自动重装钩子 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ 1.x 插件 |
| 运行中 / 完成亮灯 | ✓ | ✓ | ✓ 未实测（#179） | ✓ | ✓ 挂了 `fuyu-island` 插件后实时亮灯（没挂只靠会话数） | ◐ 2.x 读 `time_busy`/`time_idle`/`idle_outcome`，1.x 和 2.2 之前的 2.x 从最后一条消息推断；状态灯只靠会话数 |
| 「等你」 | ✓ | ✓ | ✓ 未实测（#179） | ◐ 只有提问（`ask_question`，B118），没有等授权事件；未真机实测（#1938） | ✓ 装了插件时，提问一出现就算（B102，不管阻塞版还是限时版提问），岛上审批挂起时也算，未实测（#179）；没装插件只认检查点里打开的限时版提问 | ◐ 2.x 后台服务在跑时、1.x 装了插件时 ✓，未实测（#179）；`--standalone`（2.x）✗，私有服务的地址和密码拿不到 |
| 在岛上审批 | ✓ | ✓ | ✓ 允许 / 拒绝，未实测（#179） | ✗ 只有 `PreToolUse` 没有 `PermissionRequest`，挂它会拦住 TURBO 模式和只读命令且存在 fail-closed 风险（2026-11-24 移除） | ✓ 原生插件监听 `approval/request`（允许 `allowed-once` / 拒绝 `rejected` / 交回 `next()` / 取消联动，B72.1），未在真岛实测（#179） | ◐ 2.x 和 1.x（插件）允许一次 / 拒绝 / 交回终端，不做「总是允许」，未实测（#179）；`--standalone` ✗ |
| 在岛上回答提问 | ✓ | ✗ `request_user_input` 不经过钩子（B100.7） | ✗ | ✗ 钩子只有 `PreToolUse`，`AskQuestion` 答不了 | ✗ 能做没做，只提醒（B102），见下面「提问」 | ◐ 1.x 插件答 `question` 工具（B100.7），未实测（#179）；2.x ✗ |
| 会话卡片：模型、推理强度 | ✓ | ✓ | ◐ 只有模型 | ◐ 推理强度只有 CLI（从模型名后缀拆） | ✓ 存档第 2、3 版（#397） | ✓ |
| 会话卡片：权限模式 | ✓ | ✓ | ✗ 会话文件里没有 | ✗ 钩子输入没有 | ✓（#397），未实测（#179） | ◐ 只认「计划」，未实测（#179） |
| 会话卡片：待办 | ✓ | ✓ | ◐ `TodoWrite`，未实测（#179） | ✗ 没有待办工具 | ✓（#397） | ✓ 未实测（#179） |
| 会话卡片：当前工具 | ✓ | ✓ | ✓ | ✓（#397） | ◐ 只有工具名，存档不带参数 | ✓ 未实测（#179） |
| 会话卡片：上下文 token | ✓ | ✓ | ✗ 只见到积分，要 Windows 样本 | ✓（#397） | ✓ | ✓ 未实测（#179） |
| 会话卡片：上下文占用（细进度条加百分比，B100.4） | ✓ 会话 JSONL 最后一次调用的输入侧 token（input + cache_creation + cache_read，和 statusline 的 `used_percentage` 同口径）÷ 窗口；窗口取 statusline 快照的 `context_window_size`（快照的 `session_id` 是这条会话时），否则按模型 id 查表（Opus / Sonnet 4.6 起、Haiku 5、Fable / Mythos 是 1M，更早的 200K，`[1m]` 后缀算 1M），表外模型不显示 | ✓ `token_count` 的 `last_token_usage.total_tokens` 和 `model_context_window`，按 Codex 界面「context left」的算法扣 12000 基线 | ✗ | ✓ 转录最后一次 `PLANNER_RESPONSE` 的输入侧 token（`input_tokens + cache_read_tokens`，`CHECKPOINT` 压缩后若尚无新一轮调用则暂空）÷ 窗口；窗口优先取 `agy` CLI `statusLine` 快照（`antigravity-statusline.json` 的 `context_window_size`，`conversation_id` 对上时，转录暂无 usage 时也兜底 `current_usage`），否则按该次调用的 `model`（退回钩子 `modelName`）查表（Gemini 2.5 / 3.x / 4 为 `1,048,576`，Claude 复用 Claude 表，表外模型不显示）；SSH 远程同步镜像转录首尾同样计算 | ✗ | ✗ |
| 判断会话已退出 | ✓ | ✓ | ✓ Windows 认 `WorkBuddy.exe`、`WorkBuddyAI.exe`、`WorkBuddy AI.exe` 和 5.12.1 起的 `WorkBuddy-app.exe`、`WorkBuddyAI-app.exe`，Mac 按 bundle id `com.workbuddy.workbuddy-ai`、国内版 `com.tencent.workbuddy.mac`（旧候选 `com.tencent.workbuddy` / `com.workbuddy.workbuddy` 也认） | ✗ | ✗ | ◐ 只有 2.x：`service.json` 的 pid 不在了就记为已退出；1.x 只靠 10 分钟超时 |
| 点会话跳过去 | ✓ 终端（含 Ghostty、WezTerm、`tmux`） / 编辑器标签；Claude 桌面版 Code 页的会话发 `claude://claude.ai/epitaxy/local_<id>` 打开那一条再切窗口（A20，#1016；按 `cliSessionId` 在桌面版记录里找 `local_` id，找不到退回只到窗口；Mac 上用 `open` 发链接实测过，岛上点和 Windows 未实测，A19） | ✓ 终端 / 编辑器标签；Codex 桌面版只到窗口并提示 | ✓ 打开那条会话（A17，#963；A15，#852）：发 `workbuddy://`（国内版）或 `workbuddy-ai://chat/<会话 id>`，并经 `~/.workbuddy*/sessions`（含 `WORKBUDDY_CONFIG_DIR`）追父进程链，多窗口按目录与标题评分（`workbuddy`、`workbuddyai`、`workbuddy ai`）；没有会话文件或链接打不开时退回窗口：Windows 上放宽目标进程空标题或隐藏主窗口恢复并前置，仍未命中时重唤进程并写 `agent-focus.log` 候选窗口摘要，找不到时提示没打开或收在托盘（A16，#862）。Mac 上 WorkBuddy AI 实测过，Windows 和国内版未实测（A19） | ✓ 2.0 桌面版按 `session_id` 直接切到那条对话：2.35 仍无对话级 `antigravity://` 链接，但经无障碍树（Mac 启用 `AXManualAccessibility` 读 `AXWebArea` / 侧边栏 `AXLink` 并 `AXPress`，Windows 经 UIA 读 `Document` / `Navigation` 内的 `Hyperlink` 并 `Invoke`）比对 `/c/<会话 id>` 直接切过去（当前已停在该会话的窗口优先置顶，侧边栏或项目折叠时先展开），找不到或无权限时退回只到窗口并提示；IDE 与 CLI 照旧按 `transcriptPath` 挑程序（`antigravity`、`antigravity ide`、`antigravity-ide`，CLI 走终端匹配）与文件夹窗口（A10，#646）。Mac 上 Antigravity 2.35.0 实测通过，Windows UIA 未实测 | ◐ 只到窗口并提示 | ◐ 桌面版在跑就到 OpenCode 窗口并提示，否则按目录 / 标题找终端 |
| 回复标记 | ✓ 本机和远程都写 `CLAUDE.md`，远程未在服务器实测（#179） | ✓ 本机和远程，远程未实测（#179） | ✓ 未实测（#179） | ✓ 未实测（#179）；远程只有 CLI（远端有 `~/.gemini/antigravity-cli` 时），未实测（#179） | ✓ 本机和远程，远程未实测（#179） | ✓ 未实测（#179）；远程 ✗ |
| 用量环 | ✓ | ✓ | ◐ 悬停显示已用积分和本地记下的套餐名（读 `storage/skeleton/account-snapshot.json`，B75）；剩余额度只有登录态接口，令牌被 WorkBuddy 加密，不读、不画圆环（B25、B75）；读不到的地方给「查看积分」，打开官方用量页（B130）；国内版另外经本机的 WorkBuddy 读可用积分，默认开、能关（B132） | ✓ 同心双环（Gemini 5h / 7d，悬停附带 3p 5h / 7d；内部接口失效时提示，B25） | ◐ 悬停显示钱包余额（不画圆环，B25） | ✗ 只有 OpenCode Go 订阅有额度窗口，未接（#170） |
| Agent 页额度行 | ✓ | ✓ | ◐ 写今日和 7 天已用的积分，选「剩余」时写明读不到余额（B90、B129） | ✓ | ◐ 写钱包余额（B90） | ✗ |
| SSH 远程会话 | ✓ 含远程钩子 | ◐ 只读会话 | — 只有桌面版 | ✓ CLI 的会话和运行中 / 完成（远程「安装/修复」装状态钩子，不做远程审批），未在服务器实测（#179）；远程会话不显示「等你」 | ✓ 会话和三态，没有钩子和审批，未在服务器实测（#179） | ✓ 会话和三态（远端用 `sqlite3` 或 `python3` 把时间窗内的会话抽成小库再拉回），没有插件、审批和回复标记，未在服务器实测（#179） |
| cc-connect | ✓ | ✓ | ✗ 未调研 | ✗ 未调研 | ✗ 未调研 | ✗ 未接（cc-connect README 说支持 OpenCode） |
| 手机推送的详情、接管命令 | ✓ / ✓ | ✗ / ✓ | ✗ | ✗ | ✗ | ✗ |
| 只读桌面 App 的会话 | ◐ Code 页 ✓（正文本来就在 `~/.claude/projects`，标题、模型取 App 里的），Windows 当前版本待复测（#179）；Cowork 不列（独立的 `.claude`，钩子不生效） | ✓ 共用存储；`state_5.sqlite` 列出前几天开的会话，迁移后 rollout 不在的旧会话也列（没有工具、待办、上下文） | ✓ | ◐ 没实测（#179） | ✓ | ✓ 共用库，未实测（#179） |

开发版（`pnpm tauri dev`）读正式版的 Agent 状态；「安装/修复」装的是正式版的钩子（脚本进正式数据目录，审批用正式版的端口和 token，B65），和正式版点的一样；「清除状态」不显示。

## 回复标记写哪个文件

打开「回复状态标记」后，岛在下表的文件末尾追加一段 `<!-- fuyu: reply marker v5 -->` … `<!-- /fuyu: reply marker -->`（标记格式和命令见 [contracts.md](../contracts.md)）。这张表按 `src/desktop/tauri/src/agent_status/reply_marker.rs` 的 `PROMPT_FILES` 写，每家的路径在自己模块的 `prompt_files` 里（Qoder、CodeBuddy、Qwen Code 在描述文件的 `promptFiles`）；改了哪家的路径就在同一个提交里改这张表。所在目录不存在（没装这家）就不写、不建目录。环境变量只认绝对路径。

| 代理 | 本机 | SSH 远程（`remote_reply_marker.rs`） |
|---|---|---|
| Claude Code | `$CLAUDE_CONFIG_DIR/CLAUDE.md`（默认 `~/.claude`） | 同左 |
| Codex | `$CODEX_HOME/AGENTS.md`（默认 `~/.codex`） | 同左 |
| WorkBuddy | `$WORKBUDDY_CONFIG_DIR/CODEBUDDY.md`；没设时 `~/.workbuddy`、`~/.workbuddy-ai` 里存在的各写一份 | — 只有桌面版 |
| Antigravity | 浮屿插件的 `~/.gemini/config/plugins/fuyu/rules/AGENTS.md`（有 `~/.gemini/antigravity`、`antigravity-ide` 或 `antigravity-cli` 时；B121 起，旧版写在 `~/.gemini/GEMINI.md` 的块在升级、开关或修复时移走） | 远端有 `~/.gemini/antigravity-cli` 时写同一个插件文件，远端 `~/.gemini/GEMINI.md` 里的旧块删掉 |
| DSH | 岛读的每个 DSH 家目录下的 `AGENTS.md` | `~/.dsh`、`~/.dsh-beta`、`$DSH_HOME` 下的 `AGENTS.md` |
| opencode | `$XDG_CONFIG_HOME/opencode/AGENTS.md`（默认 `~/.config/opencode`） | ✗ |
| Qoder | `~/.qoder/AGENTS.md` 和 `~/.qoder-cn/AGENTS.md`（`QODER_CONFIG_DIR`、`QODERCN_CONFIG_DIR` 优先） | ✗ |
| CodeBuddy Code | `~/.codebuddy/CODEBUDDY.md`（`CODEBUDDY_CONFIG_DIR` 优先） | ✗ |
| Qwen Code | `~/.qwen/QWEN.md`（`QWEN_HOME` 优先） | ✗ |
| TRAE / TRAE CN | ✗ 个人规则文件的路径官方没写 | — |
| ZCode | `~/.zcode/AGENTS.md` | ✗ |
| Kimi Code | `$KIMI_CODE_HOME/AGENTS.md`（默认 `~/.kimi-code`） | ✗ |
| MiMo Code | `<配置>/AGENTS.md`（默认 `~/.config/mimocode`，`XDG_CONFIG_HOME`；设了 `MIMOCODE_HOME` 是它下面的 `config/`） | ✗ |
| Grok CLI | `~/.grok/rules/fuyu-island.md`（`GROK_HOME` 优先；岛独占的文件，Grok 总会读 `rules/*.md`） | ✗ |
| GitHub Copilot CLI | `$COPILOT_HOME/copilot-instructions.md`（默认 `~/.copilot`） | ✗ |
| Droid | `$FACTORY_HOME/AGENTS.md`（默认 `~/.factory`） | ✗ |
| pi | `$PI_CODING_AGENT_DIR/AGENTS.md`（默认 `~/.pi/agent`） | ✗ |
| Cursor | ✗ 没有确认过可以独占、又不会盖住用户规则的用户级规则文件 | — |
| 豆包桌面端 | ✗ 桌面端无公开用户级规则文件 | — |
| Hermes | ✗ 无约定用户级规则文件 | — |

文件里其他内容不动；软链顺着写进目标，几家指向同一份文件时只写一段，悬空链接报错不动。各家读会话时在最后一条回复末尾认这个字符：各家的转录或会话文件（Claude Code、Codex、WorkBuddy、兼容层三家、Grok、Copilot、Droid、pi、Kimi Code、Cursor、TRAE）、Antigravity 钩子指出的转录、DSH 的 `turnOutline`、opencode 的库（ZCode、MiMo 复用同一读取器）。Claude Code、Codex 以外各家还没在真机上核对过标记的写入和识别（#179）。

## 为什么后来的几家缺得多

Claude Code 和 Codex 是最早接的，很多地方曾把「代理」写死成这两家，后来的几家起初只接进了会话列表。B31（#358）起，这些地方都改成按一份代理列表走，缺的功能不再是「写死漏了」，而是这一家在列表里还没声明那项能力：

- **Rust**：`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/harness.rs` 的 `HARNESSES`。每家在自己的模块里声明一个 `HARNESS`（`codex.rs`、`claude_code.rs`、`workbuddy.rs`、`antigravity.rs`、`dsh.rs`、`opencode.rs` 等），字段是这家有的能力：`hooks`（`Hooks { install, check, uninstall }`：怎么装、怎么判断装没装、怎么无损移除浮屿受管项；本机没有这家时 `check` 返回 `absent`，`uninstall` 只清浮屿受管条目/标记块/独占插件文件而不新建空配置或改动用户的其他钩子，B73.1）、`status_light`（状态灯的标记文件，快照 `agent-status.json` 里有这一家的键）、`sessions`（不走 JSONL 扫描的会话读取，本机和远程镜像两条路都会调，`ScanRoots::local_app_dir` 为空表示在读镜像）、`remote`（SSH 远程要拉的会话文件，同时决定 `mirror_path` 白名单和 `external.rs` 收的 `agent` 字段；`checkpoint_dirs` 里的 `.json` 整份拉取，不超过 512 KB）。安装/修复、移除钩子（`uninstall_agent_status_hooks`）、Windows 卸载前清理（`cleanup_for_app_uninstall`）与重装恢复（`restore_hooks_after_reinstall`，读 `uninstalled-hooks.json`）、改名后的重装、钩子状态、快照、清除状态都遍历这份列表；命令钩子包裹脚本存在性守卫、外部 JS 插件先校验家目录存在，脚本被手动删除后静默退出 0 且不重建 `~/.fuyu`（B73）。回复标记的提示词文件在 `reply_marker.rs` 的 `PROMPT_FILES`，每家的 `prompt_files` 写在自己的模块里，测试保证它和 `HARNESSES` 一致。
- **前端**：`src/desktop/ui/features/agent-status/agents.ts` 的 `AGENTS` 表写每家的名称和能力，`SessionProvider`、`AgentProvider`（有状态灯的）、`RemoteProvider` 从表里推出来；图标在 `AgentProviderIcon.tsx`。设置里「显示哪些 Agent」按 `AGENT_PROVIDER_LABELS` 生成，隐藏的存在 `agentHiddenProviders`，新加一家不用加设置字段。
- **仍按家写的**：审批的 `Agent` 枚举（`agent_approval/decision.rs`，现在有六家；加一家要加一个枚举值、`path` 的一个分支、答复格式和 `AGENTS` 一项；opencode 2.x 的审批不走钩子，由 `agent_approval/opencode.rs` 轮询后台服务、经 `external.rs` 进队列；1.x 由插件 `hooks/fuyu-opencode-plugin.js` POST 到 `/opencode/permission`；提问另有 `question_path`：Claude Code 的 `/claude/ask-user-question`，opencode 和 MiMo 插件的 `/opencode/question`、`/mimo/question`，ZCode 的 `/zcode/ask-user-question`，B100.7）、Claude Code 和 Codex 的 JSONL 会话扫描（`session_scan.rs`）、`hooks/` 里的钩子脚本（running、status、approval 认五家）、远程钩子（`remote_setup.rs`，只有 Claude Code 和 Antigravity）、cc-connect 的配置（`cc_connect/config_file.rs`）、推送接管命令（`push/pushText.ts`）、用量环。
- **不按家写的提问**：MCP 工具 `ask_user`（C190.4，2026-12-01 起）让任何支持 MCP 的代理在岛上向用户提问并等答案，不用装钩子，也不进审批的 `Agent` 枚举：`fuyu mcp` 转成本机接口的 `POST /v1/ask`，岛上排在审批队列后面，用审批卡同一套外观。图标按 MCP 客户端名猜（`asks/askModel.ts` 的 `askProvider`，认不出的用通用机器人图标）。见 [local-api.md](../../features/local-api.md)「向用户提问」。

接一家新代理：写它自己的模块并声明 `HARNESS`，在 `HARNESSES` 里加一行，前端 `AGENTS` 加一行、`AgentProviderIcon.tsx` 加图标。之后给它补哪项能力，就在它的 `HARNESS` 里填哪个字段，不用改中心文件。

## WorkBuddy（B23.2、B37、B49）

腾讯的 WorkBuddy 桌面版，id `workbuddy`。代码在 `workbuddy.rs`、`workbuddy_focus.rs`。国内版（`~/.workbuddy`）和 WorkBuddy AI（`~/.workbuddy-ai`）会话格式相同，都读，显示成同一家。只有会话格式用真实文件核对过（5.3.8、5.9.3，2026-11-13）；钩子路径、事件、审批回包按社区实测和 WorkBuddy 源码写（官方文档写的是 `~/.codebuddy/settings.json`）；Windows 上它和 CodeBuddy Code 用同一份执行代码（2.191.6 的 npm 包，优先 Git Bash，没有才用 PowerShell），所以命令写成几种外壳都能跑的形式；钩子还没跟 WorkBuddy 一起跑过（#179）。

| 层 | WorkBuddy |
|---|---|
| 会话 | 两个目录的 `projects/<编码目录>/<会话 id>.jsonl`，按 Claude Code 转录的读法（开头几行和末尾 256 KiB、同一个时间窗）。标题依次取最新的 `ai-title`、会话第一条 `<user_query>`、目录；模型是 `providerData.requestModelName`。用户消息、`function_call`、`function_call_result`、`reasoning` 记录算运行中，助手消息算完成；`status: "incomplete"` 的助手消息算失败，错误是 `Interrupted by user` 的除外 |
| 钩子 | 每个存在的目录写 `settings.json`，Claude Code 格式，每条只写一个 `command` 字符串（不确定 WorkBuddy 认不认 `args`）：`UserPromptSubmit`、`PreToolUse`（`*`）记运行中，`Stop` 记完成，两个 `PermissionRequest` 分别把输入存进 `agent-notifications/workbuddy-*.json`（等你）和跑审批脚本；其余内容不动，不存在的目录不写；钩子状态取两个目录里差的那个。WorkBuddy 只在启动时读这个文件，装完要彻底退出再打开 |
| 岛上审批 | `/workbuddy/permission-request`，回 Claude Code 的 `hookSpecificOutput.decision`；岛上审批关着时提示留在 WorkBuddy |
| 判断会话已退出 | 两个目录的 `sessions/<pid>.json`（`pid`、`sessionId`，同 `~/.claude/sessions`）里都没有这个会话，并且没有哪个版本在跑。Windows 认 `WorkBuddy.exe`、`WorkBuddyAI.exe`、`WorkBuddy AI.exe`、`WorkBuddy-app.exe`、`WorkBuddyAI-app.exe`：5.12.1 起根目录的 `WorkBuddy.exe` 只是启动器，主程序是 `versions\<版本>\WorkBuddy-app.exe`（B130，依据是别的工具的公开源码和反馈，没有真机核对）；Mac 经 LaunchServices 按 bundle id 找到应用，有进程在跑它 `Contents/MacOS/` 下的程序就算在跑（主程序名是通用的 `Electron`）。退出后要几秒到半分钟才算没了。5.3.8 每个会话一条记录，5.9.3 只记宿主进程（`interactive-<pid>`、`prewarm-…`），所以应用开着时它的会话一直列着；两版都装、只开一个时，另一版的会话也不标退出。WorkBuddy AI 的 Mac bundle id 是 `com.workbuddy.workbuddy-ai`，国内版是 `com.tencent.workbuddy.mac`（Homebrew cask 和几个同类工具都这么写，没有真机核对，B130）；原来猜的 `com.tencent.workbuddy` / `com.workbuddy.workbuddy` 留着 |
| 点会话：打开那条会话（A17，#963） | 先发 `<scheme>://chat/<会话 id>`：`~/.workbuddy` 下的会话用 `workbuddy`，`~/.workbuddy-ai` 下的用 `workbuddy-ai`；会话 id 取转录文件名，只认字母、数字和 `-`。WorkBuddy 自己注册了这个 scheme（`setAsDefaultProtocolClient`），没开时链接会启动它，窗口关了会重新打开，Windows 上经 `second-instance` 交给正在跑的实例。链接发出就算命中：不出「只到窗口」提示，3 秒内窗口没出来（还在启动）也不报找不到（`agent-focus.log` 记 `app-link=sent` / `app-link=failed`）。没有会话文件或链接打不开时退回找窗口。WorkBuddy AI 5.11.4 在 Mac 上试过（三条会话来回切、窗口关着、应用没开），Windows 和国内版没试（A19）；细节见 [workbuddy-open-session.md](../../research/agent/workbuddy-open-session.md) |
| 点会话：找窗口（A16，#862） | 先找正在跑的那个版本的可见窗口，再按所有已知程序名找（`workbuddy`、`workbuddy-app`、`workbuddyai`、`workbuddyai-app`、Mac 上的 `workbuddy ai`；带 `-app` 的是 5.12.1 起的主程序，窗口属于它，B130）。两版在 Windows 上装出来都是 `WorkBuddy.exe`（WorkBuddy AI 5.11.4 的更新程序找的是 `Uninstall WorkBuddy.exe`），`WorkBuddyAI.exe` 是早先记下的，没核实。关窗口会收进托盘，收起的窗口激活不了，所以 Windows 上岛会再启动一次正在跑的那个程序（`WorkBuddy.exe` 或 `WorkBuddy-app.exe`）：WorkBuddy 的单实例处理（`second-instance` → `showOrCreateMainWindow`）会把主窗口显示出来，岛最多等 3 秒再置前（日志记 `wake=shown` / `wake=no-window`）。还是没有窗口时发 `agent-focus-not-found`（`{ provider, sessionId, reason }`），行内说明原因：`notRunning`（没打开）或 `hidden`（收在托盘里没能唤出）。Mac 上整个应用激活，WorkBuddy 会自己显示窗口，没有唤醒这一步。按 Mac 上 WorkBuddy AI 5.11.4 的应用包读出来的，Windows 没试 |
| 用量（B25、B75） | 没有额度窗口，只有每条记录的积分消耗（`providerData.rawUsage.credit`）。设置 → AI Agent → 用量环里打开 WorkBuddy（默认关）后，离线汇总两个 `projects` 目录今天、7 天和累计的积分，写进用量悬停卡片，不画百分比圆环；B75 起卡片和 Agent 页另显示 `storage/skeleton/account-snapshot.json` 里存的套餐名，并说明余额要在 WorkBuddy 的账户里看（B129 起没有套餐名也写；余额来自它的计费接口，令牌被 WorkBuddy 加密，不读）。B130 起 Agent 页和用量总览写「读不到余额」的地方，以及 Agent 页的悬停卡片里，有「查看积分」：用系统浏览器打开 `https://www.workbuddy.cn/profile/plans-usage`（国内版）或 `https://www.workbuddy.ai/profile/plans-usage`（WorkBuddy AI），浮屿不带任何登录信息，也不读结果；用过哪个版本看会话文件在哪个目录（`HoverUsage.editions`），判断不出来时两个都给；浏览器打不开时改成复制网址。收起条用量环的悬停卡片画在岛外、鼠标点不到，仍只有文字。B132（0.4.2-beta.2）起国内版显示可用积分：把查询交给本机正在运行的 WorkBuddy（`~/.workbuddy/wbipc/endpoint.json` 给出的本机管道或 socket），由它用自己的登录去查，浮屿不读登录令牌。只查写死的两个地址（积分汇总、企业用量），只取积分数和套餐名；先验对方的证明再发自己的，还要确认管道另一头是当前用户的进程。只在 Agent 页打开着，或收起条用量环的悬停卡片正显示这一项时才查，5 分钟内用缓存，没开、没登录、连不上 60 秒后再试，其他失败退避到最长 1 小时；岛自己弹出的提醒卡和审批卡不触发；电脑上只留内存，配对的手机随用量加密存一份。选「剩余」时主数字是可用积分，选「已用」时写在悬停卡片里；读不到时写原因，不写 0。开关是设置 → AI Agent → 用量与会话环的「显示 WorkBuddy 可用积分」（默认开）。国际版不读。只用假的管道测过，真账号没核对。代码在 `claude_usage/workbuddy_balance/` |
| SSH 远程 | — 只有桌面版，没有 CLI 或服务器版 |

## Antigravity（B23.3、A10）

Google Antigravity（IDE、2.0 桌面版和 `agy` CLI），id `antigravity`。代码在 `antigravity.rs`、`antigravity_statusline.rs`、`antigravity_focus.rs`、`antigravity_remote.rs`。按官方钩子文档写；2026-11-13 在 Windows 上用 `agy` CLI 1.5.8 跑过钩子（SessionStart、PreInvocation、Stop 都触发，输入字段如下），但没有在岛上看结果，App 和 IDE 没跑（#179）。Mac 上（B67，2026-11-16）用 2.32.1 App 试过：它在插件的 `hooks.json` 之外照旧读 `~/.gemini/config/hooks.json`（别的工具放在 `~/.gemini/config/plugins/` 下的插件组不动），装完后会话在岛上显示标题、模型（`gemini-3.8-flash`，推理强度 high）和运行中的当前工具，`Stop` 后显示完成；Mac 上没试 IDE 和 CLI。

| 层 | Antigravity |
|---|---|
| 钩子 | 写进浮屿自己的 Antigravity 插件 `~/.gemini/config/plugins/fuyu/`（`plugin.json` 和 `hooks.json` 里一个 `fuyu` 组，B121；安装/修复时删掉旧版写在 `~/.gemini/config/hooks.json` 的 `fuyu` 组；用户在 Antigravity 里关掉插件时状态报「已在 Antigravity 里关闭」，浮屿不改 `config.json`），只在 `~/.gemini/antigravity`、`antigravity-ide` 或 `antigravity-cli` 存在时写：`SessionStart`、`PreInvocation` 跑 `fuyu-agent-running.cmd antigravity start\|running`，`Stop` 跑 `… antigravity stop` 和状态脚本（`completed`），`PreToolUse` / `PostToolUse` 只挂 `ask_question`（B118），跑 `… antigravity ask\|answered` 并回 `{}`，只记录、不表态。运行脚本把每次输入存成 `agent-antigravity/<running\|ask\|stop>-*.json`（`answered` 存成 `running`）并设运行标记。存在 `~/.gemini/antigravity-cli` 时，同步接管 `~/.gemini/antigravity-cli/settings.json` 的 `statusLine.command`（转存 `antigravity-statusline.json` 并透传原命令；用户原本没配时设 `stack_with_default: true` 保留内置状态栏；移除钩子时还原或清理） |
| 提问时等你（B118） | Antigravity 调 `ask_question`（参数 `questions[]`，每项有 `question`、`options`、`is_multi_select`）时，`PreToolUse(ask_question)` 存一份 `ask-*.json`，会话进「等你」，当前工具是 `ask_question`、细节取第一个问题，提醒类别和提示音按「提问」走；`PostToolUse(ask_question)` 或之后的 `PreInvocation` / `Stop` 清掉。答案走 Antigravity 自己的 `RespondToAskQuestion` 通道，钩子回传不了，所以岛上只提醒和跳回，不选答。matcher 是否触发、三种形态是否都触发未真机核对（#1938） |
| 不做岛上审批 | 没有 `PermissionRequest` 和 `Notification` 钩子，只有在 Antigravity 自己的策略引擎之前、每次匹配调用都触发的 `PreToolUse`。挂它会拦住只读命令和 `TURBO` 自动执行的会话，岛没开时还有 fail-closed 的风险，所以 2026-11-24 移除了岛上审批（与 Vibe Island、CodeIsland、Clawd on Desk、Ping Island 一致），升级时修复会删掉旧的 `PreToolUse` 条目。2026-12-10 起（B117 / issue #1880）可选装官方实验插件 `@fuyu/antigravity-approval`：它在 `~/.gemini/config/plugins/fuyu-antigravity-approval/` 独立挂 `PreToolUse(run_command)`，只读命令和 `agy` CLI 自己有规则的命令不打扰，其余经 `approvals/v1.submit` 进岛上审批；岛没开、超时、出错一律返回 `{}`，由 Antigravity 自己处理 |
| 会话 | 每个 `conversationId` 一条，取最新一次存下的输入：目录取 `cwd`，没有时取 `workspacePaths` 第一项（CLI 写成 `C:/...`）；标题取 `<数据目录>/annotations/<conversationId>.pbtxt`，没有时依次退到转录里第一条 `USER_INPUT`、还没有转录时的 `lastUserInput`、目录（`lastUserInput` 仍作最近提问）；模型取 `modelName`。已归档（`.pbtxt` 里 `archived:true`）和子代理会话（转录以 `SYSTEM_MESSAGE` 开头）跳过。`running` 算运行中（照常 10 分钟后算超时），`ask` 算等你，`stop` 算完成。最近回复是 `transcriptPath` 指向的转录里最后一条 `PLANNER_RESPONSE`（回复标记从这里认）；上下文占用取最后一条 `PLANNER_RESPONSE` 的输入侧 token（`input_tokens + cache_read_tokens`，遇到更晚的 `CHECKPOINT` 压缩记录时暂空），窗口优先取 `antigravity-statusline.json` 同会话的 `context_window_size`，否则按该条 `model`（退回钩子 `modelName`）查表（Gemini 2.5 / 3.x / 4 为 `1,048,576`，Claude 复用 Claude 表）；同一会话的旧输入和超过一天的输入删掉 |
| SSH 远程（只有 CLI） | 远端有 `~/.gemini/antigravity-cli` 时，远程「安装/修复」写同样的 `fuyu` 组（`SessionStart`、`PreInvocation`、`Stop`，以及只挂 `ask_question` 的 `PreToolUse` / `PostToolUse`），命令是只用 `cat`、`sed`、`mv`、`find` 的内联 `sh`，把输入存成 `~/.fuyu/agent-antigravity/running-<conversationId>.json`、`ask-<conversationId>.json`（提问时，钩子回 `{}`）或 `stop-<conversationId>.json`（每个会话一份，超过一天的删掉）；拉取会话时连同对应的 `~/.gemini/antigravity-cli/annotations/<conversationId>.pbtxt` 以及 `~/.gemini/antigravity-cli/brain/<conversationId>/.system_generated/logs/transcript_full.jsonl`（不存在时退回 `transcript.jsonl`）首尾一起拉回，按本机的读法读出标题、最近回复、当前工具与上下文占用。远程会话只在 Agent 页显示运行中和完成，没有远程审批。CLI 在服务器上的 glibc 要求没核实，没在服务器上跑过（#179） |
| 点会话：IDE 和 CLI | 按会话最新输入里的 `transcriptPath` 挑程序：在 `~/.gemini/antigravity-ide` 下先找 IDE（`Antigravity IDE.exe`、`Antigravity IDE.app`，Linux 上 `antigravity-ide`），在 `~/.gemini/antigravity` 下先找 `antigravity`（2.0 桌面版和改名前的旧版），在 `~/.gemini/antigravity-cli` 下不找程序（CLI 在终端里，走按目录和标题的终端匹配）；没有路径时先试 IDE 的名字，再试 `antigravity`。Windows 上程序有多个窗口时，标题里有会话目录（`workspacePaths` 第一项）的优先；三个名字也算编辑器，程序名没对上时目录匹配照样生效。Mac 上整个应用置前。钩子不记进程号，日志里是 `process=unknown`，并带 `product=ide\|desktop\|cli` 和试过的 `prefer=`。2.0 桌面版按会话切到对话的做法见上面功能矩阵「点会话跳过去」 |
| 用量（B25） | 设置 → AI Agent → 用量环里打开 Antigravity（默认关）后，Gemini 模型画 5 小时 / 7 天同心双环（`--usage-antigravity`），Claude / GPT 的窗口（`3p-5h`、`3p-weekly`）和档位名写在悬停卡片里；卡片照 `agy` 分成 Gemini 和 Claude / GPT 两组，先 7 天后 5 小时，数字靠右，Agent 页的圆环展开时每组写最紧的一项（`lib/agent-usage/groups.ts`）。Cloud Code 不给 Gemini 7 天额度时，用同一条 `agy usage` 补上；只在云端用的就是 `agy` 那份登录时补，免得混进另一个账号的数字，过了重置时间或超过 1 小时的旧数字不用。先从 `~/.gemini/{antigravity,antigravity-ide,antigravity-cli}/daemon/*.json`（`pid`、`httpPort`、`csrfToken`，2.35.0 起有，已对照在跑的 `language_server` 核对）找本机的 `language_server`，找不到再退回旧版的 `--csrf_token` 命令行参数和监听端口，经回环调 `RetrieveUserQuotaSummary`、`GetUserStatus`；Antigravity 没开时用 `~/.gemini/jetski-standalone-oauth-token`、`~/.gemini/antigravity-cli/antigravity-oauth-token`（`agy` 的登录）或 `~/.gemini/oauth_creds.json` 里第一个没过期的调 Cloud Code（`retrieveUserQuotaSummary` + `fetchAvailableModels`）。都过期或被拒绝、又登录过 `agy` 时，在后台运行 `agy usage --output-format json`（`claude_usage/antigravity_login.rs`，不建会话、不花额度，`agy` 会自己续上登录）：至少隔 15 分钟，失败时退避到 2 小时，手动刷新至少隔 60 秒。先跑 `agy login --status`，没登录就不问，免得弹登录页；两条都带 `AGY_CLI_DISABLE_AUTO_UPDATE=true`。查询不让面板等：先给上次的结果，没有就先不显示，也不报过期。`agy` 只读默认的 `~/.gemini`，所以换了配置目录时不问；后台的额度提醒和手机、插件读额度时，Antigravity 或它的额度被隐藏就不问；小组件、收起条的环和 Agent 页自己来要数时照问，隐藏时后台读到的结果另存，不给它们用。比手上的数还旧的回答不用。`agy` 1.5.28 起不知道额度时不写 `remaining_fraction`，这样的窗口不显示。两个接口都没公开，响应认不出或 404 时显示「接口失效」而不是 `0%`。额度用完时服务端不给 `remainingFraction`，有将来的重置时间就按用满显示（B106）；`disabled` 和重置时间已过的桶跳过，同一窗口有几个桶时取用得最多的那个 |
| 判断会话已退出 | ✗ |

## DeepSeek Harness（B24、B72.1）

DeepSeek Harness（DSH），id `dsh`。代码在 `dsh.rs`、`dsh_hooks.rs`。[B24](../../tasks/0-archive/B/B24.md) 记录了接入思路和参考来源。写的时候那台 Windows 上没装 DSH，都没跑过（#179）。

| 层 | DSH |
|---|---|
| 目录 | 按「形态和数据位置」表里的顺序找，每个目录只读一次，同一会话在两个目录里只显示一次、以较新的检查点为准。`DSH_HOME`、`DSH_DESKTOP_NEXT_HOME` 去掉首尾空白，`~`、`~/`、`~\` 展开成家目录，相对路径不读；这两个变量只在岛启动时读一次，改了要重启岛。应用里选的目录读这些指针文件：`<AppData>\DSH NEXT\home\desktop-next-location.json` 或 `desktop-next-last-home.json`、`DSH Desktop Beta\home` 下的同名文件，以及 `<AppData>\DSH Desktop\data-directory\state.json` 的 `activeHome`；在应用里改选目录不用重启岛 |
| 会话 | 每个 `session-<UUID>` 一条，读投影检查点 `storages/session_projcache/sessions/<id>.json`（明文 JSON，不超过 512 KB，更大的跳过）；zstd 压缩的会话日志从不打开，只看在不在，不在的（已删除）跳过。只读检查点第 3–7 版、会话格式第 3–4 版，每行按自己的 `ver` 校验，别的跳过。标题、模型、最近提问和回复来自 `title`、`modelSelection`、`turnOutline` 行，上下文大小来自 `contextPressure`，回复标记从 `turnOutline` 的回复里认 |
| 插件（钩子和审批） | 「安装/修复」在浮屿数据目录下生成零依赖的原生 Cordis 插件 `dsh-plugin/`（`package.json`、`cordis.patch.yml`、`index.js`），并删掉旧的 `fuyu-dsh-hooks.json`。DSH 家目录还没有自定义 `cordis.patch.yml` 时，写入 `- insert: [{ id: fuyu-island, name: "<路径>/dsh-plugin/index.js" }]`，DSH 的 `app-boot` 会在所有 profile（`desktop`、`web` 等）加载；已有自定义规则又没挂 `fuyu-island` 时不动文件，返回三行 `- insert:` 片段让用户自己加（也可以 `dsh plugin --profile <名字> add <fuyu-home>/dsh-plugin`） |
| 状态 | 挂了 `fuyu-island` 后，插件监听 `session/event`（`turn/start`、`tool/call`、`turn/end`）和 `session/disposed`，实时亮运行中 / 完成 / 失败，状态灯卡片有 DSH 一行。会话列表的状态来自检查点：`userQuestions`（`ver` 2，DSH 0.2.2-rc.1 到 0.2.3-alpha.3 和 `master` 都是 `stateVersion: 2`）里有 `state` 为 `open` 的提问算等你，`turnBoundary` 里有没结束的一轮算运行中（照常 10 分钟后算超时），否则算完成。检查点只在会话创建、`turn/end`、会话销毁时，以及一轮里第一条新事件之后 5 秒（`writeIntervalMs`）成批写，会比应用慢；`userQuestions` 也只记限时版提问（`tool-ask-user` 的 `mode: timed`），DSH 默认的阻塞版（`mode: legacy`，web-app、sdk-app 的预设都是它）根本不进检查点（#1377） |
| 提问（B102） | 插件在根 `ctx` 上前置（`prepend: true`）一个只旁观的 `user-questions/request` 瀑布监听：DSH 的提问工具、计划审阅（`intent.kind` 为 `plan-review`）和 CUA 审批（`approval`）都走这条瀑布，按代理分发（`scopeTarget`），没打作用域标记的监听收得到所有代理的（DSH 的 SDK 服务端也这样注册）。提问一出现就写 `agent-notifications/dsh-question-<callId>-<序号>.json`（`{"hook_event_name":"Notification","notification_type":"ask_user_question","session_id":…}`，`approval` 意图写 `PermissionRequest`），然后原样 `next()` 交给 DSH 自己的提问框，回答、取消、出错（`next()` 返回或抛出）、`req.signal` 中止、这一轮 `turn/end`、`session/disposed`、插件卸载时删掉。`notifications.rs` 对文件名以 `dsh-` 开头的等你记录（也包括岛上审批写的 `dsh-approval-<id>.json`）按「还在就算等你」处理：读到时记成当前时间，不会因为检查点晚写超过 2 秒就当作已答；写记录的一方负责删，崩溃留下的照常 24 小时后清，会话也会在 10 分钟后不再算运行中。岛上直接回答 DSH 提问还没做：限时版提问没有客户端认领时，宿主计时到点就中止瀑布的 `signal`，问题转成 `continued`，只能从 DSH 界面以迟到回复作答；岛上卡片要和 DSH 自己的提问框同时可答，得自己 `next()` 再和岛上答复赛跑，赢了以后 DSH 界面上的卡片怎么收没核实，留到真机能测时再做（任务 B102 交接） |
| 岛上审批 | 插件在 DSH 的 `approval/request` 瀑布上前置一个监听（`ctx.inject(['approval'], ...)`），只在 DSH 真要审批时触发（不靠猜工具名），并配上前面 `tool/call` 的参数，卡片上同时显示命令或文件路径和 DSH 给的理由。POST 到 `/dsh/permission`（旧的 `/dsh/pre-tool-use` 仍收）：允许回 `'allowed-once'`，拒绝回 `'rejected'`；交回终端、2 分钟超时、岛上审批关着或浮屿没开时调 `next()`，交给 DSH 自己的审批框。在 DSH 里取消这一轮（`req.signal` 中止）会马上断开挂起的请求并关掉卡片。卡片等着时会话算等你（`agent-notifications/dsh-approval-<id>.json`） |
| SSH 远程 | 拉取时也找服务器的 `~/.dsh`、`~/.dsh-beta` 和 `$DSH_HOME`（只认绝对路径，而且要 ssh 的非交互 shell 看得到，例如写在 `~/.bashrc` 开头或 `~/.ssh/environment` 里；只在交互 shell 里 export 的看不到）。会话还有 `session.v3.jsonl.zstd` 或 `session.v4.jsonl.zstd` 日志的检查点整份拉回，`$DSH_HOME` 的放在镜像的 `.dsh-home/` 下。远程会话和本机一样显示运行中、等你和完成；没有远程钩子和审批，没在服务器上跑过（#179） |
| 点会话跳过去 | ◐ 到在跑的 DSH 桌面版窗口（`DeepSeek Harness.exe`、`DSH Desktop.exe`、`DSH NEXT.exe` 等），没有打开具体对话的链接；dshed 和别的第三方客户端的窗口还认不出 |
| 用量（B25） | 设置 → AI Agent → 用量环里打开 DeepSeek Harness（默认关）后，在 Rust 内存里读当前 DSH 存储的 `.credentials.yaml`（`cordis*.yml` 改过默认 DeepSeek 端点的存储不读），最多每分钟一次查 `api.deepseek.com/user/balance`（`deepseek-official`）或 `platform.deepseek.com/api/v0/users/get_user_summary`（`deepseek-account`），把钱包余额写进悬停卡片，不画百分比圆环。凭据不看最近一次会话用的模型（B105）：有 API Key 用 API Key，没有再用账号授权，最近一次用的是账号登录时先用账号授权；最近一次用第三方模型又没有官方凭据时，仍提示自定义端点 |
| 没做 | 分不出会话属于哪个桌面版 |

## opencode（B30、B34）

opencode，id `opencode`。代码在 `opencode.rs`、`opencode_plugin.rs`、`opencode_remote.rs`，审批在 `agent_approval/opencode.rs`。岛只读打开 opencode 自己的 sqlite 库，唯一要装的是给 1.x 的插件。还没有跟真实的 opencode 和岛一起跑过（#179）。

| 层 | opencode |
|---|---|
| 会话 | 库的位置和表见「形态和数据位置」；Windows 上也是 `%USERPROFILE%\.local\share\opencode`，不是 `%APPDATA%`。子代理会话和已归档会话不列。显示标题（opencode 默认的 "New session - …" 当没有标题）、模型（variant 放在推理强度的位置）、目录、最近提问和回复，以及运行中 / 完成 / 失败 |
| 状态灯 | ✗ 没有状态灯一行，只通过 Agent 页的会话计数 |
| 等你和审批：2.x | 后台服务在跑时才有。岛每 5 秒读一次 `service.json`，没有活着的 opencode 进程占着它时不做别的；服务在跑时每 1.5 秒问一次 `GET /api/session/active`，再问每个运行中会话的 `GET /api/session/:id/permission`，用服务的密码做 Basic 认证，只发往回环的 `http://` 地址；密码只留在 Rust 内存，不写日志、不交给页面。每个挂起的请求都让会话显示等你（`agent-notifications/opencode-permission-<id>.json`，请求没了就删），不管岛上审批开没开。开着时还出卡片：允许回 `once`，拒绝回 `reject` 带理由，「去终端」只关卡片。不做「总是允许」，因为 opencode 会把 `always` 存成这个项目的永久规则。在 opencode 里先回答的，下一次轮询时关卡片；没人点的卡片 2 分钟后关掉，不再出现 |
| 等你和审批：1.x 插件 | 1.x 没有后台服务，「安装/修复」在装了 opencode 时把 `fuyu-island.js` 写进 opencode 配置目录（`$XDG_CONFIG_HOME/opencode`，默认 `~/.config/opencode`）的 `plugin/`，里面写好岛的数据目录。插件状态（absent / notInstalled / outdated / current）和别家钩子一起上报，但没有状态灯一行，过期了也不提示。1.19.5 的插件类型声明了 `permission.ask`，但 opencode 从不调它，所以插件监听 `event`：收到 `permission.asked` 时写 `agent-notifications/opencode-plugin-<请求 id>.json`（`{"hook_event_name":"PermissionRequest","session_id":…}`，和别家的等你文件同格式），并把请求连同 `cwd` POST 到审批端点的 `/opencode/permission`（端口和令牌读数据目录里的 `agent-approval.json`）。岛回 `{"reply":"once"\|"always"\|"reject","message"?}`，「去终端」、超时或审批关着时回 `{}`；插件用自己的 `client` 把答复交给 opencode。opencode 自己的提示照样出，谁先答算谁：收到 `permission.replied`、`session.idle` 或 `session.error` 时插件丢掉请求、删掉等你文件，卡片关掉。默认导出同时带 `server`（1.x）和空的 `setup`，因为 2.x 也扫这个目录；2.x 会不会安静地加载它还没查。用 1.19.5 对着假端点试过（允许、带理由拒绝、在 opencode 里先答），没跟岛一起试 |
| 在岛上回答提问：1.x 插件（B100.7） | 1.x 在 TUI、桌面版里默认开着 `question` 工具（v1.19.6 `tool/registry.ts`：`["app","cli","desktop"].includes(client)`）。插件收到 `question.asked`（`{id, sessionID, questions:[{question, header, options:[{label, description}], multiple?, custom?}]}`）时写等你文件（`{"hook_event_name":"Notification","notification_type":"ask_user_question",…}`），把请求连同 `cwd` POST 到 `/opencode/question`。岛把它转成 Claude Code 形状的 `AskUserQuestion`（`multiple` → `multiSelect`），用同一张提问卡；答了回 `{"answers":[["标签",…],…]}`（按问题顺序，多选的「a, b」拆回各个标签，打的字原样作一项），「去终端」、超时、没答全或审批关着回 `{}`。插件只在答案条数对得上时用 `client._client.post` 调 `POST /question/{requestID}/reply`；opencode 里先答了（`question.replied` / `question.rejected`）或会话结束时丢掉请求、删掉等你文件、卡片关掉。不做「拒绝」：卡片上的「去终端」就是让 opencode 自己的提问框来答。插件对假的岛和假的 `client` 测过（`tests/unit/plugin/opencode-plugin.test.mjs`），没跟真的 opencode 跑过（#179） |
| 没做 | `opencode --standalone`（2.x）的等你和审批：私有服务的密码只在子进程的 `OPENCODE_PASSWORD` 里，地址只在通往 TUI 的管道上，也不写 `service.json`，真要做得靠 2.x 的服务端插件；2.x 的在岛上回答提问（`dev` 分支里提问换成了 `form` 接口，还没发版定型）；用量（只有 OpenCode Go 订阅有额度窗口，#170）；cc-connect |

## Claude Code 兼容的三家（B48）

Qoder（含 Qoder CN）、CodeBuddy Code、Qwen Code 的钩子格式和会话目录都照抄 Claude Code，所以走一个声明层 `claude_compat.rs`：每家只有一份描述文件 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/harnesses/<id>.json`（B77，格式见 [Agent 接入协议](harness-protocol.md)），`build.rs` 由它生成原来 `qoder.rs` 这类模块里的 `Compat`（id、名字、配置目录和环境变量、会话子目录、记录格式、全局提示词文件、等授权用哪个事件）和 `HARNESS`，钩子安装和状态、会话列表、标题、等你、审批都由声明层做。再接一家这样的 CLI：加一份描述文件，再在 `HARNESSES`、`claude_compat.rs` 的 `SPECS`、`reply_marker.rs` 的 `PROMPT_FILES`、三份钩子脚本、审批的 `Agent` 枚举和前端 `AGENTS` 里各加一项。三家都还没在真机上跑过（#179）。

B56 起声明多了三项，给钩子格式相近、外壳不同的几家用（Grok CLI、Copilot CLI、Droid 用上了）：

- `hooks_file`：钩子写进家目录下的哪个文件。上面三家是 `settings.json`；钩子目录是合并语义的（Grok 的 `~/.grok/hooks/`）就写岛自己的一个文件。
- `shell`：Windows 上命令按哪种外壳写（`hook_shell.rs` 的 `HookShell`）。查实只用 cmd 的写 `Cmd`（Droid），别的写 `Any`：命令在 cmd、PowerShell、Git Bash 里都能跑。CodeBuddy Code（2.191.6）和 Qoder CLI（1.2.4）默认用 Git Bash，Grok CLI（1.0.116）在 PowerShell 和 Git Bash 里自己挑。Qwen Code（0.31.0）随启动它的终端变，从 cmd 启动时还会弄坏双引号，用 `Unquoted`：直接写脚本路径（`.ps1` 前面加 PowerShell 的 `-File`），不带引号；文件夹名有空格或符号时用它的 8.3 短名，取不到短名才退回 `Any`。脚本不见了时 Qwen Code 会显示一行警告，不影响使用。命令里的 `cmd.exe`、`powershell.exe` 都写安装时查到的全路径。macOS 不受影响。
- `reply`：岛上审批的回包。`PermissionRequest`（`hookSpecificOutput.decision.behavior`，上面三家）、`PreToolUse(工具)`（审批钩子挂 `PreToolUse`、只匹配这些工具，回 `permissionDecision`）、`Behavior`（Copilot 的 `{behavior, message, interrupt}`）、`None`（不装审批钩子，只做等你）。
- `aliases`：钩子输入的字段别名（例如驼峰的 `sessionId` → `session_id`）。审批输入和 `agent-notifications/<来源>-*.json` 都先套别名再解析，已有的下划线字段不覆盖。

**重复触发**：每家单独装自己的钩子，命令带自己的来源 id，Rust 按「来源 + `session_id`」收。Grok、Copilot 等还会顺带执行 `~/.claude/settings.json` 里岛给 Claude Code 装的钩子：落到 Claude Code 路由（`/claude/permission-request`、`/claude/ask-user-question`、`/claude/activity`）上的请求，`transcript_path` 在某家兼容代理的家目录下、或带着某家声明的别名字段（Claude Code 不发），就当成那家的，直接回 `{}` 交回，不在岛上再弹。已有的 Claude Code 脚本不改。去不了的：Claude Code 的运行标记和 `agent-status.json` 由脚本直接写、不看输入，这几家跑 Claude 的钩子时 Claude Code 的状态灯会跟着亮；要避免，让用户在那家代理里关掉读 Claude 钩子（Grok：`~/.grok/config.toml` 的 `[compat.claude] hooks = false`），岛不替用户改。「等你」按 `session_id` 对会话，落在那家自己的会话上，不用去重。

| | Qoder / Qoder CN | CodeBuddy Code | Qwen Code |
|---|---|---|---|
| id | `qoder` | `codebuddy` | `qwen` |
| 配置目录 | `~/.qoder`（`QODER_CONFIG_DIR`）和 `~/.qoder-cn`（`QODERCN_CONFIG_DIR`），两份都装 | `~/.codebuddy`（`CODEBUDDY_CONFIG_DIR`） | `~/.qwen`（`QWEN_HOME`） |
| 会话 | `<目录>/projects/<项目>/<id>.jsonl`，Claude Code 同格式；标题读旁边 `<id>-session.json` 的 `title`；`agent-*.jsonl` 是子代理，跳过 | `<目录>/projects/<项目>/<id>.jsonl`，每条记录套了一层 `{type, uuid, timestamp, payload}` | `<目录>/projects/<项目>/chats/<id>.jsonl`，记录是 Gemini 的 `parts`；标题是 `system`/`custom_title` 记录，`titleSource` 分 manual / auto |
| 钩子 | `settings.json` 的 hooks，Claude Code 格式：UserPromptSubmit、PreToolUse、Stop、StopFailure、PermissionRequest | 同左 | 同左（timeout ≥ 1000 按毫秒算，岛填的 150 秒不受影响） |
| 状态灯 | ✓ `agent-qoder-running.flag` | ✓ | ✓ |
| 等你 | PermissionRequest 存通知 | Notification（matcher `permission_prompt`）存通知：它的 auto 模式对自动放行的工具也发 PermissionRequest，不能拿来判断等你 | PermissionRequest 存通知 |
| 岛上审批 | ✓ `/qoder/permission-request`，回 `hookSpecificOutput.decision.behavior` | ✓ `/codebuddy/permission-request` | ✓ `/qwen/permission-request` |
| 会话卡片 | 按 Claude Code 的记录解析（模型、权限模式、待办、当前工具、上下文 token） | 同左 | ◐ 模型、当前工具、上下文 token；没有推理强度、权限模式、待办 |
| 回复标记 | `AGENTS.md`（两个目录各一份） | `CODEBUDDY.md` | `QWEN.md` |
| 点会话跳过去 | ◐ 通用的终端窗口匹配（目录名、标题），没有专门的 App | 同左 | 同左 |
| 用量环 | ✗ 没有公开的额度接口 | ✗ | ✗ |
| SSH 远程会话 | ✗ 三家都有 Linux CLI，能做，还没做 | ✗ | ✗ |
| cc-connect | — | — | — |

## TRAE 和 TRAE CN（B29、B72.3）

TRAE IDE 的国际版和 CN 版按用户的决定分成两家：`trae`（显示「TRAE」，`~/.trae`）和 `traeCn`（显示「TRAE CN」，`~/.trae-cn`），钩子、存下的输入、状态灯和设置开关各一套，图标共用。代码在 `trae.rs`。豆包桌面版没有能接的地方，不接（调研见 [agent-harnesses.md](../../research/agent/agent-harnesses.md) 豆包一节）。

没走 Claude Code 兼容层：TRAE 的会话库是 SQLCipher 加密的，没有能读的会话文件，会话只能从钩子输入拼（和 Antigravity 一样）。`hooks.json` 里 `hooks` 下是 Claude Code 的分组格式，所以安装和检查复用 `install_claude_code_hook_events`、`hook_entries_state`。两家都还没在真机上跑过（#179）。

| 层 | TRAE / TRAE CN |
|---|---|
| 配置 | `~/.trae/hooks.json` / `~/.trae-cn/hooks.json`；目录在才装；顶层没有 `version` 时补 `1`，用户写的版本号不动 |
| 钩子 | UserPromptSubmit、PreToolUse、PostToolUse 存输入并亮灯，Stop 存输入并记完成，Notification 存进 `agent-notifications`；SessionStart 不装（CN 主会话不触发）。两个版本的官方文档都写 Windows 默认用 PowerShell 跑，命令按几种外壳都能跑的形式写 |
| 会话 | 从 `agent-trae/`、`agent-traeCn/` 里存下的钩子输入按 `session_id` 拼：标题是第一句提问，最近提问、当前工具（`tool_name`、`tool_input.command` / 文件名）、最近回复（Stop 的 `last_assistant_message`）；每个会话只留第一次和最后一次提问、最近回复和最新一条，24 小时以上的删掉。装钩子之前的会话看不到。没有模型、权限模式、待办、上下文 token |
| 状态灯 | ✓ `agent-trae-running.flag` / `agent-traeCn-running.flag` |
| 等你 | Notification 的 `permission_prompt`、`ask_user_question`、`document_review`、`browser_interaction`；岛上审批挂起时也算 |
| 岛上审批 | ✓ 拦截命令执行、文件写改删与 MCP 工具（`^(RunCommand\|Bash\|Write\|Edit\|MultiEdit\|StrReplace\|CreateFile\|DeleteFile\|WriteToFile\|ReplaceInFile\|mcp__.*)$`，不拦只读工具），`/trae/pre-tool-use`、`/traeCn/pre-tool-use`，回 `hookSpecificOutput.permissionDecision`（`allow` / `deny` 带理由 / `ask` 交回 TRAE），并忽略主会话自带的 `agent_id`（B72.3）。TRAE 设为「自动执行」时岛上点允许直接执行（无需回 TRAE 再点一次）、点交回才在 TRAE 弹窗；「手动确认」模式下 `allow` 不跳过 IDE 确认框 |
| 回复标记 | ✗ 个人规则文件的路径官方没写，没核实前不动用户的文件；用户自己让 TRAE 写标记的话能认出来 |
| 点会话跳过去 | ◐ 到 TRAE / TRAE CN 窗口，到不了具体会话 |
| 判断会话已退出 | ✗ 没有 SessionEnd，靠 24 小时清理和运行中超时变完成 |
| 用量环、SSH 远程、cc-connect | ✗ / — / — |

## ZCode（B53）

智谱 ZCode（桌面版和 `zcode` CLI），id `zcode`。代码在 `zcode.rs`。按 ZCode 的源码和文档写，没在真机上跑过（#179）。

没走 Claude Code 兼容层：钩子在 `~/.zcode/cli/config.json` 的 `hooks.events` 下，会话在 sqlite 里。会话库就是 opencode 第一版的表，所以直接复用 `opencode.rs` 的读取器，只换 provider；为此读取器多了几条按列是否存在才生效的规则（跳过已删除的会话和 `*_child` 子任务、`title_source = default` 的占位标题当没有标题、多认 `modelId`、缓存按库路径分开），对 opencode 没影响。钩子是 Claude Code 的分组格式，安装和检查复用 `install_claude_code_hook_events`、`hook_entries_state`。

| 层 | ZCode |
|---|---|
| 配置 | `~/.zcode/cli/config.json`；`~/.zcode` 在才装；装时把 `hooks.enabled` 设成 true（用户关掉后钩子状态显示要修复），别的字段不动；改了钩子要新开 ZCode 会话才生效 |
| 钩子 | UserPromptSubmit、PreToolUse 亮灯，Stop 记完成，PermissionRequest 存进 `agent-notifications` 并走岛上审批，PreToolUse（matcher `AskUserQuestion`）走岛上回答提问（B100.7） |
| 会话 | `~/.zcode/cli/db/db.sqlite`（`ZCODE_SESSION_DB_PATH` 优先，只认绝对路径），只读；标题、目录、模型、最近提问和回复、当前工具、待办、上下文 token 都有 |
| 状态灯 | ✓ `agent-zcode-running.flag` |
| 等你 | PermissionRequest；岛上等你回答提问时由岛写等你文件（B100.7） |
| 岛上审批 | ✓ `/zcode/permission-request`，回 Claude Code 的 `hookSpecificOutput.decision.behavior` |
| 岛上回答提问 | ◐ `/zcode/ask-user-question`（B100.7，2026-12-01）：请求和回包同 Claude Code 的 `/claude/ask-user-question`，答了回 `permissionDecision: allow` 加 `updatedInput.answers`（问题 → 答案）。ZCode 源码（a4b4445，`apps/zcode-cli/packages/core/src/`）里 `AskUserQuestion` 走 `requiresUserInteraction`，PreToolUse 回 allow 时 `tool/executor/hook-flow.ts` 的 `applyPreToolPermissionDecision` 跳过它自己的提问框，`call-runner.ts` 用 `updatedInput` 执行，`tool/handlers/ask-user-question.ts` 读 `answers`。「去终端」、超时、审批关着回 `{}`，交给 ZCode 自己的提问框。这时 ZCode 没有等你事件，岛自己写 `agent-notifications/zcode-approval-<id>.json`（`notification_type: ask_user_question`）。只装了审批没装这条的旧配置，钩子状态显示要修复。按源码写，未实测（#179） |
| 回复标记 | `~/.zcode/AGENTS.md` |
| 点会话跳过去 | ◐ 通用的终端窗口匹配；桌面版的进程名没核实 |
| 判断会话已退出 | ✗ |
| 用量环、SSH 远程、cc-connect | ✗ / ✗（有 Linux CLI，能做）/ — |

## Kimi Code（B52）

月之暗面的 Kimi Code CLI（TypeScript 新版 `MoonshotAI/kimi-code`，命令 `kimi`），id `kimiCode`。代码在 `kimi_code.rs`（会话）和 `kimi_hooks.rs`（TOML 钩子）。按源码 2.6.x 写，没在真机上跑过（#179）。

没走 Claude Code 兼容层：钩子是 TOML 的扁平 `[[hooks]]`，会话是 `state.json` 加 `wire.jsonl`。

| 层 | Kimi Code |
|---|---|
| 配置 | `~/.kimi-code/config.toml`（`KIMI_CODE_HOME` 优先，要绝对路径）；目录在才装；末尾一段 `# BEGIN/END Fuyu Agent Status Hooks (Kimi Code)` 包住的 `[[hooks]]`，每条只写 `event`、`command`、`timeout`（多写字段 Kimi 整个配置加载失败）；用户把 `hooks` 写成顶层行内数组时报错不改；文件存在但读不出时报错不写；改完要开新会话才生效 |
| 钩子 | UserPromptSubmit 亮灯，Stop、Interrupt 记完成，StopFailure 记失败，PermissionRequest 存输入 |
| 会话 | 扫 `sessions/<工作区>/<会话>/state.json`（旧格式在 `session-meta/state.json`），`session_index.jsonl` 补充；标题、改名、最近提问、目录来自 `state.json`，已归档和子会话不列；进行中、回复、模型、当前工具看 `agents/main/wire.jsonl` |
| 状态灯 | ✓ `agent-kimiCode-running.flag` |
| 等你 | PermissionRequest（只通知） |
| 岛上审批 | ✗ PermissionRequest 不能回结果；能挡的 PreToolUse 在权限检查之前、每次工具调用都触发且只认 deny，挂它会让自动放行的调用也要在岛上点 |
| 回复标记 | `~/.kimi-code/AGENTS.md` |
| 点会话跳过去 | ◐ 通用的终端窗口匹配 |
| 判断会话已退出 | ✗ 靠运行中超时变完成 |
| 用量环 | ✓ 复用已有的 Kimi 用量（`/coding/v1/usages`，设置里填 API key），不读 CLI 的登录凭据 |
| SSH 远程、cc-connect | ✗（有 Linux CLI，能做）/ ✗（cc-connect 支持 Kimi，岛这边没加） |

不接的：旧版 Python `kimi-cli`（`~/.kimi/`，已归档，新版第一次启动会迁移）；Kimi 桌面版内嵌的运行时（它的 `config.toml` 由桌面写、会话索引在桌面自己的 sqlite 里，核实不了桌面会不会覆盖配置、内嵌运行时会不会跑外部钩子）。

## MiMo Code（B54）

小米 MiMo Code（终端 CLI，opencode 的分支），id `mimo`。代码在 `mimo.rs`。按源码写，没在真机上跑过（#179）。

照 opencode 1.x 的接法，两样都复用：会话用 `opencode.rs` 的读取器（`message` 表有 `agent_id` 列时只看主代理的消息，`title_source` 为 `fallback` 的占位标题当没有标题，对 opencode 没影响）；插件是岛的 opencode 插件复制一份，只换审批路由、提问路由和通知文件名前缀。

| 层 | MiMo Code |
|---|---|
| 目录 | 和 opencode 同一套规则，名字是 `mimocode`：数据 `~/.local/share/mimocode/`（`XDG_DATA_HOME`），配置 `~/.config/mimocode/`（`XDG_CONFIG_HOME`），设了 `MIMOCODE_HOME` 就用它下面的 `data/`、`config/`；Windows、macOS 上也是这两个位置 |
| 会话 | `<数据>/mimocode.db`（`MIMOCODE_DB` 优先），opencode 1.x 的表，只读；非 latest / beta / prod 渠道的库（`mimocode-<渠道>.db`）不读 |
| 插件 | `<配置>/plugin/fuyu-island.js`；配置或数据目录在才装 |
| 状态灯 | ✗ 和 opencode 一样，三态从会话库读 |
| 等你 | 插件收到 `permission.asked` 时写 `agent-notifications/mimo-plugin-<id>.json` |
| 岛上审批 | ✓ `/mimo/permission`，回 `once` / `always` / `reject`；没有 opencode 2.x 那样的后台服务，不轮询 |
| 岛上回答提问 | ◐ `/mimo/question`，和 opencode 1.x 插件一样（B100.7）；假定 MiMo 留着 opencode 的 `question` 工具和 `/question/{id}/reply`，没核实 |
| 回复标记 | `<配置>/AGENTS.md`（MiMo 也读 `~/.claude/CLAUDE.md`，标记一样，不冲突） |
| 点会话跳过去 | ◐ 通用的终端窗口匹配 |
| 判断会话已退出、用量环、SSH 远程、cc-connect | ✗ / ✗ / ✗（有 Linux CLI，能做）/ — |

## Grok CLI（B57）

xAI 的 Grok CLI，id `grok`。代码在 `grok.rs`，钩子走兼容层（`hooks_file` 是岛自己的文件，`reply: None`）。这台 Mac 上装了 1.0.77，headless 跑过一轮：钩子输入同时带驼峰和下划线字段、`transcript_path` 在 `~/.grok/sessions/` 下，会话读取对真实会话给出了完成、标题、模型、推理强度、提问和回复；交互式 TUI、等你、回复标记还没测（#179）。

| 层 | Grok CLI |
|---|---|
| 配置 | `~/.grok`（`GROK_HOME` 优先）；钩子单独写 `~/.grok/hooks/fuyu-island.json`（Grok 合并整个目录，别人的文件不动） |
| 钩子 | UserPromptSubmit、PreToolUse 亮灯，Stop、StopCancelled 记完成，StopFailure 记出错，Notification（matcher `permission_prompt`）存进 `agent-notifications` |
| 会话 | `~/.grok/sessions/<编码的目录>/<会话 id>/`：`summary.json` 给 id、目录、标题（`title_is_manual` 为真算改名）、模型、推理强度；`events.jsonl` 判断三态和本轮开始时间（Grok 的内部格式，文档没写，可能随版本变）；`chat_history.jsonl` 给最近提问、回复和工具调用；`session_relationship` 不是 `primary` 的不列 |
| 状态灯 | ✓ `agent-grok-running.flag` |
| 等你 | Notification 的 `permission_prompt`，以及 `events.jsonl` 里的 `permission_requested` |
| 岛上审批 | ✗ Grok 的钩子回 `allow` 只表示不拦，不会替用户批准，也没有阻塞式的 PermissionRequest |
| 回复标记 | `~/.grok/rules/fuyu-island.md`（Grok 总会读 `rules/*.md`） |
| 点会话跳过去 | ◐ 通用的终端窗口匹配 |
| 判断会话已退出、用量环、SSH 远程、cc-connect | ✗ / ✗（只有 `/usage` 页，没有本地文件或公开接口）/ ✗（有 Linux CLI）/ — |

## GitHub Copilot CLI（B55）

GitHub 的 Copilot CLI，id `copilot`。代码在 `copilot.rs`（会话）和 `copilot_hooks.rs`（钩子安装器）；审批回包走兼容层的 `Behavior`。本机没装，没在真机上跑过（#179）。

| 层 | Copilot CLI |
|---|---|
| 配置 | `~/.copilot`（`COPILOT_HOME` 优先）；钩子整份写 `~/.copilot/hooks/fuyu-island.json`（`version: 1`，每项 `bash` / `powershell` / `timeoutSec`），别的钩子文件不动；外壳和 Claude Code 差得多，安装器是自己的 |
| 会话 | `~/.copilot/session-state/<id>/events.jsonl` 和 `workspace.yaml`；标题是 `workspace.yaml` 的 `summary`（第三方读法，官方没写） |
| 状态灯 | ✓ `agent-copilot-running.flag` |
| 等你 | 只靠钩子（落盘文件里没有等待事件） |
| 岛上审批 | ✓ `/copilot/permission-request`，回 `{behavior, message, interrupt}`；`sessionId`、`toolName`、`toolArgs` 登记成别名，也用来在 Claude Code 路由上认出 Copilot 的请求 |
| 回复标记 | `~/.copilot/copilot-instructions.md`（`COPILOT_HOME` 优先），未实测（#179） |
| 点会话跳过去 | ◐ 通用的终端窗口匹配 |
| 用量环、SSH 远程、cc-connect | ✗ / ✗ / — |

## Droid（B58、B72.2）

Factory 的 Droid CLI，id `droid`。代码在 `droid.rs`（会话）和 `droid_hooks.rs`（钩子）。本机没装，没在真机上跑过（#179）。

| 层 | Droid |
|---|---|
| 配置 | `~/.factory`（`FACTORY_HOME` 优先）；有 `~/.factory/hooks.json` 时写进它（事件在顶层），没有时写 `~/.factory/settings.json` 的 `hooks` 键（Droid 有 `hooks.json` 时不读 `settings.json` 的钩子）；用户自己的钩子保留；装完要重开 Droid 会话 |
| 钩子 | Claude Code 的分组格式；Droid 没有 PermissionRequest 和 StopFailure，审批挂 `PreToolUse` |
| 会话 | `~/.factory/sessions/<项目>/<uuid>.jsonl` 和旁边的 `<uuid>.settings.json`（模型、推理强度）；目录以 `session_start.cwd` 为准；`visibility: hidden` 的注入提问不当标题 |
| 状态灯 | ✓ `agent-droid-running.flag` |
| 等你 | Notification 的 `permission_prompt`，以及岛上审批挂起时 |
| 岛上审批 | ✓ `/droid/pre-tool-use`，只拦命令与写改文件工具（`^(Bash\|Execute\|RunCommand\|Edit\|Write\|MultiEdit)$`），回 `hookSpecificOutput.permissionDecision`（`allow` 直接放行跳过确认框 / `deny` 带原因 / `ask` 交回终端） |
| 回复标记 | `~/.factory/AGENTS.md`（`FACTORY_HOME` 优先），未实测（#179） |
| 点会话跳过去 | ◐ 通用的终端窗口匹配 |
| 用量环、SSH 远程、cc-connect | ✗ / ✗ / — |

## pi（B71）

开源终端代理 `@earendil-works/pi-coding-agent`（命令 `pi`）及基于它的桌面端 `PiDeck` / `PiCove`，id `pi`。代码在 `pi.rs`（会话与扩展安装器）。本机没装，没在真机上跑过（#179）。

| 层 | pi |
|---|---|
| 配置 | `~/.pi/agent`（`PI_CODING_AGENT_DIR` 优先，直接指向该目录）；`~/.pi` 或 `PI_CODING_AGENT_DIR` 在才装；扩展写 `~/.pi/agent/extensions/fuyu-island.js`（由 `jiti` 加载） |
| 扩展（钩子） | `session_start` 和 `session_shutdown` 写 `agent-sessions/<id>.json`（记 `process.pid`，供退出检测和窗口定位）；`agent_start` 写 `agent-pi-running.flag` 亮蓝灯；`agent_end` 写 `agent-status.json` 记完成或失败并清理等待通知；`tool_call` 刷新运行标记，设了 `FUYU_PI_APPROVAL=1` 时存等待通知并走岛上审批 |
| 会话 | `~/.pi/agent/sessions/<编码目录>/<ISO>_<id>.jsonl`：首行 `session` 给 `id`、`cwd`、`timestamp`；`session_info` 给自定义标题（`rename`）；`model_change`、`thinking_level_change` 给模型和思考档位；`message` 转成 Claude 形状交 `parse_claude_tail` 解析最近提问、回复、工具（`toolCall` / `toolResult`）、token `usage` 和回复状态标记 |
| 状态灯 | ✓ `agent-pi-running.flag` |
| 等你 | `FUYU_PI_APPROVAL=1` 时 `tool_call` 写 `agent-notifications/pi-<id>.json` |
| 岛上审批 | ◐ `/pi/permission`（同 opencode 插件格式，拒绝时返回 `{ block: true, reason }`）；pi 默认不对每次工具调用弹确认框，故扩展只在 `FUYU_PI_APPROVAL=1` 时挂起等岛上审批 |
| 回复标记 | `~/.pi/agent/AGENTS.md` |
| 判断会话已退出 | ✓ 靠扩展写的 `agent-sessions/<id>.json`（`endedAt` 或记录的 `pid` 已不在） |
| 点会话跳过去 | ✓ 有进程记录时按进程链找终端；否则 `PiDeck` / `PiCove` 桌面版在跑就到对应窗口，不然按目录和标题找终端 |
| 用量环、SSH 远程、cc-connect | ✗ / ✓（拉取 `.pi/agent/sessions/*/*.jsonl`）/ — |

## Cursor（编辑器 Agent）

Cursor 的 Agent（Composer），id `cursor`。代码在 `cursor.rs`。本机编辑器可测；`agent` CLI 的 `store.db` 没样本，不读。云端 Background Agent 不加载用户级 `~/.cursor/hooks.json`，不接。

没走 Claude Code 兼容层：钩子文件是整份共享的 `~/.cursor/hooks.json`，事件名是驼峰，回包是 `{permission}`，会话转录没有时间戳和标题。

| 层 | Cursor |
|---|---|
| 配置 | `~/.cursor` 在才装；「安装/修复」合并进 `~/.cursor/hooks.json`（补 `version: 1`，只增删 `command` 里含 `fuyu-agent-` 的条目，别人的钩子保留）；Cursor 保存后会自己重载 |
| 钩子 | `sessionStart`、`beforeSubmitPrompt` 记运行中，`stop` 记完成，`sessionEnd` 记空闲。不再装 `beforeShellExecution`、`beforeMCPExecution`：启动时（非开发 lane 且家目录允许自动改钩子）和点「安装/修复」都会删掉以前写上的这两条浮屿条目（别人的钩子和浮屿状态钩子保留，写坏的文件不碰）。`ask` 在「全部运行」里会变成「钩子请求了批准」，盖掉 Cursor 自己的运行模式。Windows 上 Cursor 用 PowerShell 跑钩子（3.32.25 的程序文件里 `hookCommandsArePowerShell`），命令和 Claude Code 用同一种写法；0.4.2-beta.2 及更早写的 `cmd.exe /d /s /c "if exist …"` 在 PowerShell 里不会执行 |
| 会话 | `~/.cursor/projects/<工作区>/agent-transcripts/<id>/<id>.jsonl`（只认主转录，跳过子目录里的子代理和压缩记录）。标题先读 `conversation-search.db` 的 `conversations`，再被 `~/.cursor/ai-tracking/ai-code-tracking.db` 的 `conversation_summaries` 盖过；都没有时用第一句提问。模型和推理档读 `state.vscdb` 的 `cursorDiskKV` 里 `composerData:<id>` 的 `modelConfig`（`modelName` 为 `default` 的不算），上下文 token 读 `contextTokensUsed`。工作区目录名按真实路径逐段对上。阶段看转录末尾：`turn_ended` 的 `error` 算失败，其余 `turn_ended` 算完成，最后一条是用户或工具调用算运行中；`composerHeaders` 或 `composerData` 里有 `unfinishedRunAt` 时仍算运行中 |
| 状态灯 | ✓ `agent-cursor-running.flag` |
| 等你 | ✗ 没有等你事件。岛上审批挂起时算等你 |
| 岛上审批 | 不拦命令。`/cursor/permission` 还在，给尚未摘掉的旧钩子用：不在岛上挂卡片，与浮屿未运行时脚本的兜底回答一致直接回 `{"permission":"ask"}`（绝不兜底回 `allow`，只有岛上明确点了允许的决策才映射为 `allow`，拒绝回 `deny` 并带 `user_message` / `agent_message`）。写文件没有可挂起的 before 钩子 |
| 回复标记 | ✗ 没有确认过可以独占、又不会盖住用户规则的用户级规则文件 |
| 点会话跳过去 | ✓ 编辑器和 Agents 窗口里的会话（找不到终端进程）发 `cursor://anysphere.cursor-deeplink/agent?id=<会话 id>`，Cursor 打开 Agents 窗口并选中那一条（A18，#967；Mac 上用 `open` 发链接实测过，岛上点和 Windows 未实测，A19）；在终端里跑的照旧找终端；会话 id 不合格时退回激活 Cursor 窗口、按项目文件夹名挑 |
| 用量环 | ◐ 默认关（B78）：只读 `state.vscdb` 的 `ItemTable` 里 `cursorAuth/accessToken` 和 `cursorAuth/stripeMembershipType`，新版 Cursor 在 macOS 上把 Token 存成 `cursor-safe-storage:v1:` 加 Chromium Safe Storage 密文，用钥匙串里 `Cursor Safe Storage`（账户 `Cursor Key` 或 `Cursor`）的密码解密（PBKDF2-SHA1 + AES-128-CBC，第一次系统会问是否允许）；用 Bearer 向 `api2.cursor.sh` 的 `DashboardService/GetCurrentPeriodUsage` 查本计费周期已用比例（不用 checksum），内环是本月，悬停附带 Auto 和指定模型的比例；这是未公开接口，最多 5 分钟一次。没装、没登录或解不开时环不出现。macOS 2026-11-19 用真账号实测通过；Windows 上同样加密，用 `%APPDATA%\Cursor\Local State` 的 `os_crypt.encrypted_key`（`DPAPI` 前缀，`CryptUnprotectData` 解封）做 AES-256-GCM 解密（`v10` + 12 字节 nonce + 密文 + 16 字节标签，B86），存法已在 Windows 真机核对，岛上显示待实测（#896、#1013）。做法的出处见 [cursor-usage-api.md](../../research/agent/cursor-usage-api.md) |
| SSH 远程、cc-connect | ✗ Remote-SSH 的钩子在远端执行，CLI 会话格式未核实 / — |
| 不读 | `state.vscdb` 里 `composerData` 和用量环那两个 `cursorAuth/` 键以外的键（`agentKv` 这类大块）、超过 1MB 的 `composerData`、`hasBlockingPendingActions`（进行中的会话也会是 true，不能当成等你）、`~/.cursor/chats/**/store.db`（CLI，本机没有样本） |

## 豆包桌面端（B109）

字节跳动豆包桌面客户端，id `doubao`。代码在 `doubao.rs`。无公开 hook 且本地 DB 加密，仅通过 Windows 顶层窗口标题识别当前单窗口对话，待真机实测（#1665）。

| 层 | 豆包桌面端 |
|---|---|
| 进程与防误识别 | 优先取进程镜像路径，受保护进程 `OpenProcess` 失败时通过 `TH32CS_SNAPPROCESS`（`win32::process::process_names_by_pid`）回退按 PID 查进程文件名；经 `system::browsers::is_browser` 排除全部已知/注册浏览器并限定 `Doubao.exe` / `doubao`，避免把标题含「- 豆包」的浏览器标签页误识别为桌面端 |
| 会话与三态 | 解析单窗口标题 `会话名 - 豆包` / `会话名 — 豆包` / `会话名 - Doubao`（忽略裸「豆包」页）；区分可见/最小化、托盘隐藏（无可见窗口但进程仍在跑，保留上次对话且 `closed: false`）与已关闭（进程不在时标 `closed: true` 并在时间窗内保留） |
| 钩子、状态灯、审批、回复标记、SSH 远程 | ✗（仅会话记录） |
| 点会话跳过去 | ✓ 在 Windows 上通过同一套 `TH32CS_SNAPPROCESS` 兜底定位可见或隐藏主窗口并恢复置顶；托盘隐藏无窗口时重唤 `Doubao.exe` 并轮询等待窗口出现，未找到时提示未运行或收在托盘 |

## Hermes（B109）

Hermes CLI / 多 profile 会话，id `hermes`。代码在 `hermes.rs`。只读本地 SQLite，待真机实测（#1665）。

| 层 | Hermes |
|---|---|
| 数据目录 | 按顺序去重扫描 `HERMES_HOME`、`%LOCALAPPDATA%\hermes`、`%LOCALAPPDATA%\.hermes`、`~/.hermes`；每个根目录下同时读取根 `state.db` 与 `profiles/*/state.db` |
| 会话 | 只读打开 `sessions` 表（`SQLITE_OPEN_READ_ONLY` + 文件/WAL 时间戳缓存），过滤 `parent_session_id IS NULL`、`archived = 0`、`hidden = 0`；兼容秒/毫秒/ISO 时间戳及精简表结构；来自子 profile 的会话以 `<profile>:<id>` 去重并在标题前缀 `[<profile>]`；未结束（`ended_at IS NULL`）算运行中（超时转 `stale`），已结束算完成 |
| 钩子、状态灯、审批、回复标记、SSH 远程 | ✗（仅会话记录） |
| 点会话跳过去 | ◐ 走通用的终端 / 编辑器目录与标题匹配 |

## 通用第三方代理接入（B71）

不改浮屿源码即可接入任意第三方 Agent（`third_party.rs`）：

- **状态灯**：`fuyu-agent-running`、`fuyu-agent-status`、`agent-<id>-running.flag` 和 `agent-status.json` 放开任意合法第三方 provider id（`[A-Za-z][A-Za-z0-9_-]{0,31}`，非内置 id），自动归入 `snapshot.others` 驱动岛上状态灯（蓝 / 绿 / 黄 / 10 分钟超时），支持 `clear_agent_status` 清除。
- **会话列表**：扫描三处来源并合并进 `list_agent_sessions`（显示通用机器人图标与自定义名称，支持按工作目录与标题跳转终端）：
  1. `<fuyu-home>/agent-third-party/<provider>/` 下直接放入的 `.jsonl`（兼容 Claude Code、pi、Droid 记录格式）或 `.json` 会话描述文件；
  2. `<fuyu-home>/agent-providers.json`（或 `agent-third-party/config.json`）配置的 `{ id, name, sessionsDir }`；
  3. `agent-status.json` 中第三方条目附带的 `sessionsDir` / `transcriptDir` 字段。

## Orca 里的其他会话（B127）

Orca 不是一家代理，是会话的另一个来源（`orca_sessions.rs`）：上面各家和第三方都没列出的会话，再从 `orca agent list --json` 补。只读，只在本机、Orca 开着、设置 `agentOrcaSessions`（默认开）打开时运行。

- **什么时候问**：后台线程跑命令，扫描会话只读内存里上一次的结果。岛展开时每 20 秒，补出来的会话里有正在干活或等你的时每 10 秒；收起时 60 / 20 秒，省电模式收起时 180 / 45 秒；连着失败 3 次就清空，改成 5 分钟一次。Orca 没开时只看一眼系统的应用列表，不起子进程；Windows 上收进托盘、没有窗口时按进程认；只认自带命令行的那个 `orca.exe`，同名的别的程序跳过。
- **状态**：`working` 是进行中，`blocked`、`waiting` 是等你，`done` 是已完成。只收 `hostId` 为 `local` 的。没有模型、当前工具、待办和上下文用量，Orca 不给。
- **代理名**：Orca 的名字对应到已接入的那家（`provider_for_agent`，`claude-agent-teams` 算 Claude Code，`opencode2` 算 opencode），认不得的按第三方代理显示。
- **不重复**：在列表截到 12 条之前比，任一条对上就只留原来那张卡：钩子记过这个 Orca 会话号（`agent-orca-chats/<会话号>.json`）；同一家会话的进程环境里 `ORCA_AGENT_SESSION_ID` 或 `ORCA_PANE_KEY` 是它；同一家、目录对得上且标题或回复开头一样；同一家、都在进行中或更新时间相差 2 分钟内，且目录相同，或者 Orca 没给目录（文件夹工作区）、代理在工作区的子目录里。最后这条是猜的，所以一张卡只配一个 Orca 会话，目录相同的先配；进程确实跑在别的应用、别的 Orca 聊天或面板里的不配；目录不完全相同时，标题和回复都对不上的也不配。对上过的配对会记住，直到 Orca 那条消失，免得列表稍旧时又冒出第二张卡；猜的配对靠「对不上」拆开：有别的会话确实对上那张卡；Orca 那条在等你，浮屿这条却在它开始等之后还在动、或早已结束；两边都停下了，标题和回复都对不上（回复不足 12 个字不算数）。后两种要等 Orca 的列表重新读过、仍然对不上才拆，拆开的这一对不再猜。对不上的一开始也不配，所以正在等你的卡不会被同目录新开的会话吞掉。Orca 那条单独忙了 2 分钟以上，就当作浮屿读不到它，忙的时候不再猜；只是开着还没说话的不算，两边同时停下时可以再合。浮屿那条只是超出时间范围时，配对留着。宁可少列：同一家既有列得出的、又有列不出的会话时，后者可能不显示。
- **能做什么**：点击跳回 Orca 的那个聊天，终端里的按面板号找到标签页再切过去。手机上能看，不能发消息：Orca 不给代理自己的会话号，没法接着那次对话发。
- **过期和提醒**：已完成和等你的超出列表时间范围就不列；进行中的不管列表范围多大，最多留 6 小时，30 分钟没有更新就显示「可能中断」，不再算忙（别家是 10 分钟；Orca 的列表要隔一阵才读一次，放宽一些）。等你的满 1 小时没有更新，卡片还在，但不再算忙：不加快扫描，也不防休眠。刚进列表时已经等了 5 分钟以上、或之前提醒过的同一次等待，不再提醒。
