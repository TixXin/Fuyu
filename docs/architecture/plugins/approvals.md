# 插件审批服务 `approvals/v1`（设计）

> 状态：**已实现**（2026-12-07）。任务 [E99](/docs/tasks/0-archive/E/E99.md)（issue #1576 / 群反馈 `FB-71`）。已完成两阶段全部落地：清单 `fuyu.permissions` 校验与审查、Rust 两档授权表 / 10 秒 5 次限速 / 审计 / `#[host_service]` 与按订阅推送（`emit_to_host`）、内置 `agents` 的 `approvals/v1` 宿主提供者、插件卸载清权、插件详情授权弹窗、Agent 设置页撤销列表、岛上 4 秒覆盖回执卡片以及 `docs/plugins/services-and-slots.md` / `package.md` / `contracts.md` 同步更新。

## 一、目标与原则

为第 3 版插件平台公开 Agent 审批流服务 `approvals/v1`，满足以下两类场景：

- **只读观察**：读取当前待审批队列、订阅审批到达与结束事件（例如外接硬件灯、远程提醒、审计记录）。
- **代为裁决**：通过 `decide(id, allow | deny)` 回传审批结果（例如审批流插件、规则自动放行/拦截插件）。

由于 `decide` 等价于替用户批准 AI Agent 在本机或远程执行命令/改文件，属于高风险能力，设计遵循四条底线：

1. **只读与裁决都要在清单声明**：不声明 `approvals:read` 不能读列表和订阅事件；不声明 `approvals:decide` 不能调用 `decide`。
2. **裁决默认拒绝、必须由用户在插件详情显式授权并可一键撤销**：安装、更新、重装均默认关闭，授权状态由 Rust 侧持久化与强制校验，插件无法自行改写。2026-12-17 起用户定：手机远控（`@fuyu/mobile-bridge`，来源是市场、开发或内置）装完后的「允许」框列五项（审批最高档 `allow-session-and-deny`、桌面操控、不休眠、音量和声音输出、屏幕亮度），默认都勾选、可逐项取消，用户点「允许选中的 N 项」才授予；没点就仍是未授权，已有的授权不升级，设置页的批量「一键允许全部」不带审批，其他插件不变。
3. **每次插件裁决都在岛上审批卡片明确标出插件来源**：用户能立即看到「由插件『某插件』允许/拒绝」，并可直接撤销授权，同时写入访问审计记录。
4. **复用 #1621（`agents/v1`）同一套宿主实时推送链路**：按订阅者启停（`provider.onInterest` + `approvals.watch` + `crate::plugin_kernel::emit_to_host`），无订阅者时不向宿主发事件。

---

## 二、服务定义与数据契约

### 2.1 归属与定位

| 项目 | 约定 |
|---|---|
| 服务名 / 导出常量 | `approvals/v1` / `approvalsV1`（`packages/plugin-services/src/services/approvals.{d.mts,mjs}`，经 `fuyu-plugin/services` 导出） |
| 默认提供者 | 内置插件 `agents`（`src/desktop/ui/features/agent-status/host/index.mjs`），随内置 `agents` 启停；`agents` 关闭时返回 `not-ready` |
| 是否允许第三方替换 | **不允许**（不可写进 `fuyu.replaces`，在 `Services` 侧与 `essential` 同等拦截，防止第三方插件劫持审批或伪造授权校验） |
| Rust 宿主服务方法 | `#[host_service("approvals.list")]`、`approvals.decide`、`approvals.watch`（放在 `src/desktop/tauri/src/agent_approval/host.rs`） |
| 宿主内部推送事件 | `approvals.arrived`、`approvals.closed`（经 `crate::plugin_kernel::emit_to_host` 发往插件宿主） |
| 调用侧限制 | `list()`、`permission()`、`arrived`、`closed` 允许宿主与窗口插件调用；`decide()` **仅限宿主代码调用**（与 `accounts/v1`、`secrets/v1` 一致，窗口侧经 `ctx.clients.call` 委托自己的宿主），`restricted` 层级插件禁止访问整个 `approvals/v1` |

### 2.2 类型定义（全 JSON `type`，遵循 [v3-services.md](v3-services.md)）

