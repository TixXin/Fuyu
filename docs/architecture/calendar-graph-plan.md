---
status: active
task: C5b
last_reviewed: 2026-12-14
---

# 日历接入 Microsoft Graph 方案（C5b）

> **实现状态（2026-12-11）**：代码已按下面的推荐做完（第 8 节五个问题都取了推荐项：PKCE 为主、内置 Client ID 且运行时环境变量可覆盖、保留 ICS 入口、首次自动同步全部子日历、删除只清本机凭据）。文件是 `src/desktop/tauri/crates/fuyu-kernel/src/calendar/graph_auth.rs`、`graph.rs`，用本机假服务器和假令牌端点测过授权码交换、刷新、轮换、失效、分页和映射。**还没做、等用户**：第 7 节的 Entra 应用注册和拿到公共 Client ID（构建时设 `FUYU_MS_GRAPH_CLIENT_ID`），以及用真实账号登录一次的实测；设备码兜底和「设置里让企业用户填自己的 Client ID」没做（原计划按反馈再补）。

本文档规划如何在现有日历模块（`src/desktop/tauri/src/calendar/` 与 `src/desktop/ui/features/calendar/`）中新增 **Microsoft Graph** 日历来源，以支持新版 Outlook、个人 Microsoft 账户（Outlook.com / Hotmail）以及工作 / 学校 Microsoft 365 账户的只读同步，同时保持与现有 CalDAV / ICS 来源及多来源合并、子日历隐藏（C215）无缝并存。

> 前置依赖：Microsoft Graph OAuth 需要在 Microsoft Entra（Azure）注册应用以获取公共客户端 `Client ID`。该步骤必须由项目维护者（用户本人）完成，本文档末尾给出逐步操作清单与待定事项。

---

## 1. 为什么需要 Microsoft Graph

- 现有 Outlook 接入依赖「发布 ICS 链接」（[calendar.md](../features/calendar.md)「日历从哪里来」）：
  - 许多企业 Microsoft 365 租户默认禁用「对外发布 ICS 链接」，用户无法拿到订阅地址；
  - 发布的 ICS 往往不包含完整的在线会议链接（如 Teams `onlineMeeting.joinUrl`）、参与状态（已拒绝 / 暂定）或子日历颜色；
  - 公开 ICS 链接本身等同明文读凭证，部分组织策略禁止使用。
- Microsoft Graph 提供官方只读 REST API（`/me/calendars`、`/me/calendars/{id}/calendarView`），支持标准 OAuth 2.0 授权、增量刷新令牌、多子日历与原生 Teams 会议链接。

---

## 2. OAuth 授权流程：PKCE 为主、设备码备选

桌面端属于 **Public Client**（无法安全保存 `client_secret`），Microsoft Identity Platform v2.0 对桌面应用支持两种标准流程：

| 对比维度 | Authorization Code + PKCE（本机回环回调，**推荐主方案**） | Device Code Flow（设备码，备选兜底） |
|---|---|---|
| 用户体验 | 点「使用 Microsoft 登录」→ 拉起系统默认浏览器登录并同意 → 自动跳回本地回调页显示「已授权，可关闭此标签页」，无需复制代码 | 弹出一段 8 位代码 + 网址 `microsoft.com/devicelogin`，用户手动打开浏览器、输入代码再登录 |
| 企业条件访问兼容 | 高（支持 Conditional Access、SSO、Windows Web 账户/Passkey/FIDO2 硬件密钥） | 较低（部分企业租户出于防钓鱼考虑明确禁止 Device Code Flow） |
| 网络/端口要求 | 需要绑定本机 `127.0.0.1:<随机空闲端口>`（复用仓库已有的 `tiny_http`，仅监听 loopback） | 无需本地监听端口，纯 outbound HTTPS 轮询 |
| 令牌获取 | 用 `code` + `code_verifier` 换取 `access_token` + `refresh_token` | 轮询 `/token` 端点直至用户完成授权 |

### 推荐主流程（Authorization Code + PKCE）

