# 下一代浮屿项目架构全网调研：桌面操控、原生会话桥接、跨端 E2EE 传输与多形态壳

> 日期：2026-12-09。问题：承接《[ADE 生态红海、原生桌面接管与浮屿插件化方向全面调研](../product/ade-native-bridge-and-fuyu-direction.md)》，针对「微内核 + 多形态壳 + 非侵入式原生 Agent 接管 + 手机远控 + 通用桌面操控引擎」方向，做全网项目架构级调研，为 PRD 与分阶段 ISSUE 拆解提供技术选型依据。范围：2026 年主流桌面自动化框架（`vercel-labs/agent-desktop`、`mediar-ai/terminator`、`stablyai/orca`、`windows-mcp-server`）、Agent 协议与会话桥接标准（ACP Agent Client Protocol、`@agentclientprotocol/codex-acp`、Claude Code 适配器、跨 Harness Session IR）、跨端 P2P 与盲中继加密架构（`iroh`、Tailscale/`tsnet`、WebRTC DataChannel、WebSocket + WebCrypto E2EE、Paseo/Happy/Orca 守护进程架构）、Tauri 2 无头托盘与多窗口内存管理模式，并逐项对照浮屿 `main` 分支现有代码底座（`kernel-plan.md`、`system-control.md`、`desktop-widgets-plan.md`、`packages/plugin-services/`）。相关文档：[ADE 与浮屿方向调研](../product/ade-native-bridge-and-fuyu-direction.md)、[下一代架构 PRD](../../architecture/native-bridge-and-multishell-prd.md)。

## 结论与架构选型总表

**核心技术发现：2026 年开源社区已在「Rust 原生无障碍树操控」「统一 Session IR + 协议适配」「盲中继 E2EE 跨端通信」三条线上形成成熟范式；而核查浮屿 `main` 后发现，浮屿的插件内核（E88.3.1–E88.3.8 与 `#1783` `system-control/v1` 四级授权）已完成约 90% 的地基建设——包括按需加载、跨插件服务依赖、受限宿主、防篡改授权表与系统情境事件。因此浮屿完全不需要换框架或推倒重来，只需在 Rust 平台层补齐无障碍树操控原语，在服务层补齐统一会话读/控接口，再把手机远控与原生 App 适配器做成可热更新的官方插件即可。**