```ts
export type ApprovalKind = "permission" | "question";
export type ApprovalDecision = "allow" | "deny";
export type ApprovalGrantLevel = "deny-only" | "allow-and-deny";
export type ApprovalCloseReason =
  | "decided"
  | "timeout"
  | "disconnected"
  | "handedBack"
  | "shutdown"
  | "answeredElsewhere";

export type ApprovalDecidedBy =
  | { kind: "user" }
  | { kind: "plugin"; pluginId: string; displayName: string };

export type ApprovalItem = {
  id: number;
  kind: ApprovalKind;
  agent: string;
  sessionId: string;
  cwd: string | null;
  toolName: string;
  toolInput: Json;
  receivedAt: number;
  remoteHost?: string;
  canDecide: boolean;
};

export type ApprovalList = {
  approvals: ApprovalItem[];
  at: number;
};

export type ApprovalDecideParams = {
  id: number;
  decision: ApprovalDecision;
  message?: string;
};

export type ApprovalDecideResult = {
  accepted: true;
  id: number;
  decision: ApprovalDecision;
};

export type ApprovalPermissionStatus = {
  readDeclared: boolean;
  decideDeclared: boolean;
  decideGrant: "none" | ApprovalGrantLevel;
};

export type ApprovalsMethods = {
  list(): ApprovalList;
  decide(params: ApprovalDecideParams): ApprovalDecideResult;
  permission(): ApprovalPermissionStatus;
};

export type ApprovalsEvents = {
  arrived: { approval: ApprovalItem; at: number };
  closed: {
    id: number;
    reason: ApprovalCloseReason;
    decision?: ApprovalDecision;
    decidedBy?: ApprovalDecidedBy;
    at: number;
  };
};

export const approvalsV1: ServiceDefinition<ApprovalsMethods, ApprovalsEvents, {}>;
```

### 2.3 字段与边界细节

- **隐藏内部字段**：不暴露 `agent_id`、`permissionSuggestions`（避免暗示 v1 支持 `allowAlways` 持久化提权）以及本地 HTTP hook `token`/端口。例外：本会话放行见第十节。
- **队列可见性**：`list()` 与 `arrived` 只暴露当前处于队列队头、可展示的审批项（与 `agent_approval::Queue::shown()` 保持一致，每个 `(agent, sessionId)` 同一时刻至多一项）；被前一条阻塞的后续请求在队头关闭并顶上来时再发 `arrived`。
- **`canDecide` 规则**：仅当 `kind === "permission"` 且 `agent !== "cursor"`（Cursor 双卡模式本就立刻交回 Cursor 客户端，不支持浮屿侧裁决）时为 `true`；`kind === "question"` 或 `agent === "cursor"` 时为 `false`。
- **`decide` 参数限制**：
  - `decision` 在 v1 严格限定为 `"allow" | "deny"`，**不支持 `"allowAlways"` 与 `"acceptEdits"`**（防止插件把一次性授权悄悄升级为永久放行规则）；后续若需要可扩展，不破坏 v1。例外：本会话放行见第十节。
  - `message` 可选，限长 500 字符、去除控制字符，主要在 `"deny"` 时附带给 Agent 作为拒绝理由。
  - `id` 必须为正整数且属于当前 `shown()` 中的未决请求。
- **单次生效（防重复裁决）**：`Queue::decide` 需在已有 `outcome` 时返回明确错误（现实现是 `get_or_insert` 静默忽略），插件侧二次调用或与用户同时点下时，后者返回 `already-decided` 错误码，不会重复触发归属提示。

### 2.4 错误码

| `code` | 触发条件 |
|---|---|
| `permission-undeclared` | 清单未声明 `approvals:read`（调 `list` / 订阅事件）或未声明 `approvals:decide`（调 `decide`） |
| `permission-denied` | 清单已声明 `approvals:decide`，但用户尚未在插件详情中授权（或已撤销） |
| `not-permitted` | 插件仅获得「只允许拒绝（`deny-only`）」档位授权，却尝试调用 `decide({ decision: "allow" })` |
| `rate-limited` | 同一插件在 10 秒滑动窗口内 `decide` 调用超过 5 次（同时写入审计日志） |
| `forbidden` | 窗口代码直接调用 `decide`、受限层级（`restricted`）插件访问，或无调用方插件身份 |
| `bad-params` | `id` 非正整数、`decision` 不是 `"allow" \| "deny"`、`message` 非字符串或超长 |
| `not-found` | 目标审批不存在、已关闭或仍在同会话队列后方未展示 |
| `already-decided` | 目标审批已被用户或其他插件裁决，正在收尾关闭 |
| `unsupported-kind` | 目标审批为 `question` 或 `cursor`（`canDecide === false`） |
| `not-ready` | 内置 `agents` 插件关闭，或审批服务端未运行 / 审批开关未开启 |