1. 前端「设置 → 日历 → 添加日历 → Outlook（Microsoft 账号登录）」点击「登录 Microsoft 账户」，调用 Rust 命令 `start_graph_calendar_auth(name?: string)`。
2. Rust 侧生成：
   - 随机 `state`（32 字节 Base64URL）；
   - PKCE `code_verifier`（43–128 字符随机安全串）与 `code_challenge = BASE64URL(SHA256(code_verifier))`（`S256`）；
   - 启动一次性 `tiny_http::Server::http("127.0.0.1:0")` 拿到系统分配的空闲端口，构造 `redirect_uri = http://127.0.0.1:<port>/callback`（Microsoft Entra 对桌面 loopback 允许任意端口匹配 `http://localhost`）。
3. 拼装授权地址并通过系统浏览器打开（复用 `opener`）：
   - `https://login.microsoftonline.com/common/oauth2/v2.0/authorize`
   - 参数：`client_id`、`response_type=code`、`redirect_uri`、`response_mode=query`、`scope=offline_access User.Read Calendars.Read`、`state`、`code_challenge`、`code_challenge_method=S256`、`prompt=select_account`。
4. 本地回调监听等待最长 5 分钟（支持前端调用 `cancel_graph_calendar_auth` 主动取消）：
   - 校验 `state` 一致，拒收缺失或被篡改的回调；
   - 若返回 `error`（如 `access_denied`、`admin_consent_required`），向浏览器返回简明中文/英文结果页并返回对应 `UserError`；
   - 拿到 `code` 后立即关闭临时 HTTP 监听，向 `https://login.microsoftonline.com/common/oauth2/v2.0/token` 发送表单 POST（携带 `grant_type=authorization_code`、`client_id`、`code`、`redirect_uri`、`code_verifier`）换取令牌。
5. 用新拿到的 `access_token` 请求 `/me?$select=displayName,mail,userPrincipalName` 与 `/me/calendars`，写入来源与凭据，并立即触发一次同步。

### 备选兜底（Device Code Flow）

若用户环境拦截本地浏览器回环或后续确认需要无浏览器场景，可复用同一套令牌结构增加 `start_graph_device_code`：调用 `/common/oauth2/v2.0/devicecode` 返回 `user_code` + `verification_uri`（前端展示复制按钮），后台轮询 `/common/oauth2/v2.0/token`（遵循 `interval` 与 `expires_in`）。

---

## 3. 权限范围（Scopes）与租户策略

遵循最小权限原则，仅申请只读权限：

| Scope | 用途 | 是否需要管理员同意 |
|---|---|---|
| `offline_access` | 获取 `refresh_token`，支持后台 15 分钟自动续期 | 否 |
| `User.Read` | 读取账号邮箱 / 显示名，用于设置页展示来源账号 | 否 |
| `Calendars.Read` | 只读用户主日历及可见共享/子日历与日程 | 个人账户否；多数工作/学校账户否，严格受限租户需 IT 审批 |

- **不申请** `Calendars.ReadWrite`、`Mail.Read` 等无关或写权限。
- 端点默认使用 `/common`，同时兼容个人 Microsoft 账户（`consumers`）与多租户 Microsoft 365 组织账户（`organizations`）。

---

## 4. 令牌存储、刷新与防密钥外泄

严格遵守 [v3-secrets.md](plugins/v3-secrets.md) 与 [data-storage.md](data-storage.md)：

### 4.1 持久化分工

1. **非敏感元数据 → `calendar-sources.json`**（沿用 `src/desktop/tauri/crates/fuyu-kernel/src/calendar/sources.rs`）：
   - `SourceKind` 新增 `MicrosoftGraph`（序列化为 `"microsoftGraph"`）；
   - `CalendarSource` 已有字段完全够用：`id`、`kind: SourceKind::MicrosoftGraph`、`name`、`url: ""`、`host: "graph.microsoft.com"`、`username`（存 `mail` 或 `userPrincipalName`）、`calendars: Vec<SubCalendar>`；
   - **不存** `access_token`、`refresh_token` 或 `id_token`。