| 架构层面 | 2026 外部标杆方案 | 推荐给浮屿的选型 | 明确淘汰的方案与原因 |
|---|---|---|---|
| **1. 桌面 GUI 操控引擎** | `vercel-labs/agent-desktop`、`mediar-ai/terminator`、`orca computer`（Rust 原生 AX/UIA + Snapshot `@ref`） | **Rust 内置无障碍树原语（`computer-control/v1`）** + `Observe → Act → Verify` 快照引用；macOS 走 `AXUIElement` + 自动置 `AXManualAccessibility=true`，Windows 走 `windows` crate `IUIAutomation` / `SendMessageW`；无语义树时按需窗口截屏兜底 | **淘汰纯截图+视觉猜坐标主链路**（2–8 秒延迟、高 Token、DPI/主题一变就碎）；**淘汰全局 `SendInput`/`enigo` 为主方式**（抢物理键鼠与窗口焦点） |
| **2. 原生 Agent 读与控** | ACP（Zed/JetBrains JSON-RPC 2.0）、`codex-acp`、跨 Harness Session IR | **统一会话读层 `agents.transcript/v1`（IR 增量流）** + **三层控制路由 `agents.control/v1`**：L1 协议/Hook/PTY（复用 `approvals/v1`）→ L2 DeepLink + AX/UIA（热更新适配器插件 `@fuyu/native-agent-adapters`）→ L3 窗口截屏兜底 | **淘汰把每家 GUI 选择器写死在 Rust 主程序**（Electron 前端频繁改版，必须放在可当天热更新的市场插件里） |
| **3. 跨端网络、手机端与商业模式** | `iroh`（QUIC + 盲中继）、Tailscale/`tsnet`、Expo（React Native）+ Paseo/Happy E2EE Relay | **React Native + Expo 手机端（共享 `@fuyu/mobile-client` TS 协议/加密层，同时支持导出自托管 Web）** + 应用层 E2EE（ECDH + AES-256-GCM）；传输三路竞速：**LAN → Tailscale → 开源自建/官方托管盲中继 WSS**；开源自建永久免费，官方托管盲中继与 APNs/FCM 离线推送走软件会员订阅覆盖服务器与 Apple Developer 成本 | **淘汰强绑海外单点中继**（大陆延迟高、见 `orca-mobile-connection.md`）；**淘汰仅靠 WebView 壳做长期旗舰手机端**（长对话滚动、键盘弹起与原生推送手感不如 Expo）；**淘汰纯 TLS 无应用层 E2EE**（中继不应能解密用户代码对话） |
| **4. 权限与防失控护栏** | `system-control/v1`（浮屿已有 #1783）、`agent-desktop` `STALE_REF` 隔离 | 直接扩展浮屿现有 **`system-control/v1` L0–L3 授权体系**：新增 `computer:read`（L1）与 `computer:control`（L2，默认关闭、设置页显式授权、敏感应用硬黑名单、锁屏自动拒绝、限速、审计日志、全局快捷键急停） | **淘汰「装上插件即可静默操控全桌面」的同权模式**（间接提示词注入可诱导操控密码管理器/终端，风险不可接受） |
| **5. 多形态壳与岛屿插件化** | Tauri 2 无头托盘守护进程 + 按需创建/休眠 WebView + Cordis 服务总线 | **渐进式解耦为 Headless Kernel + Pluggable Shells**：先把耦合在 `main` 窗口的全局 runner 迁至无头内核/独立协调层，让 `desktop-widgets`、`mobile-bridge`、`island` 成为平级形态壳，支持关闭主岛仅留桌面组件或远控 | **淘汰现在推倒重写 `src/desktop/ui/windows/island`**（当前已有 `islandContributions.ts` 与 22 个内置插件，推倒重写无新增用户价值） |

---

## 一、桌面无障碍树与后台 GUI 操控架构（Computer Control）

### 1.1 2026 行业范式转移：从「像素视觉」到「Rust 原生无障碍树 + `@ref`」

2025–2026 年桌面 AI 操控生态最显著的架构演进，是以 `vercel-labs/agent-desktop` [1]、`mediar-ai/terminator`（号称「整个桌面的 Playwright」）[2] 与 `stablyai/orca` 的 `orca computer` [3] 为代表的**原生无障碍树优先（Accessibility-First）架构**：

- **速度与确定性差距一个量级**：传统截图 + VLM 猜坐标单步耗时 2–8 秒，对 DPI 缩放、深浅主题、窗口遮挡高度敏感；Rust 直接查 OS 无障碍树单次扫描仅 **50–300 ms**，返回结构化语义节点（Role / Name / Value / Bounds / Enabled），不受主题与 DPI 影响 [1][2]。
- **核心交互协议：`Observe → Act → Verify` + 代际绑定 `@ref`**：
  1. `snapshot(windowId, options)`：抓取目标窗口的骨架化无障碍树（过滤无意义容器节点，避免 Electron/Chromium 巨型 DOM 撑爆上下文），为每个可交互节点分配轻量 `@ref`（如 `e12`），绑定本次快照的 `generationId` [1][4]。
  2. `act(generationId, ref, action)`：执行语义动作（`press` / `setValue` / `select` / `focus`）。若目标 UI 在这期间发生变化导致节点失效，底层**显式返回 `STALE_REF` 或 `AMBIGUOUS_TARGET`**，绝不盲目按旧坐标点击 [1][4]。
  3. `verify`：动作后轻量复查目标属性或新快照，确认文本已写入/已发送。

