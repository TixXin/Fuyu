# ZCode 能否从外部向已有会话发消息

> 日期：2026-12-20。问题：ZCode（智谱 AI 编程桌面应用 / CLI）能不能从外部往一个已有会话发一条消息，浮屿手机端能否安全适配回复（issue #2192）。范围：本机 macOS 安装环境核查；一手开源仓库 `zai-org/ZCode`（`main` 分支 `82a618d4`，同步至 v4.2.0，2026-12-07；9,239 star）源码与文档、v4.2.1 官方更新日志；对照浮屿现有 `control/l1.rs`、E113.19.28 结论表、`transcript/locate.rs` 与 `mobile-agent-protocol.md`。本机未安装 ZCode，所有结论均基于一手源码与官方文档，未做真机实测。相关任务：E131。

## 结论

**有条件能**，但需明确区分「桌面版」和「独立 CLI 版」，且 CLI 续接存在两项重大限制：

1. **ZCode 桌面版（正在运行的 GUI 会话）：不能。**
   - 没有本机外部 HTTP / WebSocket / Unix Socket API（内部仅 `Renderer <--MessagePort--> Host <--stdio NDJSON--> zcode app-server --stdio`；官方手机远控走外连云端 relay）。
   - 没有会话级 URL Scheme（`zcode://` 仅支持 `oauth/callback`、`payment/callback`、`workspace/open?path=...`、`share/import?code=...`，不支持 `sessionId` 跳转或发消息）。
   - 不能在桌面版开着时用外部 CLI 写 `~/.zcode/cli/db/db.sqlite`：桌面版 `zcode app-server` 在内存里维护 V4 `ConversationSnapshot` / `ProductProjection` 与 `CommandInbox`，没有外部 SQLite 写入监听，强行外写会造成桌面界面不同步和状态分叉。
   - 桌面版 L2 辅助功能（AX）当前暂不可安全实现：Electron 渲染窗口标题固定为 `ZCode`、无会话跳转 URL、无 `AXURL` 或标题中的会话 ID 锚点（`data-session-id` / `data-testid` 仅在 DOM 侧），缺少类似 Claude 桌面版（`claude://` + 窗口标题）或 Antigravity 桌面版（`AXURL /c/<id>`）的防串会话校验机制；且本机未装 ZCode，无法探测真实 AX 树。
2. **ZCode 独立命令行版（`zcode` CLI / TUI）：有条件能。**
   - **运行在终端里的 `zcode` TUI**：若拆分 `zcode` 的桌面 / CLI 宿主识别并补齐 ZCode SQLite `transcript` 读取，可复用浮屿现有的 L1 终端注入（tmux / WezTerm / VS Code）和 macOS L2 普通终端（Terminal / iTerm2 / Ghostty）。
   - **已关闭的会话经 `zcode --resume` 后台续接**：ZCode CLI 原生支持 `zcode --resume <sessionId> --cwd <dir> --mode <mode> --workflow-mode disabled --output-format stream-json --prompt <text>`，且与桌面版共用 `~/.zcode/cli/db/db.sqlite`、`~/.zcode/v2/provider_config.json` 与共享凭据库。但有**四项硬约束**：
     1. **仅限桌面版未运行（或该会话未在桌面版打开）时**，避免与桌面版 `app-server` 内存态分叉；
     2. **权限竞速硬伤**：`--prompt` 不传 `--mode` 时**默认 `yolo`**（跳过常规审批，违背浮屿手机远控禁止 `bypassPermissions` 的安全红线）；若显式传 `--mode build` 或 `edit`，ZCode headless 的 `DenyPermissionBroker` 会在下一个微任务立刻返回 `deny`，在 `racePermissionResponders` 中 0ms 击败并 `abort` 掉 `PermissionRequest` Hook，导致**浮屿手机/岛上审批弹窗来不及生效，所有需审批的工具调用会被 ZCode 直接拒绝**（`plan` 只读分析与 `edit` 下的文件编辑不受审批阻断，但 `Bash` 等需批工具会直接失败）；
     3. **桌面版默认不往 `PATH` 安装 `zcode`**：桌面安装包仅内置 `ZCode.app/Contents/Resources/glm/zcode.cjs` 供 Electron `ELECTRON_RUN_AS_NODE=1` 拉起，只有另装 ZCode 命令行版（`~/.local/bin/zcode`，依赖 Node 24）的用户才有 `zcode` 命令；
     4. **不支持 CLI 传 `--model` / `--effort`**，且浮屿目前缺少 ZCode SQLite 的 `transcript` 读取器（手机端当前无法看 ZCode 完整对话历史）。