---

## 三、权限声明、授权与撤销

### 3.1 清单声明（`package.json` → `fuyu.permissions`）

在清单 `fuyu` 下新增可选数组字段 `permissions`（仅用于需要显式门禁的极少数高风险能力，不引入通用大权限表）：

```json
{
  "fuyu": {
    "inject": { "optional": ["approvals/v1"] },
    "permissions": ["approvals:read", "approvals:decide"]
  }
}
```

| 权限项 | 作用 | 安装后默认状态 | 说明 |
|---|---|---|---|
| `approvals:read` | 允许调用 `approvals/v1` 的 `list()` 并订阅 `arrived`、`closed` | 随安装生效 | 仍需同时在 `fuyu.inject` 列出 `approvals/v1`；`fuyu-plugin check` 与市场审核强校验，插件详情「它会做什么」明确展示「读取 Agent 审批请求与命令内容」 |
| `approvals:decide` | 允许调用 `approvals/v1` 的 `decide()` | **默认关闭（`false`）** | 声明 `approvals:decide` 时清单须同时含 `approvals:read`（或校验器提示补全）；安装/更新后不会自动开启，**必须用户明确授权**（插件详情页，或手机远控装完后默认勾选的「允许」框，见第 2 条）|

校验层覆盖：
- `packages/plugin-manifest`：校验 `fuyu.permissions` 白名单（当前仅允许 `"approvals:read"`、`"approvals:decide"`），去重并给出 `schema.mjs` 定义。
- `packages/plugin-cli`（`fuyu-plugin check`）：静态扫描使用 `approvalsV1` / `approvals/v1` 的代码，检查 `fuyu.inject` 与 `fuyu.permissions` 是否对得上。
- `packages/plugin-review`：声明 `approvals:read` 标黄档提醒审核；声明 `approvals:decide` 列为敏感能力（与 `child_process` 同级敏感标注，不走绿档自动通过）。
- 运行时（宿主 + Rust 双重门禁）：
  - `services.allowed` / `approvals/v1` provider 在 `list()`、`decide()`、`on("arrived" | "closed")` 时都按 `caller.plugin` 查清单声明的 `declared.permissions`；
  - `decide()` 额外由 Rust 侧用宿主传入的已校验 `pluginId`（绝不信插件参数）核对用户授权表。

### 3.2 两档授权、持久化与防篡改边界

- 裁决授权分为两档，用于最小权限隔离（自动拦危险命令的插件不必拿到放行权）：
  - **`deny-only`（只允许拒绝）**：仅允许调用 `decide({ decision: "deny" })`；调用 `decide({ decision: "allow" })` 一律返回 `not-permitted` 并写入审计记录。授权弹窗**默认选中此档**。
  - **`allow-and-deny`（允许和拒绝）**：允许调用 `decide` 执行放行或拒绝。需用户主动切换并在阅读风险提示后确认。
- 授权表由 Rust 维护，保存在 `<fuyuHome>/approval-plugin-grants.json`（格式 `{ "version": 1, "grants": { "<pluginId>": { "level": "deny-only" | "allow-and-deny", "grantedAt": 1733558400000 } } }`），放在插件数据目录之外，且**不暴露任何写接口给 `#[host_service]`**。
- Tauri 命令按调用窗口 label 强校验（防止 `plugin-window-*` 越权调用）：
  - `get_plugin_approval_grants()`：仅允许 `settings` / `main` 窗口读取全部已授权插件列表（含 `pluginId`、`level`、`grantedAt`）。
  - `set_plugin_approval_grant(plugin_id: String, level: Option<ApprovalGrantLevel>)`：`settings` 窗口可授权、切换档位或传 `null` 撤销；`main`（岛窗口）**仅允许传 `null` 撤销**，绝不允许授予或升档；其余窗口一律拒绝。
  - `get_plugin_approval_audit()`：仅允许 `settings` 窗口读取最近 50 条插件审批审计记录（含超限 `rate-limited` 与越档 `not-permitted`）。
- 生命周期联动：
  - **卸载插件**：`market/v1.uninstall` 完成后清理该 `pluginId` 的授权记录，重装后回到默认未授权。
  - **更新插件**：若旧版未声明 `approvals:decide`、新版新增声明，保持默认未授权；若新版删去声明，运行时因清单检查拒绝，且自动失效。
  - **停用插件**：宿主停用插件时停止派发事件；重新启用不自动新增或升档授权。