### 1.2 双平台关键技术机制与 Electron 避坑

| 维度 | macOS 实现路径 | Windows 实现路径 | 关键陷阱与对策 |
|---|---|---|---|
| **底层 API / Rust 依赖** | `AXUIElement` / Application Services（可封装 `accessibility` / `axuielement` 或复用现有 `objc2` FFI） [5] | 官方 Microsoft `windows` crate 的 `Win32::UI::Accessibility`（`IUIAutomation`）+ `SendMessageW` / `PostMessageW` [6] | 严守 `src/desktop/tauri/AGENTS.md`：全部 `unsafe` 收敛在 `src/desktop/tauri/src/win32/` 与 `src/desktop/tauri/src/macos/` |
| **Electron / WebView 树缺失问题** | Electron 默认隐藏内部 DOM 无障碍树，需先对目标 App 根 `AXUIElement` 调用 `AXUIElementSetAttributeValue(..., "AXManualAccessibility", kCFBooleanTrue)` 主动唤醒 [5] | Chromium/Electron 窗口首次收到 UIA 客户端查询（`ElementFromHandle`）时通常自动开启无障碍树，但存在 100–300 ms 冷激活延迟，需支持单次重试 | Antigravity、Cursor、Claude Desktop、WorkBuddy 全是 Electron/Chromium 系，**`AXManualAccessibility` 唤醒 + UIA 首次重试是成败关键** |
| **后台无焦点操控** | 通过 `AXUIElementPerformAction(el, "AXPress")` 或设置 `AXValue` 属性，多数控件可不拉起前台窗口 [5] | 通过 UIA `InvokePattern::Invoke`、`ValuePattern::SetValue` 或定向 `SendMessageW` 投递，不劫持物理光标与焦点 [6] | 部分富文本编辑器（Monaco / ProseMirror / Lexical）不响应 `ValuePattern::SetValue`，需显式降级为「受控聚焦 → 备份剪贴板 → 粘贴 → 回车 → 恢复剪贴板」，且在调用返回中标明 `mode: "foreground-paste"` |
| **系统权限与锁屏边界** | 需用户授予 macOS「辅助功能（Accessibility）」权限（截屏另需「屏幕录制」权限）；锁屏时 GUI 操作不可用 | 标准用户权限即可读同级进程 UIA（无法操作管理员提权窗口，受 UIPI 限制）；Windows 锁屏（Secure Desktop）时 UIA/窗口输入全部失效 | **必须接入浮屿已有的 `system-context/v1` `lock` 状态**：锁屏时直接返回结构化错误 `SCREEN_LOCKED`，明确告知手机端「当前电脑已锁屏，仅 L1 协议/审批可用」 |
| **Canvas / 自定义绘制盲区** | 无语义树节点 | 同左 | 提供按窗口 `captureWindow(windowId)` 压缩截屏（复用于浮屿现有 `screenshot` / `ScreenCaptureKit` / Win32 抓屏能力），在手机端展示画面由人工或按需点选兜底 |

### 1.3 安全攻击面与强制护栏

外部调研（`agent-desktop` / `terminator` 安全分析）反复指出桌面无障碍操控的两大高危风险 [1][4]：
1. **间接提示词注入（Indirect Prompt Injection）**：AI 读取网页/邮件/代码评论中的隐藏指令，借无障碍树操控终端或系统设置。
2. **高敏应用越权**：密码管理器（1Password / Bitwarden / KeePass / macOS 钥匙串）、系统安全弹窗（UAC / sudo / 系统设置隐私页）、银行与支付应用一旦暴露给操控接口，后果严重。