**决策建议**：如果目标用户主要使用 ZCode 桌面版（如 #2192 反馈场景），建议**暂保留 `UNSUPPORTED` 并在文档与 issue 中说明上述原因**（用户可走浮屿「桌面视图」或 ZCode 自带的官方手机远控绕过）；若确认要服务独立 `zcode` CLI 用户，则按文末方案先补 ZCode SQLite `transcript` + 宿主区分，再上 L1 终端注入与受限的 `zcode-cli` 续接（须过手机远控安全审查与真机验证）。

### 控制面一览

| 控制面 | 现状（源码核实） | 能否用于手机回复 | 主要限制 / 原因 |
|---|---|---|---|
| CLI 后台续接（`zcode --resume`） | 支持 `--resume <id> --prompt <text> --cwd <dir> --mode <plan\|build\|edit\|yolo\|guarded> --output-format stream-json` | **有条件能** | 桌面版运行中会状态分叉；桌面版不装 `zcode` 到 PATH；默认 `yolo` 违背安全红线；`build`/`edit` 下 `DenyPermissionBroker` 竞速秒拒工具审批；无 `--model`/`--effort` |
| 终端直写（L1 tmux / WezTerm / VS Code；L2 Terminal / iTerm2 / Ghostty） | 独立命令行版 `zcode` 在终端跑 TUI | **有条件能** | 仅限终端内运行的 `zcode` TUI；目前 `l1.rs` 把 `zcode` 一律归入 `is_gui_provider`，且 `transcript/locate.rs` 尚未支持 ZCode SQLite（L2 终端核对强依赖 transcript） |
| 本地 API / IPC / Socket | 桌面版无外部监听端口；`zcode --web` 才开本地 HTTP/WS | **不能** | 桌面版内部是私有 Electron IPC / MessagePort + stdio NDJSON；官方手机远控走云端 relay |
| URL Scheme / Deep Link | 仅 `oauth/callback`、`payment/callback`、`workspace/open?path=`、`share/import?code=` | **不能** | 无 `sessionId` 跳转路由，无发消息路由 |
| Hooks | 7 个生命周期事件（`~/.zcode/cli/config.json`），浮屿 B53 已接入 | **不能** | 被动回调，无法从外部发起新回合或注入用户消息 |
| 桌面版 L2 辅助功能（AX） | Electron 应用（`dev.zcode.app`），默认 Enter 发送 | **暂不可安全实现** | 无会话级 URL 跳转，窗口标题固定 `ZCode`，缺少确定性 `WRONG_SESSION` 校验锚点，且本机未装 ZCode 无法验证 AX 树 |

## 详细

### 1. 本机安装核实（2026-12-20，macOS）

在本机只读检查以下位置，均**未发现** ZCode 桌面版或命令行版安装痕迹：

- 应用目录：`/Applications`、`~/Applications`（无 `ZCode.app` 或 `ZCode Preview.app`）
- 用户配置与数据：`~/.zcode`、`~/Library/Application Support`、`~/Library/Preferences`、`~/Library/Containers`、`~/Library/Group Containers`
- 命令行与包管理器：`PATH`（`command -v zcode` 无结果）、`~/.local/bin`、`~/.cargo/bin`、`npm list -g`、`brew list`
- Spotlight 索引：`mdfind -name "ZCode"` 无结果

### 2. ZCode 架构、会话文件与凭据存储

根据 `zai-org/ZCode` 源码（`docs/zcode-protocol.md`、`docs/zcode-agent-app-integration.md`、`docs/settings-storage-management.md`）：