### 3.3 授权弹窗与撤销界面入口

1. **插件详情页（主授权与撤销入口）**：
   - 在 `src/desktop/ui/windows/settings/PluginDetailTabs.tsx` 的「概览」标签（紧邻 `<PluginWindowRulesGroup />`）新增 `<PluginApprovalGrantGroup />`。
   - 仅当该插件清单声明了 `approvals:read` 或 `approvals:decide`（或已有遗留授权）时显示：
     - 仅声明 `approvals:read`：只读提示该插件可查看待审命令与审批事件（不能代为裁决）。
     - 声明了 `approvals:decide`：显示当前授权状态（「未授权」「只允许拒绝」「允许和拒绝」）、风险说明，以及「授权 / 更改权限」「撤销授权」按钮。
     - 点击「授权」或「更改权限」弹出明确确认弹窗：**默认选中「只允许拒绝」**，中英文均明确提示**「允许插件放行等同于你本人放行 Agent 的命令和文件操作，请仅在完全信任该插件时开启『允许和拒绝』」**，须用户主动点击确认后生效。
2. **设置 → Agent → 审批（集中审计与撤销入口）**：
   - 在 `src/desktop/ui/features/agent-status/approvals/AgentApprovalSettings.tsx`（参照现有的 `<AgentAskCallers />`）增加「已授权审批的插件」分组：列出所有已获 `approvals:decide` 授权的插件、授权档位、授权时间与一键「撤销」按钮；无已授权插件时不占位。
3. **岛上审批卡片快捷撤销**：
   - 插件完成裁决的回执卡片上直接提供「撤销授权」动作按钮（详见第四节）。

---

## 四、审批卡片归属标识与审计

当前 `useAgentApprovals.ts` 收到 `agent-approval-closed` 后会立刻把卡片从队列移除；如果插件在审批到达后几十毫秒内就调用了 `decide`，用户完全看不到「刚才有一条命令被某个插件自动放行了」。

设计如下改造，确保每次插件裁决对用户**可见、可溯源、可立即止损**：

1. **后端事件载荷扩展**：
   - `agent_approval::queue::Outcome` 新增 `decided_by: DecidedBy`（`User` | `Plugin { plugin_id: String, display_name: String }`）。
   - `ApprovalEvent::Closed` 及 Tauri 事件 `agent-approval-closed` 载荷扩展为：
     ```ts
     type AgentApprovalClosed = {
       id: number;
       reason: AgentApprovalCloseReason;
       decision?: "allow" | "deny";
       decidedBy?: { kind: "plugin"; pluginId: string; displayName: string };
     };
     ```
   - 用户手动点击审批时省略 `decidedBy`，既有行为零变化。
2. **审批卡片插件回执态（Island UI）**：
   - 当 `useAgentApprovals` 收到带 `decidedBy.kind === "plugin"` 的 `agent-approval-closed` 时，不立即静默丢弃卡片，而是将其保留为**插件已裁决回执态**（展示 **4 秒** 后自动收起，或用户点「关闭」立即收起；若后面还有排队审批，收起后立即展示下一条；即使插件在卡片打开前已完成裁决，也会附带原请求摘要短暂浮出回执，保证用户知情）。
   - 卡片样式（`AgentApprovalCard` / `AgentPlanCard`）：
     - `tone` 依结果切为对应状态（允许 / 拒绝），正文仍保留命令/操作预览，让用户一眼看清批了什么；
     - 在 `AgentNoticeCard` 的 `meta` 区域展示归属徽标：**「由插件「<插件名>」已允许」** / **「由插件「<插件名>」已拒绝」**（EN：`Allowed by plugin "<Name>"` / `Denied by plugin "<Name>"`，悬停 `title` 显示 `pluginId`）；
     - 底部操作条替换为两个明确按钮：**「撤销授权」**（直接撤销该插件的 `approvals:decide` 并收起回执）与 **「知道了」**（立即关闭回执）。
3. **活动与审计记录**：
   - 复用宿主 `recorded.access.service(plugin, "approvals/v1", "decide")`（插件详情 →「活动」页可见调用记录），并在 Rust 侧保留最近 N 条（如 50 条）插件审批审计日志（时间、插件 ID、审批 ID、Agent、工具名、结果），供诊断与排查。