**对浮屿的架构硬约束（直接复用 `#1783` `system-control/v1` 成熟模型）**：
- **硬编码敏感应用黑名单（Rust 侧不可绕过）**：密码管理器、钥匙串、安全认证弹窗、浮屿自身的设置授权页（防止插件自我提权！）一律拒绝 `snapshot` 与 `act`，返回 `RESTRICTED_APP`。
- **分级授权**：`computer:read`（L1，审标黄）与 `computer:control`（L2，安装默认关闭、仅可在设置窗显式开启、受限宿主一律 `forbidden`、Rust 独立防篡改授权文件）。
- **限速 + 审计 + 物理急停**：延续 `system-control/v1` 的窗口 label 校验、频率限制、最近 100 条结构化操作审计日志，并增加**全局急停快捷键与岛上实时操控指示灯**（手机或插件正在操控桌面时，岛上高亮提示，一点即停）。

---

## 二、原生 Agent 会话统一抽象与三层控制路由

### 2.1 外部标准借鉴：ACP 与跨 Harness Session IR

2026 年围绕编码代理互操作形成两条清晰路径：
1. **ACP（Agent Client Protocol，Zed & JetBrains 主导）** [7][8]：类似 LSP 的 JSON-RPC 2.0 `stdio` 协议，统一 `session/new`、`session/load`、`session/prompt`、`session/update`、`session/request_permission`。社区已有 `@agentclientprotocol/codex-acp`（桥接 Codex App Server，支持模型与 reasoning effort 选择）与 Claude Code ACP 适配器 [7][8]。
2. **跨 Harness Session Bridge（IR 模式）** [9]：不同工具的本地落盘格式千差万别（Claude Code 分层 JSONL、Codex rollout + SQLite、Cursor composer DB、Antigravity `transcript.jsonl` + `annotations/*.pbtxt`、WorkBuddy JSONL、DSH zstd 帧），行业通用做法是在读取侧统一规整为**中间表示（Intermediate Representation, IR）**，把格式差异完全隔绝在解析层内。

### 2.2 浮屿的差异化架构：「非侵入式读 + 三层渐进式控」

与 Orca / Paseo / Happy 必须「自己拉起子进程」不同，浮屿已内置 17+ 家 Agent 的本地发现与状态监控（`src/desktop/tauri/src/agent_status/`）以及跨家阻塞审批服务（`approvals/v1`）。只需补齐两层核心抽象：

```mermaid
flowchart LR
  subgraph Readers["已有 17+ 家本地解析器 (Rust)"]
    R1["Claude Code / Desktop"]
    R2["Codex / OpenCode"]
    R3["Cursor / Antigravity / WorkBuddy"]
    R4["DSH / TRAE / 其他"]
  end

  subgraph IR["统一只读层: agents.transcript/v1"]
    T["Session IR 增量流\n(seq · role · blocks · model · effort · ts)"]
  end

  subgraph Control["三层控制路由器: agents.control/v1"]
    L1["L1 协议/Hook/PTY\n(approvals/v1 · tmux/WezTerm/ConPTY · ACP/RPC)"]
    L2["L2 原生 GUI 接缝\n(DeepLink 精确切会话 + @fuyu/native-agent-adapters + computer-control/v1)"]
    L3["L3 视觉兜底\n(按需窗口截屏 + 手机端查看/人工确认)"]
  end

  Readers --> IR
  L1 -->|"静默 / 锁屏可用"| Native1["CLI / Hook / ACP 会话"]
  L2 -->|"需亮屏 / 优先后台 AX·UIA"| Native2["Antigravity / Claude Desktop / Cursor / WorkBuddy"]
  L3 -->|"适配失效或任意软件"| Native3["未知改版窗口 / 通用桌面软件"]
```

- **为什么必须把各家 GUI 定位规则抽成独立的 `@fuyu/native-agent-adapters` 插件？**
  - 原生桌面 App（尤其是 Antigravity、Cursor、Claude Desktop、WorkBuddy）的输入框与 effort/模型下拉框 DOM 结构几乎按月演进。
  - 若写死在 Rust 里，对方一更新浮屿就得发安装包；抽成官方插件（通过 `fuyu.requires` 依赖 `computer-control/v1` 与 `agents/v1`），某家改版当天推一个插件小版本热更新就能修好，且社区贡献者可直接提交新 App 适配器。
