# 插件审批服务 `approvals/v1`（设计）

> 状态：**设计稿待确认**（2026-12-07）。任务 [E99](/docs/tasks/E/E99.md)（issue #1576 / 群反馈 `FB-71`）。实现需等本设计确认且 PR #1621（`agents/v1` 实时推送）合入 `main` 后再基于其宿主事件与按订阅启停链路开发；落地后同步补入 `docs/plugins/services-and-slots.md`（与 `INTERFACES`、`.d.mts` 保持三处一致）和 `docs/plugins/package.md`。

## 一、目标与原则

为第 3 版插件平台公开 Agent 审批流服务 `approvals/v1`，满足以下两类场景：

- **只读观察**：读取当前待审批队列、订阅审批到达与结束事件（例如外接硬件灯、远程提醒、审计记录）。
- **代为裁决**：通过 `decide(id, allow | deny)` 回传审批结果（例如审批流插件、规则自动放行/拦截插件）。

由于 `decide` 等价于替用户批准 AI Agent 在本机或远程执行命令/改文件，属于高风险能力，设计遵循四条底线：

1. **只读与裁决都要在清单声明**：不声明 `approvals:read` 不能读列表和订阅事件；不声明 `approvals:decide` 不能调用 `decide`。
2. **裁决默认拒绝、必须由用户在插件详情显式授权并可一键撤销**：安装、更新、重装均默认关闭，授权状态由 Rust 侧持久化与强制校验，插件无法自行改写。
3. **每次插件裁决都在岛上审批卡片明确标出插件来源**：用户能立即看到「由插件『某插件』允许/拒绝」，并可直接撤销授权，同时写入访问审计记录。
4. **复用 #1621（`agents/v1`）同一套宿主实时推送链路**：按订阅者启停（`provider.onInterest` + `approvals.watch` + `crate::plugin_kernel::emit_to_host`），无订阅者时不向宿主发事件。

---

## 二、服务定义与数据契约

### 2.1 归属与定位

| 项目 | 约定 |
|---|---|
| 服务名 / 导出常量 | `approvals/v1` / `approvalsV1`（`packages/plugin-services/src/services/approvals.{d.mts,mjs}`，经 `fuyu-plugin/services` 导出） |
| 默认提供者 | 内置插件 `agents`（`src/features/agent-status/host/index.mjs`），随内置 `agents` 启停；`agents` 关闭时返回 `not-ready` |
| 是否允许第三方替换 | **不允许**（不可写进 `fuyu.replaces`，在 `Services` 侧与 `essential` 同等拦截，防止第三方插件劫持审批或伪造授权校验） |
| Rust 宿主服务方法 | `#[host_service("approvals.list")]`、`approvals.decide`、`approvals.watch`（放在 `src-tauri/src/agent_approval/host.rs`） |
| 宿主内部推送事件 | `approvals.arrived`、`approvals.closed`（经 `crate::plugin_kernel::emit_to_host` 发往插件宿主） |
| 调用侧限制 | `list()`、`permission()`、`arrived`、`closed` 允许宿主与窗口插件调用；`decide()` **仅限宿主代码调用**（与 `accounts/v1`、`secrets/v1` 一致，窗口侧经 `ctx.clients.call` 委托自己的宿主），`restricted` 层级插件禁止访问整个 `approvals/v1` |

### 2.2 类型定义（全 JSON `type`，遵循 [v3-services.md](v3-services.md)）