---

## 五、与 #1621（`agents/v1` 实时推送）的对接方式

完全对齐 PR #1621 的链路设计，等 #1621 合入 `main` 后再基于其修改：

```text
Agent Hook / OpenCode
  └─▶ src/desktop/tauri/src/agent_approval/{mod,server}.rs (notify closure)
        ├─▶ Tauri emit("agent-approval-requested" / "agent-approval-closed") ─▶ 岛窗口（卡片 + 插件回执）
        └─▶ 若 HOST_WATCHING == true:
              crate::plugin_kernel::emit_to_host("approvals.arrived" / "approvals.closed", payload)
                └─▶ src/desktop/ui/features/agent-status/host/index.mjs (agents 插件)
                      └─▶ approvalsProvider.emit("arrived" / "closed", payload)
                            └─▶ 订阅了 approvals/v1 的插件（已声明 approvals:read）
```

- **按订阅启停**：复用 #1621 新增的 `provider.onInterest((events) => ...)`（`packages/plugin-base/src/host/service-interest.mjs`），仅当至少有一个合法订阅者监听 `arrived` 或 `closed` 时调用 `ctx.rust.call("approvals.watch", { watching: true, seq })`，全部退订或插件停用时发 `{ watching: false, seq }`（沿用 `agents.watch` 的单调 `seq` 与连接断开清理，防止乱序和泄漏）。
- **无需轮询线程**：审批本身由 HTTP hook 与 OpenCode worker 事件驱动，`notify` 闭包里直接判 `AtomicBool` 转发即可，无额外后台轮询开销。
- **窗口与 `whenInFront` 交互**：
  - 仅在用户开启了「在岛上处理 Agent 审批」且内置 `agents` 插件启用时，审批才会进入队列并触发 `approvals/v1`。
  - 当「前台终端在最前时不在岛上弹出（`whenInFront === false`）」开启时，现有逻辑会在岛窗口收到 `agent-approval-requested` 后立刻把请求交回终端（`handedBack`）。**需确认项**：有已授权审批插件订阅时，保持现有 `whenInFront` 交回逻辑（插件收到 `closed(handedBack)`），还是允许配置/保持由用户设置决定？建议 v1 **保持现有 `whenInFront` 行为不变**，在文档中写清「终端在前台且未勾选『终端在前台也在岛上显示』时，请求会立即交回终端，不经插件审批」，避免与用户前台终端抢焦点。

---

## 六、实现拆分与测试计划（待设计确认且 #1621 合入后开工）

1. **公共契约与清单**（先独立提交）：
   - `packages/plugin-manifest`：新增 `fuyu.permissions` 校验与 schema（`approvals:read`、`approvals:decide`）。
   - `packages/plugin-base`：透传 `declared.permissions`、禁止第三方 `replaces` `approvals/v1`、暴露只读权限查询给 `services.mjs` / provider。
   - `packages/plugin-services`：新增 `approvals.{d.mts,mjs}` 与 `INTERFACES` 登记（`@since` 填目标版本）。
   - `packages/plugin-cli` & `packages/plugin-review`：静态检查与敏感审核标注。
2. **Rust 后端**（`src/desktop/tauri/src/agent_approval/`）：
   - `queue.rs`：`Outcome` 加 `decided_by`，重复 `decide` 返回 `already-decided`。
   - `grants.rs`（新）：`<fuyuHome>/approval-plugin-grants.json` 读写、Tauri 命令（`get_plugin_approval_grants` / `set_plugin_approval_grant`）与卸载清理钩子。
   - `host.rs`（新）：`#[host_service]` 注册 `approvals.list`、`approvals.decide`、`approvals.watch`，`pnpm gen:rust-types` 重新生成类型。
   - `mod.rs`：`notify` 闭包按 `HOST_WATCHING` 调用 `emit_to_host`，`ClosedPayload` 带 `decision` 与 `decidedBy`。
3. **宿主提供者与前端 UI**：
   - `src/desktop/ui/features/agent-status/host/index.mjs`（拆独立模块 `approvalsHost.mjs` 控行数）：提供 `approvalsV1`，校验 `caller.plugin`、清单权限与宿主限定，接 `provider.onInterest` + `ctx.rust.on`。
   - `src/desktop/ui/windows/settings/PluginApprovalGrantGroup.tsx` & `PluginDetailTabs.tsx` & `PluginCapabilities.tsx`：插件详情权限展示、授权开关与撤销。
   - `src/desktop/ui/features/agent-status/approvals/`：`AgentApprovalSettings.tsx` 集中撤销列表、`useAgentApprovals.ts` 与 `AgentApprovalCard.tsx` / `AgentPlanCard.tsx` 插件裁决回执态与一键撤销，中英文文案。