- **进程拓扑**：ZCode 桌面版（Electron，正式版 bundle ID `dev.zcode.app`，预览版 `dev.zcode.app.preview`）为每个 BrowserWindow 启一个 Local Host，按 `workspaceKey = workspaceIdentity?.trim() || workspacePath` 隔离启动 `zcode app-server --stdio` 子进程，通过 LF 分隔的 stdio NDJSON 通信（V4 协议：`conversation/<sessionId>` 订阅 + `v4/command` 写入）。
- **打包形态**：
  - 桌面版将 Agent JS bundle 打包在 `resources/glm/zcode.cjs`，由内置 Electron Node 运行时（`ELECTRON_RUN_AS_NODE=1`）拉起，**不会向系统 `PATH` 安装 `zcode` 命令**（`packages/shared/src/zcode-agent-runtime.ts`、`docs/zcode-agent-app-integration.md`）。
  - 独立命令行版（`pnpm build:zcode` 发行包）通过安装脚本装到 `~/.zcode/runtime` 并在 `~/.local/bin` 创建 `zcode` 命令，依赖 Node.js（源码要求 24.14.0）；支持无参进 TUI、`--web` 启本地 Web 服务，其余参数交给 Agent CLI（根目录 `README.md`）。
- **会话与配置文件路径**：
  - 会话数据库：`~/.zcode/cli/db/db.sqlite`（WAL 模式 + `busy_timeout`；可通过 `ZCODE_SESSION_DB_PATH` 或 `~/.zcode/cli/config.json` 的 `storage.dir` 重定向；桌面版与 CLI 共用此库，浮屿 `zcode.rs` 当前复用 `opencode.rs` 只读扫描此库）。
  - 运行与 Hook 配置：`~/.zcode/cli/config.json`（含 `hooks.enabled`、`hooks.events`、`storage.dir` 等）。
  - 个人模型配置：`~/.zcode/v2/provider_config.json`（可由 `ZCODE_DATA_BASE_DIR` 或 `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` 重定向）。
  - 共享登录凭据：`~/.zcode/v2/credentials.json` + 系统钥匙串（`apps/zcode-cli/packages/adapters/src/auth/shared-credentials.ts`），桌面版与 CLI 共用同一套 OAuth / BigModel / Z.ai 凭据存储。
  - 桌面任务索引：`~/.zcode/v2/setting.json` 与 `~/.zcode/v2/*.sqlite`（受桌面「数据存储路径」设置 `setting.json.dataBaseDir` 影响，但 agent 侧 `db.sqlite` 不自动跟随）。

### 3. 各外部控制面源码核查

#### 3.1 CLI 续接与非交互参数

`apps/zcode-cli/packages/cli/src/arguments.ts`、`resume.ts`、`run.ts`、`prompt-command.ts` 与 `apps/zcode-cli/docs/usage/02-cli-reference.md`、`06-sessions.md` 确认：

- 续接已有会话并发送非交互消息的完整命令形式为：
  ```sh
  zcode --resume <sessionId> --cwd <path> --mode <plan|build|edit|yolo|guarded> --workflow-mode disabled --output-format stream-json --prompt <text>
  ```
- 关键参数约束：
  - `--prompt` / `-p` **必须带非空文本参数**（支持 `--prompt=<text>` 连写以防 `-` 开头被当选项），不支持类似 `codex exec resume ... -` 从 stdin 读正文。
  - `--resume <sessionId>` 与 `--continue` / `-c` 互斥；`resume.ts` 直接将 `resumeSessionId` 交给 `createZCodeApp({ resume: true, sessionId })` 从 `db.sqlite` 恢复历史并写入新回合。
  - `--output-format stream-json` 输出 NDJSON 事件流，正常结束时打印 `type: "result"` 行；同时支持 `--attach <path>` 重复传附件。
  - **不支持的参数**：`02-cli-reference.md` 明确列出不支持 `--print`、`--model`、`--settings`、`--max-turns`、`--allowed-tools`、`--permission-mode`（模型只能在 `~/.zcode/v2/provider_config.json` 配置，不能通过命令行切换）。
  - 退出语义：`prompt-command.ts` 会等待所有后台子代理、Bash 和 workflow 通知回合全部结算后才退出。