- **能力诚实声明（Capability Negotiation）**：每个会话在列表里明确上报自己的控制能力标签：`{ canReadHistory, canApprove, canSendPrompt, canSwitchEffort, controlTier: "L1" | "L2" | "L3", needsUnlock }`，前端与手机端绝不给用户「点完没反应」的黑盒错觉。

---

## 三、跨设备传输、内网穿透与端到端加密（Mobile Bridge）

### 3.1 四种跨端传输方案深度对比

| 方案 | 底层协议 | NAT 穿透 / 中继 | 端到端加密（E2EE） | 手机端形态要求 | 中国大陆网络表现 |
|---|---|---|---|---|---|
| **Iroh (`n0-computer/iroh`)** [10] | QUIC (UDP) | 原生 UDP 打洞 + 盲中继（按 Ed25519 公钥寻址） | TLS 1.3 绑定节点公钥（强 E2EE） | 需原生 App（Swift/Kotlin/Flutter 绑 Rust）或独立客户端，**浏览器 PWA 无法直跑原生 QUIC** | 极佳（支持自建国内/香港 Iroh Relay） |
| **Tailscale / `tsnet`** [10][11] | WireGuard (UDP) | ICE/STUN + DERP 加密中继 | Noise IK（Curve25519） | 需手机装 Tailscale App（iOS 占唯一 VPN 槽位，与代理软件冲突，见仓内 `orca-mobile-connection.md`） | 点对点极快；走公共 DERP 绕美国慢，需自建 DERP |
| **WebRTC DataChannel** [10] | UDP / ICE / DTLS | STUN + TURN | DTLS 1.3（传输层）+ 可选应用层加密 | 浏览器 PWA 原生支持 | 需部署信令与 TURN 服务器，移动端后台切回重连状态机较重 |
| **HTTPS / WebSocket + 应用层 E2EE** [12] | TCP (TLS) | 直连（LAN / Tailscale）或无状态盲中继 WSS | **应用层 ECDH (X25519/P-256) + AES-256-GCM**（浏览器 WebCrypto 原生支持） | **手机浏览器 / PWA 零安装即用**，也完全兼容未来原生 App | **最佳平衡**：在家走 LAN 毫秒级；外出走 Tailscale 或国内/香港自建盲中继 WSS，彻底绕开运营商 UDP QoS |

### 3.2 推荐架构：协议与传输分层（React Native + Expo 手机端 + 零信任盲中继 + 自托管与官方托管双轨）

吸取仓内 [orca-mobile-connection.md](../agent/orca-mobile-connection.md) 对 Orca 手机端慢的根因拆解（强绑美国中继、重连探测慢、每次升级经中继拉 6.4 MB 前端包），以及 Paseo [12] / Happy Coder [13] 的成功实践（2026-12-09 用户最终拍板：手机端采用 **React Native + Expo**，支持用户一键自托管部署，并由官方节点提供会员订阅覆盖服务器与苹果开发者账号成本）：

1. **客户端框架选型（React Native + Expo）**：
   - 与浮屿桌面端同属 React + TypeScript 栈，零语言切换成本；原生列表滚动、键盘弹起、底部输入栏、扫码与 APNs/FCM 离线审批推送体验远优于 WebView 壳（Happy Coder / RemoteCC 等头部同类产品均采用 Expo）。
   - 将 E2EE 加密、三路选路与 RPC 状态机抽离为纯 TypeScript 共享包 `@fuyu/mobile-client`；Expo 同时可导出轻量 Web 端，供 `fuyu.tix.xin/remote/` 与用户自托管 Docker 一键提供浏览器访问。