2. **敏感令牌 → 系统凭据管理器**（沿用 `CREDENTIAL_SERVICE = "com.tixxin.fuyu.calendar"`，账户名为 `source.id`）：
   - 凭据值存 JSON 字符串（仅 Rust 侧读写，**绝不序列化到任何 IPC 返回值或事件中**）：
     ```json
     {
       "refreshToken": "...",
       "tenantId": "common"
     }
     ```
   - **`access_token` 仅驻留进程内存**（`Mutex<BTreeMap<String, CachedAccessToken>>`，记录 `token` 与 `expires_at: Instant`）：
     - 避免每次 15 分钟刷新都写 Windows 凭据管理器 / macOS 钥匙串；
     - 沿用 `sources.rs` 现有的 `REMEMBERED` 内存缓存策略（FB-12）：应用启动后每个来源只读一次钥匙串，不在轮询中重复触发 macOS 钥匙串弹窗。

### 4.2 自动刷新与失效处理

- 每次同步前检查内存 `CachedAccessToken`：若不存在或距过期不足 **5 分钟**，则使用 `refresh_token` 向 `/common/oauth2/v2.0/token`（`grant_type=refresh_token`）换取新令牌。
- 若响应带回新的 `refresh_token`（令牌轮换），静默调用 `sources::save_secret` 更新凭据库并同步更新 `REMEMBERED`。
- 若刷新返回 `400 invalid_grant` / `interaction_required` / `consent_required`（密码修改、MFA 撤销、管理员收回授权等）：
  - 清除该来源的内存 `access_token`；
  - 上报专用错误码 `calendar.graphReauth`（同时登记进 `src/desktop/tauri/crates/fuyu-base/src/user_error_codes.json` 与 `src/desktop/ui/i18n/sections/errors.ts`）；
  - 设置页该来源行显示「授权已过期」与「重新登录」按钮，**保留来源 ID、子日历隐藏设置（`hiddenCalendars`）和自定义颜色**，重新授权覆盖同一 `source.id` 的凭据即可恢复。
- 所有 `reqwest` 错误一律 `.without_url()` 并经过 `UserError::redact` 抹除任何潜在令牌或查询串。

---

## 5. 与现有 CalDAV / ICS 并存，以及复用 C215 合并与隐藏

### 5.1 统一进入 `calendar/sync.rs` 调度

- `src/desktop/tauri/src/calendar/mod.rs` 的 `read_source` 按 `source.kind` 分发：
  - `SourceKind::Ics` → 现有 ICS 下载解析；
  - `SourceKind::Caldav` → 现有 CalDAV 同步；
  - `SourceKind::MicrosoftGraph` → 新模块 `src/desktop/tauri/crates/fuyu-kernel/src/calendar/graph.rs`。
- 由此自动复用 `sync.rs` 的全部保障：
  - 同一轮并发读取、单飞合并（40 秒等待、15 分钟自动周期、10 分钟卡死作废、`calendar.syncing` 首次同步提示）；
  - `save_discovered` 自动落盘子日历清单与颜色（只需将 `sync.rs` 第 164 行判断扩展为 `matches!(source.kind, SourceKind::Caldav | SourceKind::MicrosoftGraph)`）；
  - `calendar/v1` 宿主服务无需改协议即可把 Graph 日程暴露给岛、托盘卡片与第三方插件。

### 5.2 Graph API 到 `CalendarEvent` 的字段映射

1. 拉取子日历列表：`GET /me/calendars?$select=id,name,hexColor,color,isDefaultCalendar&$top=50`
   - 映射为 `SubCalendar { name, color: hex_color }`（`hexColor` 已有 `#RRGGBB`；若为空则按 Graph 预设色名映射到对应 hex 或 `None`）；
   - 子日历上限沿用 20 个（与 CalDAV 一致），避免企业账号订阅过多共享日历拖慢同步。
2. 按每个子日历拉取窗口内日程：
   - `GET /me/calendars/{calendarId}/calendarView?startDateTime={from_iso}&endDateTime={to_iso}&$top=200&$select=id,iCalUId,subject,start,end,isAllDay,isCancelled,showAs,location,bodyPreview,webLink,onlineMeeting,onlineMeetingUrl,responseStatus`
   - 请求头带 `Prefer: outlook.timezone="UTC"`，所有时间戳统一按 UTC 解析为毫秒时间戳（全天日程按日期边界转本地 00:00，与 `ics.rs` 行为一致）；
   - 跟随 `@odata.nextLink` 分页，单子日历上限 1000 条；
   - 过滤 `isCancelled == true`。