#### 3.2 Headless 权限模型与 `DenyPermissionBroker` 竞速陷阱（核心阻塞点）

源码核查发现一个官方文档未展开、但对浮屿手机远控至关重要的运行时行为：

1. **缺省为 `yolo`**：`apps/zcode-cli/packages/cli/src/run.ts` 定义 `DEFAULT_HEADLESS_PROMPT_MODE = "yolo"`；不显式传 `--mode` 时，`-p` 模式会跳过常规工具审批。这与浮屿 `docs/architecture/plugins/mobile-agent-protocol.md` 明确禁止 `bypassPermissions` 的安全边界冲突。
2. **非 `yolo` 模式下的 Hook 竞速秒拒**：
   - `prompt-command.ts` 构造无交互运行时，传入 `permissionBroker: createHeadlessPermissionBroker()`（`headless-workflow.ts`）。除 `CreateWorkflow` / `AmendWorkflow` 外，所有工具请求都委托给 `DenyPermissionBroker`（`apps/zcode-cli/packages/core/src/permission/broker.ts`）。
   - `DenyPermissionBroker.requestPermission` 是无阻塞 `async` 函数，在 `guarded` 模式下立刻抛 `No permission client configured`，在其他模式（`build`、`edit`、`plan`）下**立刻 resolve `{ decision: "deny", reason: "ZCode requested permissions to use <Tool>, but you haven't granted it yet." }`**。
   - `apps/zcode-cli/packages/core/src/tool/executor/permission-request.ts` 通过 `racePermissionResponders`（`permission-responder-race.ts`）让 `requestBroker` 和 `runHooks`（即 `PermissionRequest` Hook）**并发竞速**，先返回者胜出并立即 `abort` 败者。
   - 由于 `DenyPermissionBroker` 在下一个微任务（亚毫秒级）即返回 `deny`，外部进程形态的 `PermissionRequest` Hook（浮屿的 `fuyu-agent-approval.sh` / `.ps1`）尚来不及拉起即被取消。结果是：**在 `zcode --prompt --mode build` 下，浮屿手机端和岛上的审批卡无法工作，任何需要审批的写入或命令工具都会被直接拒绝**；在 `--mode edit` 下文件编辑放行，但 `Bash` 等命令仍被直接拒绝；只有 `--mode plan`（只读分析）不受此影响。
   - 此外，若未固定 `--workflow-mode disabled`，`createHeadlessPermissionBroker` 还会自动放行 `CreateWorkflow` / `AmendWorkflow`。

#### 3.3 与运行中桌面版的状态分叉（Split-Brain）

- `docs/zcode-protocol.md` 和 `apps/zcode-cli/packages/bootstrap/src/zcode-protocol-v4/cold-session-resume.ts` 确认：桌面版 `zcode app-server --stdio` 进程只在会话**不在内存注册表**时经 `ColdSessionResumeCoordinator` 从 `db.sqlite` 冷恢复；一旦会话驻留在桌面版内存中，所有 UI 展示和写入均以内存 `ConversationTopicPublisher` + `CommandInbox` 为权威源，没有 SQLite 外部变更监听。
- 尽管 `db.sqlite` 开启了 WAL 与 `busy_timeout`（`migration-runner.ts`），并发写库本身不一定会立刻报 `SQLITE_BUSY`，但在桌面版已打开该会话时从外部 `zcode --resume` 写入新回合，会导致桌面界面看不到新消息、后续在桌面继续发送时状态与 `logEpoch` 错乱。

#### 3.4 URL Scheme、本地 API 与 Hooks