2. **零信任应用层 E2EE（中继盲管）**：
   - 桌面端首次开启 `@fuyu/mobile-bridge` 生成设备身份密钥对（存系统凭据管理器，绝不回传普通插件）。
   - 配对二维码包含：`{ deviceId, desktopPubKey, pairingSecret, endpoints: { lan[], tailscale[], relayUrl } }`。
   - 手机扫码后完成双向认证密钥协商（X25519/P-256 ECDH + AES-256-GCM），派生密钥存系统安全存储（iOS Keychain / Android Keystore）；**所有 RPC 请求、对话历史、审批内容、桌面截屏均在离开电脑前加密、到达手机端后解密**，中继服务器仅按 `roomId` 转发密文帧，无法窃听任何内容。
3. **三路智能选路 + 自托管与官方会员双轨**：
   - 优先级固定为：**LAN 直连（1.5s 超时）→ Tailscale IP 直连（1.5s 超时）→ 盲中继 WSS**；
   - 同步开源 **Docker Compose 一键自托管部署包**（含无状态 WSS 盲中继 + 可选 Expo Web 静态页），App 与桌面插件均支持一键填自定义服务器地址，自托管与局域网/Tailscale 全功能永久免费；
   - 官方 `fuyu.tix.xin` 托管高速中继节点与 APNs/FCM 离线推送网关通过可选会员订阅覆盖服务器带宽与 Apple Developer（\$99/年）成本。
4. **演进预留**：应用层 RPC 与 E2EE 帧格式独立于传输层；后续若需客户端直连打洞，可在 Expo Native Module 中平滑叠加 `iroh` QUIC 传输而不改上层协议。

---

## 四、微内核 + 多形态壳架构（Headless Kernel + Pluggable Shells）

### 4.1 仓内现状复盘：浮屿已走到哪一步？

核查 `main`（2026-12-09），浮屿插件第 3 版已远超早期文档描述，**绝大部分微内核难题已经解决**：
- **核心已完备**：独立 Node Cordis 宿主 + `tauri-cordis` v0.4.0 + 22 个内置插件 + `fuyu.activation` 按需加载（100 休眠插件仅多 ~3–4 MB）+ `--tier restricted` 受限宿主 + `--permission-audit` 访问记录 + `fuyu.requires` / `fuyu.provides` 跨插件服务互通（`scope.name/v1`）+ `system-context/v1` + `system-control/v1`（L0–L3）+ `accounts/v1` + `fuyu-plugin/ui` + `approvals/v1` + `fuyu.weather/v1` [14][15]。
- **桌面层已就位**：Win32 `Progman` Owner + `HWND_BOTTOM`（避开 Win11 24H2 `WorkerW` 坑）与 macOS `kCGDesktopIconWindowLevelKey + 1` 双端桌面组件画布已实现 [16]。

### 4.2 当前真正耦合在「主岛窗口 `main`」上的尾巴

要实现聊天中提出的「**把岛屿本身也抽象成插件**（即支持用户关掉灵动岛、只留桌面小组件或只留后台手机远控，甚至让第三方替换岛壳）」，排查后真正卡住的只有 3 处历史耦合，而非整套重写：

1. **非 UI 全局协调器挂在 `main` 窗口 WebView 里**：例如 `IslandRunners` 中的 `useTrayMenuCommands`（把插件托盘命令喂给 Rust）、部分快捷键/通知路由目前依赖 `main` 窗口存活（见 `kernel-plan.md` 第 118 行与 `overview.md`）。一旦关闭 `main` 窗口，这些全局桥接会中断。
2. **启动生命周期默认强建 `main` 窗口**：Tauri 启动流程默认创建并常驻 `main` WebView；参考 Tauri 2 无头托盘守护进程最佳实践 [17]，应让 **托盘 + Rust 内核 + Cordis 宿主** 成为唯一常驻根进程，各 UI 壳（`island`、`desktop-widgets`、`side-dock`、`session-board`）按用户启用的「形态开关」动态拉起或彻底销毁释放 WebView 内存。
3. **官方插件数据服务尚未全面开放**：除 `fuyu.weather/v1` 外，其余官方插件（倒数日、世界时钟、股票、番茄钟等）逐步按统一模式开放 `fuyu.<name>/v1`，才能让灵动岛、桌面小组件、手机端三端共享同一数据源。