```ts
export type ApprovalKind = "permission" | "question";
export type ApprovalDecision = "allow" | "deny";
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
  decideGranted: boolean;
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

- **隐藏内部字段**：不暴露 `agent_id`、`permissionSuggestions`（避免暗示 v1 支持 `allowAlways` 持久化提权）以及本地 HTTP hook `token`/端口。
- **队列可见性**：`list()` 与 `arrived` 只暴露当前处于队列队头、可展示的审批项（与 `agent_approval::Queue::shown()` 保持一致，每个 `(agent, sessionId)` 同一时刻至多一项）；被前一条阻塞的后续请求在队头关闭并顶上来时再发 `arrived`。
- **`canDecide` 规则**：仅当 `kind === "permission"` 且 `agent !== "cursor"`（Cursor 双卡模式本就立刻交回 Cursor 客户端，不支持浮屿侧裁决）时为 `true`；`kind === "question"` 或 `agent === "cursor"` 时为 `false`。
- **`decide` 参数限制**：
  - `decision` 在 v1 严格限定为 `"allow" | "deny"`，**不支持 `"allowAlways"` 与 `"acceptEdits"`**（防止插件把一次性授权悄悄升级为永久放行规则）；后续若需要可扩展，不破坏 v1。
  - `message` 可选，限长 500 字符、去除控制字符，主要在 `"deny"` 时附带给 Agent 作为拒绝理由。
  - `id` 必须为正整数且属于当前 `shown()` 中的未决请求。
- **单次生效（防重复裁决）**：`Queue::decide` 需在已有 `outcome` 时返回明确错误（现实现是 `get_or_insert` 静默忽略），插件侧二次调用或与用户同时点下时，后者返回 `already-decided` 错误码，不会重复触发归属提示。

### 2.4 错误码

| `code` | 触发条件 |
|---|---|
| `permission-undeclared` | 清单未声明 `approvals:read`（调 `list` / 订阅事件）或未声明 `approvals:decide`（调 `decide`） |
| `permission-denied` | 清单已声明 `approvals:decide`，但用户尚未在插件详情中授权（或已撤销） |
| `forbidden` | 窗口代码直接调用 `decide`、受限层级（`restricted`）插件访问，或无调用方插件身份 |
| `bad-params` | `id` 非正整数、`decision` 不是 `"allow" | "deny"`、`message` 非字符串或超长 |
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
| `approvals:decide` | 允许调用 `approvals/v1` 的 `decide()` | **默认关闭（`false`）** | 声明 `approvals:decide` 时清单须同时含 `approvals:read`（或校验器提示补全）；安装/更新后不会自动开启，**必须用户在插件详情页手动开启授权** |

校验层覆盖：
- `packages/plugin-manifest`：校验 `fuyu.permissions` 白名单（当前仅允许 `"approvals:read"`、`"approvals:decide"`），去重并给出 `schema.mjs` 定义。
- `packages/plugin-cli`（`fuyu-plugin check`）：静态扫描使用 `approvalsV1` / `approvals/v1` 的代码，检查 `fuyu.inject` 与 `fuyu.permissions` 是否对得上。
- `packages/plugin-review`：声明 `approvals:read` 标黄档提醒审核；声明 `approvals:decide` 列为敏感能力（与 `child_process` 同级敏感标注，不走绿档自动通过）。
- 运行时（宿主 + Rust 双重门禁）：
  - `services.allowed` / `approvals/v1` provider 在 `list()`、`decide()`、`on("arrived" | "closed")` 时都按 `caller.plugin` 查清单声明的 `declared.permissions`；
  - `decide()` 额外由 Rust 侧用宿主传入的已校验 `pluginId`（绝不信插件参数）核对用户授权表。

### 3.2 授权持久化与防篡改边界

- 授权表由 Rust 维护，保存在 `<fuyuHome>/approval-plugin-grants.json`（格式 `{ "version": 1, "grants": { "<pluginId>": { "decide": true, "grantedAt": 1733558400000 } } }`），放在插件数据目录之外，且**不暴露任何写接口给 `#[host_service]`**。
- 仅 Tauri **设置窗口**可调用以下 Tauri 命令修改授权（前端命令封装在 `src/features/agent-status/approvals/api.ts`）：
  - `get_plugin_approval_grants()`：返回所有已授权插件列表（含 `pluginId`、`grantedAt`）。
  - `set_plugin_approval_grant(plugin_id: String, granted: bool)`：开启或撤销单个插件的 `approvals:decide` 授权，并向宿主广播状态变更以便插件 `permission()` 读到最新值。
- 生命周期联动：
  - **卸载插件**：`market/v1.uninstall` 完成后清理该 `pluginId` 的授权记录，重装后回到默认关闭。
  - **更新插件**：若旧版未声明 `approvals:decide`、新版新增声明，保持默认关闭；若新版删去声明，运行时因清单检查拒绝，且自动失效。
  - **停用插件**：宿主停用插件时停止派发事件；重新启用不自动新增授权（原已授权的可保持，也可在详情页随时撤销）。

### 3.3 授权与撤销界面入口