- **URL Scheme**：`packages/desktop/src/main/desktopDeepLinkUrl.ts` 与 `desktopOAuthDeepLink.ts` 仅处理 `zcode://oauth/callback`、`zcode://payment/callback`、`zcode://workspace/open?path=<dir>`、`zcode://share/import?code=<code>`。没有任何会话定位或消息发送路由。（`docs/mobile-remote-control-android.md` 中的 `zcode://remote?...` 仅由 ZCode Android App 壳消费，用于打开 `https://zcode.z.ai/remote`。）
- **本地 API / IPC**：检查 `packages/desktop/src/main/index.ts` 与 `webRemoteControlManager.ts`，桌面版主进程不开启本地 HTTP / WebSocket / Unix Socket 外部接口；ZCode 自身的手机远控通过 `WebRemoteControlDeviceTransport` 外连云端中继服务实现。只有独立运行的 `zcode --web`（`packages/server`）会监听 `127.0.0.1:<port>`。
- **Hooks**：`docs/hooks-runtime-contract.md` 与 `apps/zcode-cli/docs/usage/09-hooks.md` 确认仅支持 7 个被动生命周期事件，且会话启动时取配置快照，不能用来从外部主动发起回合。
- **近期更新（v4.2.0 / v4.2.1，2026-12）**：官方更新日志主要涵盖模型扩展（Gemini 4、MiniMax M4、Google 官方接口）、会话撤销重做、工作流额度与 Computer Use 修复，未新增外部发消息 API、会话级 deep link 或 headless 审批通道。

#### 3.5 桌面版 L2 辅助功能（AX）评估

对照浮屿现有 Claude 桌面版（`claude_desktop.rs`）和 Antigravity 桌面版（`antigravity_desktop.rs`）的 L2 安全要求，ZCode 桌面版当前缺少关键校验锚点：

- Claude 桌面版有 `claude://claude.ai/epitaxy/local_<id>` 精确切会话 + 窗口网页标题 `<会话标题> - Claude Code` 核对；Antigravity 桌面版有侧栏 AX 链接 + `AXWebArea` 的 `AXURL`（`/c/<id>`）精确核对；两者均有 `transcript` 落盘核对回车后确实开启了新回合。
- ZCode 桌面版：① 无会话级 deep link（`zcode://workspace/open` 只到工作区目录）；② `packages/desktop/src/renderer/index.html` 固定 `<title>ZCode</title>`，源码中未发现按当前会话 ID 更新窗口标题或页面 URL 路由的机制；③ `ConversationComposer.tsx`（桌面端默认 Enter 发送）与 `docs/conversation-session-ui-testid-contract.md` 的 `data-session-id` / `data-testid` 属于 DOM 属性，不保证透出到 macOS Accessibility 树；④ 浮屿尚未实现 ZCode SQLite `transcript`，缺少 `turn_started_in` 发送后核对闭环；⑤ 本机未装 ZCode，无法做真实 AX 树探测与验证。

### 4. 对照浮屿仓内现有做法

- **`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs`**：
  - `is_gui_provider`（289 行）当前无条件将 `"zcode"` 归为 GUI 代理。
  - 实际影响：对已关闭的会话，`resolve_l1_channel_with` 直接被 `is_gui_session_with_product` 拦截返回 `None`，`l3_reason_code` 返回 `UNSUPPORTED`。而正在运行的终端进程（`!ctx.chain.is_empty()`）虽然走 `tmux` / `wezterm` / `vscode` 探测在 `is_gui_session_with_product` 之前，但若没命中三者且落在普通终端（Terminal / iTerm2 / Ghostty），L2 `fuyu.terminal`（`terminal_session.rs`）仍会因缺少 `transcript`（`latest_cursor_in` 返回 `None`）报 `NO_TRANSCRIPT`。
- **`docs/tasks/0-archive/E/E113.19.28.md` 结论表**：将「WorkBuddy、豆包、ZCode 等桌面 App」统一归为不能（`UNSUPPORTED`），当时尚未区分 ZCode 桌面版与独立 CLI 版。
- **`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/locate.rs`**：目前只支持 `claudeCode`、`antigravity`、`codex`、`dsh`、`workbuddy`、`cursor` 六家，未接入 `zcode`（和 `opencode`）的 SQLite 会话记录读取。
- **其他 CLI 续接对照**（`control/l1.rs`）：
  - `claude-cli`：`claude --resume <id> -p --output-format stream-json --verbose --include-partial-messages [--permission-mode ...] [--model ...] [--effort ...]`（stdin 传正文，支持流式增量）
  - `codex-cli`：`codex exec resume [--model ...] [-c model_reasoning_effort=...] -- <id> -`（stdin 传正文）
  - `agy-cli`：`agy --conversation <id> --output-format stream-json [--mode ...] [--model ...] [--effort ...] -p=<text>`（参数连写）