4. **文档与测试**：
   - 更新 `docs/plugins/services-and-slots.md`、`docs/plugins/package.md`、`docs/architecture/contracts.md`。
   - Rust 单测（授权默认拒绝、未授权拒决、重复裁决、卸载清权、`HOST_WATCHING` 转发）；
   - Node 单测（清单校验、未声明权限拦截、窗口调用 `decide` 拒决、按订阅启停、事件载荷）；
   - 回归页（`agent-approvals.html` 增插件裁决回执态断言与快照，`plugin-detail-settings.html` / `plugin-page.html` 增插件详情授权开关断言与快照）。

---

## 安全

### 风险提示

**插件调用 `approvals/v1.decide({ decision: "allow" })` 放行一条审批请求，其安全后果完全等同于用户本人在终端或岛上点击「允许」**——AI Agent 将立即在本机或已连接的 SSH 远程主机上执行对应命令、修改文件或调用工具。用户授权弹窗的中英文文案必须明确告知这一点，默认只给「只允许拒绝」档位，仅在明确信任插件规则与源码时才手动升级为「允许和拒绝」。

### 核心护栏

1. **最小权限两档授权**：
   - 默认不授任何裁决权；授权弹窗默认选中「只允许拒绝（`deny-only`）」。
   - 仅持 `deny-only` 的插件调 `decide("allow")` 在 Rust 侧直接返回 `not-permitted` 并记入审计。
   - v1 不暴露 `allowAlways` / `acceptEdits`，防止一次性审批权升级为持久化自动放行规则。例外：本会话放行见第十节。
2. **同插件调用限速（防死循环批量放行）**：
   - Rust 侧对每个 `pluginId` 维护 10 秒滑动窗口计数器，窗口内最多允许 **5 次** `decide`（无论允许还是拒绝均计入）。
   - 超出阈值后直接拒绝并返回 `rate-limited`，同时写入审计记录（标明 `outcome: "rateLimited"`），防止存在 bug 或恶意循环的插件在短时间内批量放行大量命令。
3. **当前打开卡片的覆盖回执**：
   - 即使用户已经在岛上点开或正在查看某张审批卡片，已授权插件的 `decide` 依然会生效，以保证自动化规则（如超时拦截、紧急阻断）不被 UI 状态卡住。
   - 此时岛上**不会静默关闭原卡片**，而是让插件裁决回执直接覆盖在同一张审批卡片上（保留原命令/操作预览、显著标出「由插件『<插件名>』已允许 / 已拒绝」、停留 4 秒并可手动早关），并把底部动作替换为「撤销授权」与「知道了」，确保用户立刻感知谁动了正在看的请求并能一键止损。
4. **防越权与防自授**：
   - 授权表落在插件数据目录之外的 Rust 文件，不提供给宿主 RPC 写入口；
   - `set_plugin_approval_grant` 校验调用窗口 label：`plugin-window-*` 一律拒绝，`main`（岛窗口）只允许撤销不允许授予，仅 `settings` 窗口可授予或切档；
   - `approvals/v1` 禁止第三方 `replaces`，`decide()` 仅限宿主代码调用，`restricted` 层级插件完全禁用。

---

## 七、已确认的设计决定（2026-12-07）

1. **清单字段名**：采用 `fuyu.permissions: ["approvals:read", "approvals:decide"]`（仅收极少数显式门禁的高风险能力）。
2. **`decide()` 调用侧**：仅限宿主代码调用（窗口代码经 `ctx.clients.call` 委托自己的宿主，与 `accounts/v1` 一致）。
3. **回执卡片停留与覆盖**：插件裁决后在岛上展示 4 秒回执卡片（若用户正打开原卡则直接覆盖原卡，标插件名 + 命令预览 + 一键「撤销授权」，可早关）。
4. **`whenInFront === false` 交互**：v1 保持既有行为（终端在前台且未勾选前台弹出时直接交回终端，文档写明）。
5. **两档授权与默认档**：分「只允许拒绝（`deny-only`）」与「允许和拒绝（`allow-and-deny`）」，弹窗默认选「只允许拒绝」，越档调 `allow` 返回 `not-permitted`。
6. **限速与审计**：同插件每 10 秒最多 5 次 `decide`，超限返回 `rate-limited` 并记审计。