1. **插件详情页（主授权与撤销入口）**：
   - 在 `src/windows/settings/PluginDetailTabs.tsx` 的「概览」标签（紧邻 `<PluginWindowRulesGroup />`）新增 `<PluginApprovalGrantGroup />`。
   - 仅当该插件清单声明了 `approvals:read` 或 `approvals:decide` 时显示：
     - 仅声明 `approvals:read`：以只读说明行提示该插件可查看待审命令与审批事件（不能替你批准）。
     - 声明了 `approvals:decide`：显示风险提示（「开启后，此插件可代表你允许或拒绝 Agent 的命令与文件操作请求」）与独立开关「允许代为审批 Agent 请求」（默认关闭），随时可关闭撤销。
2. **设置 → Agent → 审批（集中审计与撤销入口）**：
   - 在 `src/features/agent-status/approvals/AgentApprovalSettings.tsx`（参照现有的 `<AgentAskCallers />`）增加「已授权审批的插件」分组：列出所有已获 `approvals:decide` 授权的插件、授权时间与一键「撤销」按钮；无已授权插件时不占位。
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
  └─▶ src-tauri/src/agent_approval/{mod,server}.rs (notify closure)
        ├─▶ Tauri emit("agent-approval-requested" / "agent-approval-closed") ─▶ 岛窗口（卡片 + 插件回执）
        └─▶ 若 HOST_WATCHING == true:
              crate::plugin_kernel::emit_to_host("approvals.arrived" / "approvals.closed", payload)
                └─▶ src/features/agent-status/host/index.mjs (agents 插件)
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
2. **Rust 后端**（`src-tauri/src/agent_approval/`）：
   - `queue.rs`：`Outcome` 加 `decided_by`，重复 `decide` 返回 `already-decided`。
   - `grants.rs`（新）：`<fuyuHome>/approval-plugin-grants.json` 读写、Tauri 命令（`get_plugin_approval_grants` / `set_plugin_approval_grant`）与卸载清理钩子。
   - `host.rs`（新）：`#[host_service]` 注册 `approvals.list`、`approvals.decide`、`approvals.watch`，`pnpm gen:rust-types` 重新生成类型。
   - `mod.rs`：`notify` 闭包按 `HOST_WATCHING` 调用 `emit_to_host`，`ClosedPayload` 带 `decision` 与 `decidedBy`。
3. **宿主提供者与前端 UI**：
   - `src/features/agent-status/host/index.mjs`（拆独立模块 `approvalsHost.mjs` 控行数）：提供 `approvalsV1`，校验 `caller.plugin`、清单权限与宿主限定，接 `provider.onInterest` + `ctx.rust.on`。
   - `src/windows/settings/PluginApprovalGrantGroup.tsx` & `PluginDetailTabs.tsx` & `PluginCapabilities.tsx`：插件详情权限展示、授权开关与撤销。
   - `src/features/agent-status/approvals/`：`AgentApprovalSettings.tsx` 集中撤销列表、`useAgentApprovals.ts` 与 `AgentApprovalCard.tsx` / `AgentPlanCard.tsx` 插件裁决回执态与一键撤销，中英文文案。
4. **文档与测试**：
   - 更新 `docs/plugins/services-and-slots.md`、`docs/plugins/package.md`、`docs/architecture/contracts.md`。
   - Rust 单测（授权默认拒绝、未授权拒决、重复裁决、卸载清权、`HOST_WATCHING` 转发）；
   - Node 单测（清单校验、未声明权限拦截、窗口调用 `decide` 拒决、按订阅启停、事件载荷）；
   - 回归页（`agent-approvals.html` 增插件裁决回执态断言与快照，`plugin-detail-settings.html` / `plugin-page.html` 增插件详情授权开关断言与快照）。

---

## 七、请总管确认的 4 个设计点

1. **清单字段名**：用 `fuyu.permissions: ["approvals:read", "approvals:decide"]`（仅收极少数显式门禁的高风险能力），还是另有命名偏好？
2. **`decide()` 调用侧**：仅限宿主代码调用（窗口代码走 `ctx.clients.call` 委托自己的宿主，与 `accounts/v1` 一致），是否同意？
3. **回执卡片停留方式**：插件裁决后在岛上以回执卡片展示 4 秒（标注插件名 + 命令预览 +「撤销授权」按钮，可手动早关），是否符合预期？
4. **`whenInFront === false` 交互**：v1 保持既有行为（终端在前台且未勾选前台弹出时直接交回终端，文档说明），是否同意？