### 5. 若决定实现（仅限独立 ZCode CLI 路径）的技术方案

如总管或用户决定推进 ZCode 独立 CLI 路径（桌面版继续明确返回 `UNSUPPORTED`），需按以下范围实现并通过所有手机远控闸门：

#### 实现步骤

1. **补齐 ZCode SQLite `transcript` 只读解析**：
   - 在 `transcript/` 新增对 `~/.zcode/cli/db/db.sqlite`（复用 `zcode.rs` 路径解析与 `opencode.rs` 的 SQLite 只读连接）的消息分页与尾部读取，使手机端既能查看历史，也能支持 L2 终端的 `turn_started_in` 核对。
2. **区分 ZCode 桌面版与 CLI 宿主**：
   - 类似 `antigravity_focus::Product`（`Desktop` / `Cli`），结合进程树 / `host_exe` / `session_records` 区分会话来自桌面版 `ZCode` 进程还是终端里的 `zcode` CLI；桌面版正在运行或桌面版归属会话继续归 GUI 并返回 `UNSUPPORTED`。
3. **接入 L1 `zcode-cli` 与 L1/L2 终端通道**：
   - 终端中正在运行的 `zcode` TUI：自动走 `tmux` / `wezterm` / `vscode`（L1）与 macOS `fuyu.terminal`（L2）。
   - 已关闭的 CLI 会话且桌面版 `ZCode` 进程未运行：在 `control/l1.rs` 新增 `L1Channel::ZcodeCli { cli, cwd, session_id }`，查找 `PATH` / `~/.local/bin` 中的 `zcode`，构造参数：
     `["--resume", session_id, "--cwd", cwd, "--mode", mapped_mode, "--workflow-mode", "disabled", "--output-format", "stream-json", format!("--prompt={prompt}")]`
     - `permissionMode` 严格映射：`default` → `build`、`acceptEdits` → `edit`、`plan` → `plan`；**绝不默认省略 `--mode`，绝不允许 `yolo`**。
     - `effort_options()` 返回 `None`，不传 `--model` / `--effort`。
     - 同步记录子进程句柄供 `interrupt::track` 停止；可按需消费 `stream-json` 转发状态或退出校验。
     - 必须在 UI / 协议文档说明：`build` / `edit` 模式下受 ZCode 上游 `DenyPermissionBroker` 竞速限制，需审批的工具调用会被直接拒绝。

#### 预计改动文件

- `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/locate.rs`、`parsers.rs`、`paging.rs`、`watch.rs`、`mod.rs`（新增 ZCode SQLite 只读 transcript 支持）
- `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/zcode.rs`（导出数据库路径解析与桌面进程运行探测）
- `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs`、`interrupt.rs`、`tests.rs`（拆分 `is_gui_provider` 的 ZCode 桌面/CLI 判断、新增 `L1Channel::ZcodeCli` 与 `build_zcode_resume_args`）
- `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/terminal_session.rs`（确认 ZCode TUI 终端计划与单测）
- `src/desktop/ui/features/agent-status/host/controlHost.mjs`（核对 `permissionModes` 透传，不放开 `steer`）
- `docs/architecture/plugins/mobile-agent-protocol.md`、`docs/architecture/platforms.md`、`docs/tasks/0-archive/E/E113.19.28.md`（同步能力表与限制说明）

#### 必须通过的手机远控安全闸门与审查项