---

## 八、提交入口 `submit()`（B117 / issue #1880，2026-12-10）

Antigravity 这类代理只有在自己权限判断之前触发的 `PreToolUse`，没有审批钩子，主程序不拦（a556510de）。`submit()` 让插件按需替它们接管，复用原生卡片、快捷键、「等你」状态和手机远控，而不是各自画一套 UI。

| 项目 | 约定 |
|---|---|
| 调用 | `submit({ agent, sessionId, cwd?, toolName, toolInput })`，仅宿主代码；方法超时 135 秒 |
| 权限 | 清单声明 `approvals:submit`（须含 `approvals:read`）；不需要用户授权：提交只是请用户来批，结果只回给提交的插件，浮屿自己不执行任何东西。审核标为敏感 |
| 能用哪些代理的名义 | 只限没有原生审批钩子的代理（Rust `decision.rs` 的 `SUBMITTABLE`，目前只有 `antigravity`）；`Agent::Antigravity` 不进 HTTP 路由，钩子打不到。其他返回 `unsupported-agent`，防止冒充 Claude Code 等的卡片 |
| 防刷 | 每插件同时在审 4 条、10 秒内 10 次（`rate-limited`）；`sessionId` / `toolName` / `cwd` 去控制字符、最长 256，`toolInput` 最大 16 KB |
| 来源可见 | 请求带 `submittedBy: { pluginId, displayName }`，岛上卡片标题前写「经插件『名字』」 |
| 结果 | Rust 立即返回 `{ id }`，后台线程等用户处理（上限照旧 2 分钟），关闭后经宿主事件 `approvals.submitted` 推回；`agents` 宿主按 `id` 交给等着的 `submit()`，事件先于返回值到达也能对上。允许类（含总是允许、接受编辑）记 `allow`，拒绝记 `deny` 带理由，其余（交回、超时、断开、退出）一律 `ask` |
| 失败方向 | 约定插件把 `ask` 和任何错误都当成「不表态」，让代理按自己的设置走，不能因为浮屿没开而卡住或拦下代理。例外：用户选了要在岛上把关的插件，可以把「没人处理」改成拒绝并写明原因（`antigravity-approval` 0.4.6 起） |

---

## 九、岛关着时谁来审批：`attend()`（E113.11.7 / issue #2040，2026-12-13）

岛开着时一切照旧。岛不在时，请求只在「现在真的有人能处理」时继续等，否则立刻交回终端。**交回终端不等于允许**：回给代理的是空答案，PreToolUse 一类的代理回 `ask`。判断在 Rust 的 `agent_approval/audience.rs`，下面几条全部满足才算有人：

| 条件 | 从哪知道 |
|---|---|
| 用户开着「在岛上处理审批」，没有暂停提醒，没在游戏勿扰，`agents` 插件开着 | `fuyu-agent-approval` 的 `onIsland`（没存过按关处理）和提醒出口 |
| 插件说了「现在有人能处理」 | `attend({ attending: true })`，只限声明了 `approvals:decide` 的插件的宿主代码 |
| 用户给这个插件的授权是「允许和拒绝」或「允许、本会话允许和拒绝」 | `approval-plugin-grants.json`；`deny-only` 不算 |
| 插件还在运行 | 插件停掉、宿主断开都自动当作没人 |
| 请求是权限审批 | 提问（`question`）插件答不了，一律交回 |

- 只订阅 `arrived` 不算有人：「手机远控」的桥一开就会订阅，手机不一定连着。它在有手机连上时报 `true`，全断开时报 `false`（插件 0.12.0 起，更早的版本不会报，按没人处理）。
- 排队中的请求每 250 毫秒按同一张表核对一次。关岛、手机断开、撤销授权、停掉插件，都会让等着的请求（包括排在同一会话后面、还没显示的）马上以 `handedBack` 关闭；已经点过的结果不会被改，交回之后才到的「允许」会被拒绝。
- 宿主把正在报到的插件整份发给 Rust（`approvals.attend`，带递增的 `seq`），晚到的旧消息不生效。

---

## 十、按会话放行：`sessionAllow` 与第三档授权（E113.19.5 / issue #2058，2026-12-13）