3. 映射到现有 `CalendarEvent`：
   - `uid`：优先取 `iCalUId`（跨来源标准 RFC 5545 UID），缺省时回退 `graph:{id}`；
   - `title`：`subject`；
   - `start_ms` / `end_ms` / `all_day`：由 `start` / `end` / `isAllDay` 转换；
   - `location`：`location.displayName`；
   - `meeting_link`：优先取 `onlineMeeting.joinUrl` 或 `onlineMeetingUrl`（校验 `https://`），为空时回退调用现有 `meeting_link::extract` 扫描 `location` 与 `bodyPreview`（支持 Teams、Zoom、飞书、腾讯会议、Webex、Google Meet 等）；
   - `calendar`：所属子日历的 `name`（多账号若出现同名如「Calendar / 日历」，可按是否与已有来源重名决定是否附带来源名后缀或沿用当前子日历名）；
   - `declined`：`responseStatus.response == "declined"`；
   - `free`：`showAs == "free"`。

### 5.3 与 C215（重复合并 & 子日历隐藏）的兼容性

- **多来源重复合并（`src/desktop/ui/features/calendar/dedup.ts`）**：
  - 当用户同时接入了「飞书 CalDAV」和「Microsoft Graph Outlook」，同一场会议分别来自两个来源时，前端 `prepareCalendarEvents` 会按标准化标题、起止时间、是否全天及地点规则自动合并为一条，并在日历页展示双色圆点与 `飞书 · 工作` 来源标签，保留 Teams / 飞书会议链接，会前倒计时与强提醒横幅只出一次。
  - 若同一会议既通过 ICS 订阅又通过 Graph 接入，因为 `uid` 均保留 `iCalUId`，甚至在 Rust `sync.rs` 的 `(uid, start_ms)` 去重阶段就能直接去重。
- **隐藏某个子日历（`hiddenCalendars`）**：
  - `CalendarSource.calendars` 填充了 Graph 发现的全部子日历（如「日历」「生日」「中国节假日」「项目共享日历」），设置页的 `SubCalendarList.tsx` **无需任何新控件**即可直接展开，逐个切换隐藏、自定义颜色以及是否参与会前倒计时（`noCountdownCalendars`）。
  - 隐藏后日程自动从今天/明天、7 天议程、周视图、月历圆点、会前倒计时/横幅与托盘卡片中移除。

---

## 6. 计划新增的模块与命令（待批准后实施）

- Rust（均保持单文件 < 800 行，无 `unsafe`）：
  - `src/desktop/tauri/crates/fuyu-kernel/src/calendar/graph_auth.rs`：PKCE 生成、本地 loopback 回调服务、token 交换与刷新、取消控制；
  - `src/desktop/tauri/crates/fuyu-kernel/src/calendar/graph.rs`：`/me`、`/me/calendars`、`calendarView` 拉取与 `CalendarEvent` 映射（含纯函数解析单测，mock JSON 无需联网）；
  - `src/desktop/tauri/src/calendar/mod.rs` 新增命令（登记进 `tauri_commands!`）：
    - `start_graph_calendar_auth`（可选传 `source_id` 用于过期后重新授权）
    - `cancel_graph_calendar_auth`
    - `graph_calendar_configured`（返回是否已配置有效 `client_id`，布尔值，不暴露敏感信息）
  - `src/desktop/tauri/crates/fuyu-base/src/user_error_codes.json` 新增 `calendar.graphNotConfigured`、`calendar.graphAuthCancelled`、`calendar.graphAuthTimeout`、`calendar.graphReauth`、`calendar.graphConsentRequired`。
- 前端：
  - `src/desktop/ui/features/calendar/api.ts` 封装上述 3 个命令，拓展 `CalendarSourceKind = "ics" | "caldav" | "microsoftGraph"`；
  - `src/desktop/ui/features/calendar/CalendarSourcesSection.tsx`：选「Outlook」时提供两个切换方式——「Microsoft 账号登录（推荐）」与「ICS 订阅链接（兼容旧用法）」；遇到 `calendar.graphReauth` 时在来源行内提供「重新登录」按钮。

---

