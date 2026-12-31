---
status: active
task: E113
last_reviewed: 2026-12-09
---

# 浮屿下一代架构 PRD：多形态壳、非侵入式原生 Agent 接管与手机远控

> 状态：**已拍板（2026-12-09，用户确认 React Native + Expo、自托管部署、会员订阅覆盖运维、6 家 Agent 适配优先级与首批 8 个 Issue 立项，总纲任务 `E113`）**。前置调研：[ADE 生态红海与浮屿方向调研](../research/product/ade-native-bridge-and-fuyu-direction.md)、[项目架构全网调研](../research/plugin/native-bridge-and-multishell-architecture.md)。关联既有路线：[插件平台路线图 E88](plugins/roadmap.md)、[插件内核计划 E88.3](plugins/kernel-plan.md)、[`system-control/v1` 分级授权](plugins/system-control.md)、[桌面组件架构方案 #1609](history/desktop-widgets-plan.md)。

---

## 1. 产品背景、定位与非目标

### 1.1 一句话产品定位

将浮屿（Fuyu）从「单一悬浮岛工具」演进为 **以 `Fuyu Kernel`（Rust 平台能力 + Cordis 插件宿主）为核、多形态壳按需组合的桌面 AI 与效率中枢**：

- **在电脑前**：用户继续使用自己最习惯的**原生 AI App 与终端**（Antigravity、Claude Desktop、Cursor、WorkBuddy、Codex、Claude Code 等），浮屿以**灵动岛 + 桌面小组件**安静陪伴（状态、额度、审批、待办、日历、天气同步上桌面）。
- **离开电脑时**：装上手机远控插件，通过**局域网 / Tailscale / 开源自建或官方托管盲中继（全程 E2EE）**，在 **React Native + Expo 手机 App（亦支持自托管 Web 端）** 里查看全部原生会话实时对话历史、接收离线审批推送并一键决策、向原生会话发送下一轮指令或切换模式/effort，并在必要时按需截屏操控桌面任意软件。
- **架构哲学**：**万物皆插件、服务全互通、形态可拆装**——灵动岛、桌面小组件、手机远控、桌面操控、原生 App 适配器皆为平级插件，用户按需启停，关闭不用形态即零额外内存与权限。
- **商业与开源边界（Open-Core）**：核心本地能力、局域网/Tailscale 直连与开源 Docker 一键自托管部署**永久免费开源**；官方提供托管高速盲中继、APNs/FCM 离线推送网关与多设备配额的**软件会员订阅**，覆盖服务器带宽与 Apple Developer（\$99/年）账号等持续成本。

### 1.2 明确的非目标（红线）

1. **不做重型「替代式 ADE」**：不内置代码编辑器、不做 Git worktree 托管器、不强迫用户把 Claude Code / Codex / Antigravity 会话迁移到浮屿壳里重新打开（避开 GitHub 208 个同质化 ADE 红海与大厂官方远控正面竞争）。
2. **不做重度强绑定云端账号的封闭体系**：官方会员仅覆盖托管中继与推送便利性，绝不阉割局域网、Tailscale 或自托管用户的任何核心功能。
3. **不把各家原生 App 的 UI 选择器写死在 Rust 主程序**：Electron 前端改版极快，所有按 App 定制的输入框/effort 框定位逻辑必须放进可独立热更新的官方插件 `@fuyu/native-agent-adapters`。
4. **换岛的画法，不重写岛的功能**（2026-12-12 用户改定，原为「不推倒重写现有灵动岛」）：岛和其他常驻窗口的界面用 GPUI 重做，见 [GPUI 版方案](history/gpui-shell-plan.md)；内核、插件宿主和已落地的内置插件沿用，后台职责仍渐进剥离，Tauri 版在换代前照常发版。
5. **不重复立项已在推进的工作**：桌面组件画布与开放市场承接已有 `#1609`（C233 / E109），作者工具链承接已有 `#1440`（E92）。

---

## 2. 现状底座盘点（2026-12-09 `main` 已就绪）

| 能力域 | 现状（已合入 `main`） | 本 PRD 需补齐的增量 |
|---|---|---|
| **插件内核（Cordis）** | 独立 Node 宿主、`tauri-cordis` v0.4.0、按需加载（`fuyu.activation`）、受限宿主（`--tier restricted`）、访问记录（`--permission-audit`）、第三方服务提供与依赖门控（`fuyu.provides` / `fuyu.requires`）、`fuyu-plugin/ui`、`accounts/v1` | 把少量挂在 `main` 窗口的全局 runner（托盘命令同步等）下沉到无头内核，支持关闭主岛窗口释放 WebView |
| **系统感知与安全授权** | `system-context/v1`（含 `lock` 锁屏事件、`idle`、`app`、`network`、`displays`）；`system-control/v1`（L0–L3 分级、防篡改 Rust 授权表、窗口 label 校验、限速、审计、防休眠自动释放） | 扩展 Rust 平台层 `computer-control/v1`（AX/UIA 快照与动作 + 窗口截屏），新增 `computer:read` / `computer:control` 权限域与敏感应用硬黑名单 |
| **Agent 监控与审批** | 17+ 家本地会话发现（`agents/v1`）、精准跳转（`claude://`、`cursor://`、`workbuddy://`、tmux/WezTerm/VS Code）、阻塞审批服务（`approvals/v1` 含 `allow-and-deny` 授权分级） | 新增统一会话历史增量读层 `agents.transcript/v1` 与三层控制路由 `agents.control/v1`；新增可热更新的 `@fuyu/native-agent-adapters` 插件 |
| **跨端与桌面展示** | 双端桌面组件画布（`#1609` 进行中）、`fuyu.weather/v1` 数据服务样板、单向 `phone_push` / `cc_connect` | 新增双向 E2EE 手机远控插件 `@fuyu/mobile-bridge` + 开源自托管盲中继/官方会员中继 + React Native (Expo) 手机 App（含 Web 自托管导出）；补齐其余官方插件数据服务 |

---

## 3. 系统总体架构与关键交互流

### 3.1 四层插件拓扑架构

```mermaid
flowchart TB
  subgraph OS["操作系统层 (Rust · src/desktop/tauri/src/win32 & macos)"]
    O1["Desktop Layer\n(Progman Owner / NSWindow DesktopLevel)"]
    O2["Accessibility Engine (新增)\n(Windows IUIAutomation / macOS AXUIElement + AXManualAccessibility)"]
    O3["Window Capture & Focus\n(DeepLink · PTY/tmux · 窗口压缩截屏)"]
    O4["Security & Keychain\n(防篡改授权表 · 敏感App黑名单 · 设备身份密钥)"]
  end

  subgraph Kernel["Fuyu Kernel (Rust + Cordis Node Host)"]
    K1["已有核心服务\nagents/v1 · approvals/v1 · todos/v1 · calendar/v1 · system-context/v1 · system-control/v1"]
    K2["新增核心服务\nagents.transcript/v1 · agents.control/v1 · computer-control/v1"]
    K3["Headless Runner 协调层 (新增)\n托盘菜单 · 全局快捷键 · 急停开关 · 形态窗口生命周期"]
  end

  subgraph Plugins["官方可热更新插件生态 (fuyu-plugins 市场)"]
    A1["@fuyu/native-agent-adapters\nAntigravity / Claude Desktop / Cursor / WorkBuddy 适配器"]
    A2["@fuyu/mobile-bridge\nLAN/Tailscale/盲中继 E2EE 网关 + 配对管理"]
    A3["@fuyu/computer-mcp (可选合并)\n将受控桌面操控暴露为本机 AI MCP 工具"]
    A4["官方数据服务插件\nfuyu.weather/v1 · countdown · world-clock · pomodoro"]
  end

  subgraph Surfaces["平级多形态用户壳 (Pluggable Shells)"]
    S1["灵动岛 (shell-island, 可选关闭)"]
    S2["桌面小组件画布 (shell-desktop-widgets, #1609)"]
    S3["手机端 App (React Native + Expo · iOS/Android/自托管 Web)"]
    S4["可选多会话总控大窗 (@fuyu/session-board)"]
  end

  OS --> Kernel
  Kernel --> Plugins
  Kernel --> Surfaces
  A1 --> K2
  A2 --> K1
  A2 --> K2
  A2 --> A1
  S3 <-->|"LAN / Tailscale / Blind WSS (AES-256-GCM E2EE)"| A2
```

### 3.2 核心时序：手机端查看原生会话并发送指令 / 审批

```mermaid
sequenceDiagram
  actor User as 用户 (手机 Expo App / Web)
  participant Relay as 传输层 (LAN / Tailscale / 盲中继)
  participant Bridge as @fuyu/mobile-bridge (桌面插件)
  participant Ctrl as agents.control/v1 + adapters
  participant CC as computer-control/v1 (Rust)
  participant App as 桌面原生 App (如 Antigravity / Claude)

  User->>Relay: 1. 打开会话 (E2EE 密文请求 transcript.tail)
  Relay->>Bridge: 透传密文帧
  Bridge->>Ctrl: 校验权限并读 agents.transcript/v1
  Ctrl-->>Bridge: 返回增量 Session IR 消息块 + 能力标签 (L1/L2)
  Bridge-->>User: E2EE 加密推送实时对话历史

  User->>Relay: 2. 发送指令 ("把单测补上", effort="high")
  Relay->>Bridge: 解密请求
  Bridge->>Ctrl: agents.control.sendPrompt(sessionId, text, effort)
  alt L1 协议/PTY/Hook 会话 (如 Claude Code / Codex / tmux)
    Ctrl->>App: 后台静默注入 PTY / RPC (锁屏可用)
    Ctrl-->>Bridge: { ok: true, tier: "L1" }
  else L2 原生 GUI App (如 Antigravity / Claude Desktop)
    Ctrl->>CC: 检查 system-context.lock (未锁屏) + 校验授权与黑名单
    Ctrl->>App: DeepLink 精确切到该会话
    Ctrl->>CC: snapshot(windowId) -> 启用 AXManualAccessibility / UIA
    CC-->>Ctrl: 返回带 generationId 的语义树 @ref
    Ctrl->>CC: act(gen, inputRef, setValue/paste) + 切 effort + 提交
    CC-->>Ctrl: { ok: true, mode: "ax-value" | "foreground-paste" }
    Ctrl-->>Bridge: { ok: true, tier: "L2" }
  else L3 适配失效或锁屏
    Ctrl-->>Bridge: { ok: false, code: "SCREEN_LOCKED" | "ADAPTER_MISS", canCapture: true }
    Bridge-->>User: 提示原因，提供「查看桌面截屏 / 人工点选」兜底
  end
```

---

## 4. 模块详细需求规格

### 模块 M1：统一会话读层、三层控制路由与无头内核解耦

#### M1.1 统一会话历史只读服务 `agents.transcript/v1`

- **定位**：内置服务（由 `agent-status` 内置插件经 `#[host_service]` 提供，禁止第三方 `replaces`），供灵动岛详情、桌面组件与 `@fuyu/mobile-bridge` 复用。
- **数据结构（Session IR）**：
  - `TranscriptMessage`: `{ id: string, seq: number, role: "user" | "assistant" | "system" | "tool", blocks: TranscriptBlock[], model?: string, effort?: string, timestamp: number }`
  - `TranscriptBlock`: `text` | `thinking`（默认折叠摘要）| `tool_use`（工具名 + 截断参数）| `tool_result`（状态 + 截断输出）| `approval` | `error`
- **接口契约**：
  - `tail({ provider, sessionId, limit?, cursor? })`: 返回最新 N 条或游标之后的增量消息 + `nextCursor` + `hasMore`。
  - `subscribe({ provider, sessionId })` / `unsubscribe(...)` + 事件 `appended`：利用 Rust 文件 watcher / 轻量增量读取推送新消息，**无人订阅时零轮询开销**。
- **首期覆盖范围与严格优先级（用户拍板顺序）**：
  1. **Claude（Claude Code CLI + Claude Desktop）**
  2. **Antigravity（App / IDE / CLI）**
  3. **Codex（CLI / App）**
  4. **DeepSeek（DeepSeek Harness：投影缓存与 zstd 会话读取）**
  5. **WorkBuddy（国内版 + WorkBuddy AI）**
  6. **Cursor（IDE / Agents 窗口）**
  其余已接入来源自动降级返回「仅状态与最后摘要」。
- **隐私与体积护栏**：单条 `tool_result` 默认截断至 8 KB（可按需展开）；严格脱敏/跳过含密钥模式的环境变量字段；绝不读取别家加密凭据文件。

#### M1.2 三层控制路由服务 `agents.control/v1`

- **定位**：统一对外提供会话操控入口，对上层（岛内快捷回复、手机端、快捷键）屏蔽 L1/L2/L3 差异。
- **接口契约**：
  - `capabilities({ provider, sessionId })` → `{ controlTier: "L1" | "L2" | "L3", canReadHistory: boolean, canApprove: boolean, canSendPrompt: boolean, canSwitchEffort: boolean, effortOptions?: string[], needsUnlock: boolean }`
  - `sendPrompt({ provider, sessionId, text, effort?, model?, allowForegroundFallback?: boolean })` → `{ accepted: boolean, tierUsed: "L1" | "L2", mode?: string, errorCode?: string }`
  - `registerAdapter({ provider, priority, match, sendPrompt, switchEffort })`（供 `@fuyu/native-agent-adapters` 或社区插件注册 L2 适配器，复用 Cordis 可撤销注册）。
- **L1 协议与终端通道**：
  - 审批直接复用现有 `approvals/v1`（`list` / `decide` / `arrived` / `closed`）。
  - 终端会话优先支持 `tmux send-keys`、`wezterm cli send-text`、VS Code 扩展终端通道及支持的 CLI 协议模式；不抢焦点，锁屏可用。

#### M1.3 主岛外壳渐进解耦（Headless Kernel）

- **目标**：不破坏默认「开机即显灵动岛」的体验，同时解除「必须开着 `main` 窗口，托盘插件命令和全局快捷键才能工作」的历史耦合。
- **核心改动**：
  1. 将 `useTrayMenuCommands` 等非 UI 协调逻辑从 `src/desktop/ui/windows/island/` 迁至宿主/Rust 侧直接同步；
  2. 新增「桌面形态」设置组：允许独立开关「灵动岛（主窗口）」「桌面小组件」「侧边翼」；至少保留系统托盘常驻；
  3. 关闭灵动岛时**真正销毁 `main` WebView 释放内存**，开启时按需重建，桌面小组件与手机远控继续正常运转。

---

### 模块 M2：原生桌面操控引擎（`computer-control/v1`）与热更新适配器

#### M2.1 Rust 原生无障碍与窗口截屏服务 `computer-control/v1`

- **架构归属**：`src/desktop/tauri/src/win32/ui_automation.rs`（Win32 `IUIAutomation` + `SendMessageW`）、`src/desktop/tauri/crates/fuyu-platform/src/macos/accessibility.rs`（`AXUIElement` + `AXManualAccessibility`），通过 `src/desktop/tauri/src/platform.rs` 暴露统一签名，业务与授权收口在 `src/desktop/tauri/src/plugin_kernel/computer_control.rs`。
- **核心接口（遵循 `Observe → Act → Verify`）**：
  - `listWindows()` → `[{ windowId, pid, appName, bundleOrExe, title, bounds, isFocused, isMinimized, restricted }]`（需 `computer:read`）
  - `snapshot({ windowId, maxDepth?, interactiveOnly? })` → `{ generationId, windowId, takenAt, nodes: [{ ref, role, name, value?, bounds, actions[], enabled, focused }] }`（Electron 窗口自动置 `AXManualAccessibility=true` / UIA 首次重试；单次扫描目标 P95 < 300ms）
  - `act({ generationId, windowId, ref, action: "press" | "setValue" | "focus" | "pasteText" | "keyCombo", value?, allowForeground?: boolean })` → `{ ok, mode: "background" | "foreground-paste", errorCode?: "STALE_REF" | "SCREEN_LOCKED" | "RESTRICTED_APP" | "NO_PERMISSION" | "RATE_LIMITED" }`（需 `computer:control`）
  - `captureWindow({ windowId, maxWidth?, quality? })` → `{ mime: "image/webp" | "image/jpeg", width, height, base64 }`（需 `computer:read`，macOS 额外校验屏幕录制权限）
- **安全与护栏（强制复用 `#1783` 防篡改模型）**：
  1. **权限分级**：`fuyu.permissions` 新增 `computer:read`（L1，审标黄）与 `computer:control`（L2，**默认关闭，仅设置页显式开启**，受限宿主一律拒绝，写操作仅限主宿主调用）。
  2. **Rust 硬黑名单（不可配置绕过）**：1Password、Bitwarden、KeePass、Enpass、macOS Keychain Access / System Settings 隐私面板、Windows UAC / Credential UI、以及 **浮屿自身 `settings` 窗口**（严防插件或注入自我提权）。
  3. **锁屏阻断**：执行 `act` 前自动查询 `system-context/v1` 锁屏态，锁屏立即返回 `SCREEN_LOCKED`。
  4. **物理急停与可视化**：操控期间主岛/托盘图标亮「远程操控中」状态灯；按全局急停热键（默认可配）或点状态灯立即中止操控并临时撤销当次远控会话写权。
  5. **限速与审计**：`act` 默认 10 秒最多 20 次；最近 100 条结构化操作（时间、插件 ID、目标 App、动作类型、结果，**不记录敏感剪贴板明文**）写入独立审计日志供设置页查看。

#### M2.2 官方热更新插件 `@fuyu/native-agent-adapters`

- **放置位置**：`plugins/v3/official/native-agent-adapters/`（上架 `TixXin/fuyu-plugins` 市场，支持独立小版本热更新）。
- **适配优先级（严格按用户定序分批交付）**：
  1. **Claude（CLI + Desktop）**：CLI 走 L1 协议/PTY，Desktop 先发 `claude://claude.ai/epitaxy/local_<id>` 切到目标 Code 会话，再经 AX/UIA 定位输入框发送（支持安全粘贴回退并还原剪贴板）。
  2. **Antigravity（App / IDE）**：识别窗口 + 自动唤醒 `AXManualAccessibility` / UIA，定位主输入框与模型/effort 思考档位控件并复查发送结果。
  3. **Codex**：优先 L1 协议/终端/app-server 注入；桌面 App 形态按 AX/UIA 定位输入框与 reasoning effort。
  4. **DeepSeek（DeepSeek Harness）**：优先利用本地 HTTP API (`127.0.0.1:3080`) / 投影缓存（L1），桌面 Electron 形态走 AX/UIA 兜底。
  5. **WorkBuddy**：先发 `workbuddy://chat/<id>` / `workbuddy-ai://chat/<id>` 精确切会话，再定位输入框发送。
  6. **Cursor**：先发 `cursor://anysphere.cursor-deeplink/agent?id=<id>` 切到 Agents 会话，再定位输入框与模式选择器。
- **可选能力复用**：在独立开关开启后，将 `computer-control/v1` 的只读/受控动作经浮屿已有插件 MCP 通道暴露给本机 AI Agent（复用同一套授权与黑名单）。

---

### 模块 M3：手机端无感远控（React Native + Expo App + 自托管/官方会员中继）

#### M3.1 桌面端网关插件 `@fuyu/mobile-bridge`

- **按需加载**：`fuyu.activation` 默认不自启，用户开启手机远控开关后才激活监听；关闭后完全停掉服务、零端口占用。
- **设备配对与多端安全**：
  - 首次启用在 Rust 凭据管理器生成设备 Ed25519/X25519 身份密钥；
  - 设置页生成**一次性 5 分钟有效配对二维码**（含局域网地址列表、Tailscale 地址、所选盲中继 URL、设备公钥指纹、一次性配对令牌）；
  - 设置页展示「已配对设备列表」（设备名、最近活跃时间、当前链路 `LAN / Tailscale / Relay`），支持单设备一键吊销与「允许远程控制桌面（单独开关，默认关闭）」。
- **三路传输、自托管部署与官方会员商业化**：
  - **加密**：共享 TS 包 `@fuyu/mobile-client` 与桌面插件完成 ECDH 密钥协商 + AES-256-GCM 帧加密（带防重放递增 nonce），中继服务器零明文接触。
  - **选路顺序**：LAN 直连（1.5s 超时）→ Tailscale IP 直连（1.5s 超时）→ 盲中继 WSS；后台切回前台时并发竞速重连，目标恢复耗时 < 1.5s。
  - **自托管一键部署（永久免费）**：开源无状态盲中继 + Expo Web 静态打包的 **Docker Compose 部署包**（支持 HTTPS 反代、自定义端口与可选私有接入码），用户在手机 App 和桌面插件里一键填入自建域名即可使用全套功能。
  - **官方托管节点 + 会员订阅**：`fuyu.tix.xin` 提供默认官方中继（免费档带轻限流供体验；**会员订阅**解锁国内/香港高速节点、APNs/FCM 离线审批推送网关与多设备配额，用于覆盖服务器带宽与 Apple Developer 账号成本）。中继鉴权钩子在自托管模式下默认关闭。
  - **防休眠联动**：有活跃远控会话或运行中 Agent 时，可选调用 `system-control/v1` 的 `setKeepAwake` 保活系统（断连或空闲超时自动释放）。

#### M3.2 手机端应用（React Native + Expo：iOS / Android + 自托管 Web）

技术栈定型为 **React Native + Expo（TypeScript）**，协议/加密/选路逻辑抽离为独立共享包 `@fuyu/mobile-client`，支持 EAS 打包发布 App Store / Google Play / APK，并支持导出静态 Web 供官方独立子域名与自托管 Docker 部署（网页版不与官网同源，见 D1）。极简 4 Tab 移动端设计（深浅色自适应）：

1. **会话（Sessions）**：
   - 按状态分组展示全部原生会话（等你审批 / 运行中 / 空闲），带品牌图标、项目名、控制等级徽章（`L1 静默` / `L2 亮屏操控` / `仅查看`）。
   - 点进会话：原生高性能流式对话历史列表（代码块支持横向滚动与一键复制、工具调用与思考块默认折叠）、原生跟手底部输入框 + 快捷模型/effort 选择（仅当该会话 `canSwitchEffort=true` 时显示）+ 发送状态回执。
2. **审批（Approvals）**：
   - 汇聚 `approvals/v1` 全局阻塞审批与提问卡片：清晰展示工具名、命令/文件 diff 摘要、一键「允许 / 拒绝 / 附言拒绝」，支持 APNs/FCM 离线推送直达审批页（自托管亦支持复用 `phone_push`）。
3. **桌面（Desktop）**：
   - 窗口列表 + 点选某窗口按需拉取压缩截屏（低流量、不跑 60fps 视频流）+ 快捷操作（点选截图位置 / 发送文本 / 常用快捷键 / 急停按钮）。
4. **效率同步与连接设置（Todos & Settings）**：
   - 轻量复用 `todos/v1`，与岛屿和桌面小组件实时双向同步；设置页支持切换连接模式（官方托管 / 自托管服务器地址 / 仅局域网与 Tailscale）、扫码配对多台电脑、以及官方会员状态入口。

---

### 模块 M4：桌面小组件生态收口（衔接 `#1609` / `E109`）

- 延续 `#1609`（双端桌面层与开放画布）不另起炉灶，本 PRD 只补充两项生态协同需求：
  1. 沿 `fuyu.weather/v1` 样板，将剩余高频官方插件（`pomodoro`、`countdown`、`world-clock`、`stock`）陆续开放只读 `fuyu.<name>/v1` 数据服务，供桌面小组件与手机端共同消费。
  2. 新增官方桌面小组件样板：**「待办同步卡」「AI Agent 状态与额度环卡」**，与灵动岛和手机端 PWA 保持实时双向一致。

---

## 5. 非功能性需求、性能红线与验收指标

| 指标类别 | 硬性红线 | 验证方式 |
|---|---|---|
| **零闲置开销** | 未启用手机远控与桌面操控时，闲置内存增量 = **0 MB**、新增后台线程 = **0** | 双端私有工作集测量（同 `measurements.md` 口径） |
| **开启态资源占用** | 启用 `@fuyu/mobile-bridge` 闲置常驻内存增量 **< 25 MB**；关闭主岛窗口后整体内存下降 **≥ 40 MB** | Win / Mac 实测 |
| **操控与通信延迟** | AX/UIA 单窗口快照 P95 **< 300 ms**；LAN 直连首条历史加载 **< 150 ms**；手机切回前台重连 **< 1.5 s** | 基准脚本 + 真机抓时 |
| **安全与隐私** | 中继全程密文（抓包不可见明文）；密码管理器/钥匙串/浮屿设置窗硬拒绝率 **100%**；锁屏态 `act` 拒绝率 **100%**；受限宿主调用 `computer:control` 拒绝率 **100%** | Rust 单元测试 + Node 集成测试 + 抓包核验 |
| **代码与契约规范** | 严守 `AGENTS.md` 单文件行数上限（`.ts/.mjs` ≤ 400 行、`.rs` 生产 ≤ 800 行）、不写代码注释、对外契约写入 `docs/architecture/contracts.md`、平台支持写入 `docs/architecture/platforms.md` | `pnpm check` + `pnpm mq:verify` |

---

## 6. 已立项的 GitHub ISSUE 与分阶段任务拆解（总纲 `E113` / `#1838`）

> 说明：已按 2026-12-09 拍板决策创建首批 8 个 GitHub Issue（`#1838`–`#1845`）并同步进 `docs/tasks/E/`（`E113` 及 `E113.1`–`E113.7`）；与现有 open issues（`#1609` 桌面组件、`#1440` E92、`#1479` C204、`#1074` D114）严格去重。后续 `E113.8`–`E113.11` 待 M0/M1 真机跑通后补齐立项。

### 分阶段推进甘特视图

```mermaid
flowchart LR
  M0["M0 数据与读层底座\n(E113.1–E113.3 · 1–2 周)"]
  M1["M1 手机远控 MVP\n(E113.4–E113.6 · React Native + Expo)"]
  M2["M2 桌面操控引擎 + 原生适配器\n(E113.7 已建 · E113.8–E113.10 后续)"]
  M3["M3 无头内核与形态壳解耦\n(E113.11 后续)"]

  M0 --> M1
  M0 --> M2
  M2 --> M1
  M1 --> M3
```

### 首批已创建 ISSUE 与任务表（8 个）

| 任务号 | Issue | 阶段 | 标题 | 核心交付与边界 | 涉及主要目录 | 前置依赖 | 真机依赖 |
|---|---|---|---|---|---|---|---|
| **`E113`** | [#1838](https://github.com/TixXin/Fuyu/issues/1838) | 总纲 | 下一代架构总纲：多形态壳、非侵入式原生 Agent 接管、手机远控与桌面操控引擎 | 追踪 M0–M3 全部子单、架构契约与验收口径 | `docs/architecture/` | 无 | — |
| **`E113.1`** | [#1839](https://github.com/TixXin/Fuyu/issues/1839) | M0 | 新增统一会话历史增量读取服务 `agents.transcript/v1` | Rust 增量解析为 Session IR，严格按 `Claude (CLI+Desktop) > Antigravity > Codex > DeepSeek > WorkBuddy > Cursor` 覆盖，无人订阅零开销 | `src/desktop/tauri/src/agent_status/` `packages/plugin-services/` | 无 | 否（全单测可验） |
| **`E113.2`** | [#1840](https://github.com/TixXin/Fuyu/issues/1840) | M0 | 新增三层会话控制路由服务 `agents.control/v1` 与 L1 终端注入 | 定义 `capabilities`/`sendPrompt`/`registerAdapter`；实现 L1 终端（tmux/WezTerm/VS Code 扩展/CLI）静默注入 | `src/desktop/tauri/src/agent_status/` `packages/plugin-services/` | `E113.1` | 抽测一次 |
| **`E113.3`** | [#1841](https://github.com/TixXin/Fuyu/issues/1841) | M0 | 开放高频官方插件只读数据服务（供桌面组件与手机端复用） | 沿 `fuyu.weather/v1` 样板为 `pomodoro`/`countdown`/`world-clock`/`stock` 开放只读 `fuyu.<name>/v1` 数据服务，衔接 `#1609` | `plugins/v3/official/*` `packages/plugin-services/` | 无 | 否 |
| **`E113.4`** | [#1842](https://github.com/TixXin/Fuyu/issues/1842) | M1 | 开源无状态 E2EE 盲中继与自托管部署包（含官方会员鉴权与推送预留） | 无状态 WSS 盲中继 + Docker Compose 一键自托管部署包 + 可选会员令牌鉴权/限流/APNs·FCM 唤醒钩子 | 独立部署包（官方节点挂 `fuyu-desktop`） | 无 | 否（全单测） |
| **`E113.5`** | [#1843](https://github.com/TixXin/Fuyu/issues/1843) | M1 | 开发桌面远控网关插件 `@fuyu/mobile-bridge`（扫码配对、E2EE、三路选路） | 按需加载桌面插件 + 共享 TS 包 `@fuyu/mobile-client`：5 分钟二维码配对、设备吊销、LAN→Tailscale→盲中继三路竞速 | `plugins/v3/official/mobile-bridge/` `src/desktop/tauri/src/plugin_kernel/` | `E113.1`, `E113.2`, `E113.4` | 需局域网+外出真机 |
| **`E113.6`** | [#1844](https://github.com/TixXin/Fuyu/issues/1844) | M1 | 基于 React Native + Expo 开发手机远控 App（支持自托管与官方托管） | iOS/Android App（含 Expo Web 自托管导出）：复用 `@fuyu/mobile-client`，扫码配对、实时对话流、审批卡片、L1 回复、待办同步、自托管地址与会员入口 | 独立 Expo 应用工程 | `E113.5` | 需 iOS/Android 真机 |
| **`E113.7`** | [#1845](https://github.com/TixXin/Fuyu/issues/1845) | M2 | 新增 Rust 原生桌面无障碍与截屏服务 `computer-control/v1`（含 L1/L2 安全护栏） | Win32 `IUIAutomation`/`SendMessageW` + macOS `AXUIElement`（自动 `AXManualAccessibility=true`）；`@ref`/`STALE_REF`、窗口截屏；复用 `#1783` 授权、硬黑名单、锁屏阻断、限速、审计与急停 | `src/desktop/tauri/src/win32/` `src/desktop/tauri/src/macos/` `src/desktop/tauri/src/plugin_kernel/` `packages/plugin-services/` | 无（可与 M1 并行） | **是（双端真机）** |

### 第二批待立项任务（M0/M1 跑通后建单）

| 预留编号 | 阶段 | 计划内容 | 前置依赖 |
|---|---|---|---|
| `E113.8` | M2 | 市场可热更新官方插件 `@fuyu/native-agent-adapters`（按 `Claude > Antigravity > Codex > DeepSeek > WorkBuddy > Cursor` 顺序适配输入框与 effort） | `E113.2`, `E113.7` |
| `E113.9` | M2 | 手机 Expo App 新增「桌面视图」Tab（窗口按需截屏、点选操控、L2/L3 降级提示与急停） | `E113.6`, `E113.7`, `E113.8` |
| `E113.10` | M2 | 经插件 MCP 通道将受控 `computer-control/v1` 工具暴露给本机 AI Agent（默认关闭、独立二次授权） | `E113.7` |
| `E113.11`（已立项 `#2013`） | M3 | 将非 UI 全局 runner 从 `main` 窗口剥离至无头内核，设置页开放「桌面形态开关（可关闭主岛释放 WebView 内存）」 | `E121`（`#2012`）已有结论，可以开工；已拆成 15 个子任务，见[分步计划](headless-kernel-plan.md) |

插件上手机（2026-12-10 因群反馈 FB-107 追加，方案见 [plugins/mobile-surface.md](plugins/mobile-surface.md)）：

| 编号 | 阶段 | 计划内容 | 前置依赖 |
|---|---|---|---|
| `E113.12` | M3 | 手机网关通用通道 `surfaces.*` 与 `mobile/v1` 登记服务、清单 `fuyu.mobile` 声明、三档授权（只读 / 可写 / 能控制电脑）与审计 | `E113.5` |
| `E113.13` | M3 | 手机剪贴板：看电脑复制历史、发到电脑、粘到光标处，敏感条目不传 | `E113.6`, `E113.12` |
| `E113.14` | M3 | 手机「电脑」页：音乐、声音与屏幕、计时器、文件中转、动作，加第三方插件通用卡片 | `E113.12` |

---

## 7. 已拍板决策记录（2026-12-09 用户确认）

| # | 决策项 | 最终结论 | 落地约束 |
|---|---|---|---|
| **D0** | 手机端技术框架 | **React Native + Expo** | 协议/E2EE/选路逻辑独立为 `@fuyu/mobile-client` 共享 TS 包，支持 iOS/Android 原生打包与 Expo Web 自托管导出 |
| **D1** | 托管与自托管策略 | **官方托管（独立子域名的网页版 + Expo App）+ 用户自托管一键部署** | 提供 Docker Compose 一键部署包（盲中继 + Web 端），App 与桌面插件均支持配置自定义服务器地址。网页版必须放在独立的源上（例如 `remote.fuyu.tix.xin`），不放 `fuyu.tix.xin/remote/`：同源的官网、文档分享页一旦出现脚本注入就能读到配对数据（2026-12-21 起，E113.19.71）；部署要求见 [手机 App 装到真机「网页版」](../features/mobile-app-devices.md#网页版) |
| **D2** | 官方中继与商业化 | **开放软件会员订阅，覆盖服务器与 Apple Developer（\$99/年）成本** | 局域网/Tailscale 与开源自托管永久免费全功能；官方托管高速中继与 APNs/FCM 离线推送走会员订阅，中继预留可选鉴权与限流钩子 |
| **D3** | 原生 Agent 适配优先级 | **`Claude（CLI + Desktop）` > `Antigravity` > `Codex` > `DeepSeek` > `WorkBuddy` > `Cursor`** | `agents.transcript/v1` 与 `@fuyu/native-agent-adapters` 均严格按此顺序分批实现与验收 |
| **D4** | 首批立项范围 | **先建总纲 `E113` + 首批 7 个子任务（`E113.1`–`E113.7`），共 8 个 Issue** | 后续 `E113.8`–`E113.11` 待 M0/M1 真机跑通后按实测微调建单 |
| **D5** | 岛的界面技术（2026-12-12） | **岛和其他常驻窗口改用 GPUI，终点去掉 Tauri；设置先留网页版** | 非目标第 4 条随之改写；分阶段做法和 6 条决定见 [GPUI 版方案](history/gpui-shell-plan.md#已拍板的决定) |