### 4.3 渐进式解耦原则（避免「重构陷阱」）

- **Phase A（不破现有契约）**：先把新形态（`@fuyu/computer-control`、`@fuyu/native-agent-adapters`、`@fuyu/mobile-bridge`、桌面组件 `desktop.widget/v1`）**从第一行就按插件与标准服务写**，严禁再往 `main` 窗口塞新的后台 runner。
- **Phase B（剥离 `main` 窗口的后台职责）**：把托盘命令同步、全局快捷键分发、插件事件转发迁入 Rust/Cordis 宿主层（本来宿主进程就常驻，无需绕道 `main` WebView）。
- **Phase C（主岛壳可选停用）**：设置页开放「形态开关（灵动岛 / 桌面小组件 / 侧边翼 / 手机远控）」，关闭灵动岛时真正销毁 `main` WebView（托盘常驻、内存直降），实现真正意义上的 **「岛屿本身也是一个可开关的壳插件」**。

---

## 来源

1. `vercel-labs/agent-desktop` 与无障碍树 Snapshot/`@ref` 架构（2026-12-09 检索）：`agent-browser.dev` / GitHub `vercel-labs/agent-desktop` 架构分析与安全评测
2. `mediar-ai/terminator`（Playwright for desktop，Rust `terminator-rs` + MCP，2026-12-09 检索）：<https://github.com/mediar-ai/terminator>、`t8r.tech`
3. `stablyai/orca` 与 `orca computer` 子系统架构（2026-12-09 检索）：<https://github.com/stablyai/orca>
4. 2026 Rust 桌面无障碍自动化对比（`windows-mcp-server` / `terminator` / `agent-desktop`，2026-12-09 检索）：`github.com/deploymenttheory/windows-mcp-server`
5. macOS `AXUIElement` / `AXManualAccessibility` Rust 实践（`axuielement` crate，2026-12-09 检索）：<https://docs.rs/axuielement>
6. Windows UI Automation 与后台窗口消息 Rust 实践（Microsoft `windows` crate，2026-12-09 检索）：<https://github.com/microsoft/windows-rs>
7. Agent Client Protocol（ACP）规范与架构（2026-12-09 检索）：<https://agentclientprotocol.com>
8. `@agentclientprotocol/codex-acp` 与 Claude Code ACP 适配器（2026-12-09 检索）：GitHub `agentclientprotocol` 生态仓库
9. 跨 Harness 会话桥接 Session IR 架构讨论（Claude Code JSONL ↔ Codex Rollouts，2026-12-09 检索）
10. Iroh（QUIC + Ed25519 + 盲中继）与 Tailscale / WebRTC / WebSocket 对比（2026-12-09 检索）：<https://iroh.computer>、<https://github.com/n0-computer/iroh>
11. 仓内实测：[Orca 手机端连 Mac 慢：链路、原因和解决办法](../agent/orca-mobile-connection.md)
12. `getpaseo/paseo` 守护进程与跨端 E2EE 中继架构（2026-12-09 检索）：<https://github.com/getpaseo/paseo>、<https://paseo.sh>
13. `slopus/happy`（Happy Harness / `happy-server` 自建中继架构，2026-12-09 检索）：<https://github.com/slopus/happy>
14. 仓内架构文档：[插件内核分步计划（E88.3）](../../architecture/plugins/kernel-plan.md)
15. 仓内架构文档：[插件系统级控制服务 `system-control/v1` 与分级授权](../../architecture/plugins/system-control.md)
16. 仓内架构文档：[桌面组件（Desktop Widgets）架构方案](../../architecture/history/desktop-widgets-plan.md)
17. Tauri 2 无头托盘守护进程、多窗口单例与 WebView 内存休眠实践（2026-12-09 检索）：<https://v2.tauri.app>