- **只给 Claude Code 和 Qoder CLI，只放行名单里的范围**：`crates/fuyu-kernel/src/agent_approval/session_allow.rs` 对照 `session_commands.rs`（命令表）、`session_paths.rs`（项目内文件）、`session_tools.rs`（公网域名、只读 MCP 工具）和 `rule_text.rs`（看不见的字符）生成 `ApprovalItem.sessionAllow`，认不出的一律只有单次允许。展示的说明和回给代理的规则是同一次解析的结果，`destination` 固定为 `session`。完整名单和理由见 [mobile-agent-protocol.md](mobile-agent-protocol.md)「只放行名单里的」。
- **独立第三档授权 `"allow-session-and-deny"`**：`approval-plugin-grants.json` 存量 `"deny-only"` 与 `"allow-and-deny"` 含义不变、升级不自动升档，读到未知档位按未授权处理；仅用户在插件详情授权弹窗显式选定第三档后才允许调用 `decide({ id, decision: "allowSession", sessionAllowId })`。
- **同一把队列锁原子核验与审计**：`Queue::decide` 在同一把 `Mutex<Queue>` 锁内同时核对 `id` 处于队头未决态且 `session_allow.id == sessionAllowId`，不匹配返回 `scope-mismatch` 且保持原审批继续等待；审计 `PluginApprovalAuditEntry` 记录 `scope`，岛上弹出 4 秒「已允许（本会话）」覆盖回执卡片。详见 [mobile-agent-protocol.md](mobile-agent-protocol.md)「审批选「本会话都允许」」。
- **写授权文件失败时**：升档先写盘，写不进就保持原档并报错；撤销和降档在内存里立即生效，写不进也报错，界面提示「重启后可能恢复」并留着重试按钮。
- **终端里已经处理过的请求**不再接受插件或岛上的决定，返回 `not-found`。

岛上卡片自己的「始终允许」（只有 Claude Code 有，用户亲手点，不受上面的名单限制）：只把 `addRules` 且 `behavior` 写明 `allow` 的规则回给代理，`setMode`、`addDirectories`、`replaceRules`、`removeRules` 和认不出的改动一律丢掉，一条不剩就按单次允许。按钮写条数、提示逐条列全，列出来的就是会生效的；后端 `always_allow.rs` 和前端 `preview.ts` 用同一份样本 `always_allow_cases.json` 对照。其他代理传来这个决定按单次允许处理。

已知的限制（没做，记在这里）：

- 审批 `id` 每次启动从 1 开始，`mode:acceptEdits` 在所有会话里是同一个范围标识。手机确认框开着时浮屿恰好重启，确认可能落到同号的另一条请求上；单次允许也一样。要修就让 `id` 从随机值开始，或把会话写进范围标识。
- 授权文件里认不出的档位按未授权处理，但下次写文件时会丢掉这些条目；`version` 不参与判断。
- 撤销授权只拦住之后的决定，收不回已经交给代理的会话规则，要结束那个会话才失效。岛上的回执只写「已允许（本会话）」，没写范围。

---

## 十一、代为回答 AI 提问：`questions` 与 `decision: "answer"`（E113.19.26 / issue #2117，2026-12-15）

- **透传已归一结构**：内核 `agent_approval/question.rs` 只对四家已归一提问结构的代理（Claude Code、OpenCode、MiMo、ZCode）解析 `questions: ApprovalQuestion[]`（每题含 `question`、`header?`、`multiSelect`、`allowCustom`、`options: { label, description? }[]`），并在 `HostApprovalItem` 附带可选 `questions`、置 `canDecide: true`；其余代理或异常结构不下发 `questions` 且 `canDecide: false`。
- **与「允许」同级授权与校验**：`decide({ id, decision: "answer", answers })` 要求插件持有 `"allow-and-deny"` 或 `"allow-session-and-deny"` 档位（`"deny-only"` 拒返回 `not-permitted` 并记审计），受同一套 10 秒 5 次限速约束；内核严格核对每一题都有答案、`allowCustom: false` 的题只允许选项标签、自定义文本清控制字符且限 2000 字符，随后复用 `Queue::decide` + `question_reply` 原有回写路径；`closed` 事件附 `decision: "answer"`。
- **关岛接力**：`Attendants::can_answer` 对 `Kind::Question` 同样按 `Decision::Answer` 权限判断，已连接且获授权的手机远控在关岛时也能接住提问；未授权或断连时立即交回终端。