## 7. 需要用户本人完成的步骤（Azure / Microsoft Entra 应用注册）

1. 使用你的 Microsoft 账号登录 [Microsoft Entra 管理中心](https://entra.microsoft.com/)（或 Azure Portal →「Microsoft Entra ID」）。
2. 进入 **应用注册（App registrations） → 新注册（New registration）**：
   - **名称**：例如 `Fuyu Calendar`（用户在微软授权同意页上看到的名称）。
   - **受支持的账户类型**：选择 **「任何组织目录中的账户（任何 Microsoft Entra ID 租户 - 多租户）和个人 Microsoft 账户（例如 Skype、Xbox）」**（对应 `/common` 端点）。
   - **重定向 URI（可选）**：平台选 **「公共客户端/本机（移动和桌面）」**，URI 填 `http://localhost`（Microsoft Entra 对 `http://localhost` 自动放行 `http://127.0.0.1:<任意端口>/callback` 与 `http://localhost:<任意端口>/callback`）。
3. 创建后，在 **概述（Overview）** 页复制 **应用程序（客户端）ID（Application (client) ID）**。
   - **不要创建客户端密码（Client Secret）**：桌面端是公共客户端，不能也不需要内置密钥。
4. 进入 **身份验证（Authentication）**：
   - 确认已勾选移动和桌面平台下的 `http://localhost`；
   - 如果决定同时支持设备码兜底，将高级设置中的 **「允许公共客户端流（Allow public client flows）」** 设为 **是（Yes）** 并保存。
5. 进入 **API 权限（API permissions） → 添加权限 → Microsoft Graph → 委托的权限（Delegated permissions）**：
   - 勾选 `Calendars.Read`、`User.Read`、`offline_access` 并点击添加。
6. （可选）进入 **品牌和属性（Branding & properties）**：上传浮屿水母图标、填写官网与隐私政策链接，提升授权页可信度。
7. 将获取到的公开 `Client ID` 提供给开发会话（可作为公开常量编入客户端或通过构建环境变量 `FUYU_MS_GRAPH_CLIENT_ID` 注入）。

---

## 8. 需要用户确认的决策问题（附推荐）

| # | 问题 | 可选方案 | 推荐 |
|---|---|---|---|
| 1 | OAuth 主流程选哪一种？ | A. Authorization Code + PKCE（本机回环）；B. Device Code（设备码）；C. PKCE 为主，设备码作为折叠备选 | **推荐 A（优先实现 PKCE）**，若企业受限用户有反馈再按 C 补设备码。PKCE 一键跳转体验最好，且兼容企业 Conditional Access / Passkey。 |
| 2 | `Client ID` 怎么配置？ | A. 维护者注册一个官方公共 Client ID 编入发行版；B. 只让用户自己填 Client ID；C. 内置官方 Client ID，高级选项允许企业用户覆盖自建应用的 Client ID | **推荐 C**（正式版开箱即用，同时照顾禁止第三方多租户应用的企业用户，可填公司内审通过的自建应用 ID）。 |
| 3 | 新建 Outlook 来源时，是否保留现有「ICS 订阅链接」入口？ | A. 保留，作为 Outlook 下的「订阅链接」切换项；B. 彻底替换成 Graph 登录 | **推荐 A**：既不破坏已用 ICS 的老用户，也让企业禁用 OAuth 第三方应用时仍有退路。 |
| 4 | 同账号多子日历时，首次添加默认全同步还是让用户勾选？ | A. 首次自动发现全部子日历并同步（与现有 CalDAV 飞书/钉钉一致），用户可在设置页展开用眼睛按钮隐藏不需要的（C215）；B. 添加流程里多一步弹窗勾选 | **推荐 A**：零额外步骤，完全复用现有 `SubCalendarList` 与 `hiddenCalendars` 交互。 |
| 5 | 删除 Graph 日历来源时，是否只清本机凭据？ | A. 只删除本机 `calendar-sources.json` 记录与凭据管理器中的令牌（提示用户如需彻底撤销可到 Microsoft 账户权限页移除）；B. 尝试打开浏览器跳微软撤销页 | **推荐 A**：Microsoft Graph 没有无交互单令牌撤销端点，清本地凭据即停止一切访问，不打扰用户。 |