1. **调用方权限闸门（`src/desktop/ui/features/agent-status/host/desktopControlGate.mjs`）**：沿用 `agents.control/v1` 的 `callerAllowed` 把关，仅放行市场/开发/内置来源的 `@fuyu/mobile-bridge` 宿主及已获 `computer:control` 授权的插件宿主。
2. **禁止权限绕过与参数注入**：
   - `session_id` 必须过 `transcript::valid_session_id`（拒绝 `-` 开头、路径穿越、空字节）；
   - 正文必须用 `--prompt=<prompt>` 连写防止被 `parseArgs` 误解为选项，且受 32 KiB 上限约束；
   - 强制显式传 `--mode`（仅白名单 `build` / `edit` / `plan`，**禁止省略导致回落 `yolo`**）与 `--workflow-mode disabled`（防止 `CreateWorkflow` 自动放行）；
   - 终端注入通道沿用 `validate_terminal_text`（拒绝除 `\n`/`\t` 外的控制字符与 ESC 序列）。
3. **防状态分叉闸门**：探测到 ZCode 桌面版进程运行中时拒绝 `zcode-cli` 后台续接（回 `UNSUPPORTED` 或 `SESSION_BUSY`），避免并发写 `db.sqlite` 造成桌面版内存态分叉。
4. **换模型安全审查与 Mac 真机实测**：实现涉及手机远控写路径，合入前需按任务要求换模型做独立安全审查，并在安装了 ZCode 的 Mac 上用新建测试会话实测验证（包含验证 `build` / `edit` / `plan` 实际权限行为）。

## 来源

查询日期：2026-12-20。

- ZCode 开源仓库与版本信息：https://github.com/zai-org/ZCode （`main` @ `82a618d4`，2026-12-07 同步至 v4.2.0，9,239 star）
- ZCode 根目录 README（命令行版安装与 `--web` / TUI 说明）：https://github.com/zai-org/ZCode/blob/main/README.md
- ZCode CLI 快速开始、命令参考、配置、权限、会话与 Hooks 文档：
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/01-quickstart.md
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/02-cli-reference.md
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/03-config.md
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/05-permissions.md
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/06-sessions.md
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/09-hooks.md
- ZCode CLI 源码（参数解析、resume、prompt 执行、headless broker 与权限竞速）：
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/cli/src/arguments.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/cli/src/run.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/cli/src/resume.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/cli/src/prompt-command.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/cli/src/headless-workflow.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/core/src/permission/broker.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/core/src/tool/executor/permission-flow.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/core/src/tool/executor/permission-request.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/core/src/tool/executor/permission-responder-race.ts
- ZCode 协议、存储、凭据、打包与冷恢复：
  - https://github.com/zai-org/ZCode/blob/main/docs/zcode-protocol.md
  - https://github.com/zai-org/ZCode/blob/main/docs/zcode-agent-app-integration.md
  - https://github.com/zai-org/ZCode/blob/main/docs/settings-storage-management.md
  - https://github.com/zai-org/ZCode/blob/main/docs/hooks-runtime-contract.md
  - https://github.com/zai-org/ZCode/blob/main/packages/shared/src/zcode-agent-runtime.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/adapters/src/storage/session-store/sqlite-session-store.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/adapters/src/storage/session-store/migration-runner.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/adapters/src/auth/shared-credentials.ts
  - https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/packages/bootstrap/src/zcode-protocol-v4/cold-session-resume.ts
- ZCode 桌面版 Deep Link、身份、远程控制与 UI 契约：
  - https://github.com/zai-org/ZCode/blob/main/packages/desktop/src/main/desktopDeepLinkUrl.ts
  - https://github.com/zai-org/ZCode/blob/main/packages/desktop/src/main/desktopOAuthDeepLink.ts
  - https://github.com/zai-org/ZCode/blob/main/packages/desktop/src/main/webRemoteControlManager.ts
  - https://github.com/zai-org/ZCode/blob/main/packages/desktop/scripts/desktop-product-identity.mjs
  - https://github.com/zai-org/ZCode/blob/main/packages/desktop/src/renderer/index.html
  - https://github.com/zai-org/ZCode/blob/main/packages/ui/src/v4/ConversationComposer.tsx
  - https://github.com/zai-org/ZCode/blob/main/docs/conversation-session-ui-testid-contract.md
  - https://github.com/zai-org/ZCode/blob/main/docs/mobile-remote-control-android.md
- ZCode 官网与近期更新日志（v4.2.0 / v4.2.1）：https://zcode.z.ai/
