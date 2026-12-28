# 读 WorkBuddy 的可用积分

> 日期：2026-12-23。问题：群友说用过的同类产品能显示 WorkBuddy 的可用积分，浮屿写「读不到余额」，能不能也显示（#2460，承接 #853、#2442）。范围：GitHub 代码搜索 `get-user-resource-summary`、`billing/meter/get-user-resource`、`wbipc`、`workbuddy://settings`，读了 CodexBar、cc-switch、TokenTracker、Pulse、Pulse-Windows、token-monitor、Antumi、ClaudeBar 的公开源码和文档；WorkBuddy 开放平台文档、国内版和国际版的协议原文。只看公开资料：没有登录任何账号，没有调用登录后的接口，没有读令牌。调研用的 Windows 电脑没装 WorkBuddy，**本文所有「能读到」都是别人的实测，浮屿自己没有验证过**。相关任务：B75、B129。

## 结论

> **2026-12-23 已定：乙也做，默认开（B132）。** 用户知道官方没有开放这个接口、条款上有风险。和下面的「乙」只有默认值不同；因为默认开，设置里的说明、悬停说明和 `docs/privacy.md` 都写明读什么、什么时候读、怎么关。真机核对还没做，见「动手前要在真机上确认的」；第 1、2 条数字对不上就不发乙。

- **能接，而且不用碰 WorkBuddy 的登录令牌。** 以前没接，是因为只知道一条路：拿到令牌再调联网接口，而令牌从 5.6 起被 WorkBuddy 加密。现在知道还有第二条：WorkBuddy 桌面端运行时开着一条本机通道（社区叫 WBIPC），别的程序把请求交给它，它用自己的登录去查，只把结果交回来。cc-switch、TokenTracker、Pulse 都走这条，Windows 上有用户确认读到了正确的数。
- **官方没有开放余额接口。** 开放平台的权限里没有读积分的一项；WBIPC 和积分接口都没有公开文档，随时可能变。
- **条款上有风险，要用户知情。** 国内版协议（2026-12-17 生效）写着，未经书面许可不得「使用自动化或程序化方法从本软件及服务中提取数据」，违反的可以限制功能直至封号。只读自己的余额是否算在内，协议没有明说；没查到有人因为只查余额被处罚，但查不到不等于没有。
- **推荐：两件都做，分两步。**
  1. 先做「去哪看」：加一个「查看积分」按钮，打开 WorkBuddy 官方的用量页。没有条款风险，国内版、国际版都能用。
  2. 再做「显示可用积分」：只支持国内版，只走 WBIPC，**默认关**，用户在设置里看过说明后自己打开；没打开、WorkBuddy 没运行、读失败时，回到现在的「已用积分」加「查看积分」按钮。
- **不做的**：解密令牌、从 WorkBuddy 进程内存取密钥、导入浏览器 Cookie、让用户粘贴令牌、在浮屿里登录 WorkBuddy、自动签到和领积分。
- **要用户定的一个问题**：接不接受「默认关、自己打开」地接这个没有官方文档、条款上有风险的本机通道？不接受就只做第 1 步。

## 以前为什么没接

- B25、B75（2026-11-25）：余额只有联网接口，要 `Authorization: Bearer <令牌>`；令牌被加密，浮屿不破解别家刻意加密的凭据；磁盘上也没有余额缓存。见 [agent-harnesses.md](agent-harnesses.md) 的「套餐与剩余额度」。
- B129（2026-12-22）：只改文案，写明是「已用积分」和「读不到余额」。
- 这两个结论里「令牌不能碰」仍然成立。漏掉的是 WBIPC：当时只搜了磁盘上的余额和联网接口。

## 同类产品怎么读

| 做法 | 谁在用 | 用什么身份 | 问题 |
|---|---|---|---|
| **A. 本机通道 WBIPC** | cc-switch、TokenTracker；Pulse 和 Pulse-Windows 优先用它 | WorkBuddy 自己的登录，外部程序拿不到令牌 | WorkBuddy 要开着并已登录；没有官方文档 |
| B. 网页 Cookie | CodexBar；Pulse 在应用没开时用 | 浏览器里 `www.workbuddy.cn` 的登录 | 要读浏览器 Cookie 或让用户粘贴；Cookie 和浏览器的 User-Agent 绑定，换了就 401；Pulse 记录一两天就过期 |
| C. 在自己的程序里登录 | token-monitor、Antumi | 走 WorkBuddy 的登录页拿一份自己的令牌，自己续期 | 要保存能代表账号的令牌；请求以官方客户端的身份发出，Antumi 在文档里写明可能违反条款、有封号风险 |
| D. 解密桌面端的令牌 | 个别签到脚本 | 从 WorkBuddy 进程内存里找密钥 | 绕过保护措施，协议明确禁止，不考虑 |

CodexBar、token-monitor 也明确写了不读、不解密桌面端的加密令牌。

### WBIPC 是什么

下面的内容来自 cc-switch、TokenTracker、Pulse 的源码和文档，三家互相吻合：

- WorkBuddy 启动时写 `~/.workbuddy/wbipc/endpoint.json`，里面是 `endpoint`（Windows 是命名管道 `\\.\pipe\wbipc-<id>`，macOS 是 Unix socket）和 `ticket`（这次运行的握手密钥）。国际版在 `~/.workbuddy-ai/wbipc/`。
- cc-switch 的说明是：它本来给 WorkBuddy 自带的技能脚本用，应用里带着对应的 Python 包 `workbuddy_ipc`。所以它是 WorkBuddy 有意开的口子，但只看得出是给自家技能用的，**没有找到官方允许外部程序使用的说法**。
- 双方先用 `ticket` 做 HMAC-SHA256 互相证明，`ticket` 本身不发送；之后请求 `wb.request` 的 `http.fetch`，给出路径和正文，WorkBuddy 附上登录信息去访问自己的后端，返回状态码和正文。
- `ticket` 不是账号令牌，重启就换，但它能让 WorkBuddy 以用户身份发**任意**后端请求，不止查余额。所以浮屿必须把允许的路径写死。

### 查哪几个接口

| 接口（都是 `POST`） | 给什么 |
|---|---|
| `/billing/meter/get-user-resource-summary`，正文 `{}` | 各积分包的总量和剩余、套餐名，以及分组：套餐基础、套餐赠送、购买、平台奖励 |
| `/billing/meter/get-user-resource-paid-packages`、`…-free-packages` | 每个包的到期时间。第一版不需要 |
| `/v2/billing/meter/get-enterprise-user-usage` | 企业账号的限额和已用；企业账号查上面的汇总会得到空结果（cc-switch #9694） |

- 可用积分是把 `Packages[]` 里各包的 `CycleRemainCapacity` 相加。平台奖励已经包含在内，不能再加一遍。
- 反馈里的「套餐基础 500 + 平台奖励 2,894.28 = 3,394.28」和这个结构对得上。
- **没核实**：Buddy One 的共享积分是否完整出现在汇总里。

### 官方态度、频率和条款

- **开放平台**：列出的权限是读昵称头像、校验手机号、兑换积分、云端任务、本地助理，共 7 项，没有读余额。`user.credit.exchange` 只能用兑换码发积分。换令牌要 `client_secret`，应用要审核。
- **频率**：没有找到积分接口的限制。开放平台只写了收到 429 时按 1、2、4 秒退避重试。cc-switch 的做法是 5 分钟内用缓存。
- **国内版协议**（更新和生效日期 2026-12-17）：
  - 9.2（2）：未经书面许可，不得「使用自动化或程序化方法从本软件及服务中提取数据」。字面上最接近我们要做的事。
  - 9.2（9）：不得用「非官方插件、自动化脚本」等方式，「以绕开、突破或规避」鉴权、频率限制等保护措施「为目的」，「复用客户端会话凭证」。WBIPC 不绕过鉴权，但确实借用了客户端的登录。
  - 9.4.1：处理办法从警告、限制功能到封禁、注销账号。
  - 导言把「通过您授权、配置、接入的第三方软件」调用也算作「使用」，说明协议预想过第三方软件，但这不等于许可。
- **国际版更严**：使用政策第 4 条不许未经书面许可开发和它互通的插件或外部组件。所以国际版只给按钮，不读余额。

以上是对条款的阅读，不是法律意见。

## 本机检查

2026-12-23 在一台 Windows 11 电脑上看过：没有 `~/.workbuddy`、`~/.workbuddy-ai`，没有安装记录、没有注册 `workbuddy://`，也没有运行中的进程。所以没法核对新版的本地文件。

公开资料里也没有发现不用握手就能读到余额的文件或命令：`workbuddy.db` 的 `session_usage` 只记已用的积分，`account-snapshot.json` 只有套餐名。

## 方案比较

| | 甲：只加「查看积分」按钮 | 乙：甲 + 可选显示可用积分（推荐） |
|---|---|---|
| 用户得到什么 | 点一下就到官方页面看 | 岛上直接看到「3,394 可用积分」 |
| 要的授权 | 无 | 在设置里打开开关；不用填密钥，不用再登录 |
| 条款风险 | 无 | 有，由打开的用户承担，打开前写明 |
| 隐私 | 浮屿不多读任何东西 | 多读一份余额；不读令牌 |
| 维护 | 几乎没有 | WorkBuddy 改协议就会失效，要跟着修 |
| 能满足这条反馈吗 | 不能，用户要的就是在岛上看 | 能 |

### 甲：查看积分按钮

- 国内版打开 `https://www.workbuddy.cn/profile/plans-usage`。CodexBar 的文档写明这是官方的「套餐与用量」页。浏览器没登录时要先登录。
- 国际版打开 `https://www.workbuddy.ai/profile/plans-usage`。两个网站对不存在的地址也返回 200，光看状态码判断不了；依据是两个官网自己的公开脚本（2026-12-23 读取）：买完套餐都跳到本站的 `/profile/plans-usage`，国际版的路由表里也有 `/plans-usage`。登录后的页面没有看过。
- 直接打开应用内的积分页：只找到 `workbuddy://settings`（Linux 打包文件里的设置入口）和 `workbuddy://settings/appearance`，没找到积分页的链接。真机上能用再换过去。
- 文案不改，「读不到余额」旁边放「查看积分」按钮，中英文都有。
- **B130 已做**：Agent 页各布局、用量总览和 Agent 页的悬停卡片都有；浏览器打不开时按钮改成复制网址。收起条用量环的悬停卡片画在岛外、鼠标点不到，仍只有文字。

### 乙：可选显示可用积分

**开关和说明**

- 放在设置里用量环的那一组，挨着现有的「Claude Code：直接向 Anthropic 查询」，同样默认关。
- 开关说明建议写：「打开后，浮屿通过本机正在运行的 WorkBuddy 查询可用积分。不读取你的登录令牌。这不是 WorkBuddy 公开的接口，可能随它更新失效，也可能不符合它的用户协议，请自行决定是否打开。」

**密钥放哪**

- 没有要保存的密钥，不用凭据管理器。GLM、Kimi 那种「用户填 Key、存进凭据管理器」的做法这里用不上。
- `ticket` 每次查询时现读，用完就丢，只在 Rust 内存里，不进日志、不给前端、不落盘。

**怎么查**

- 路径写死为汇总和企业用量两个，前端不能传路径，不提供通用的转发命令。
- 先验证对方的证明，再发自己的。连接前检查 `endpoint` 是本机管道或当前用户的 socket；Windows 上再确认管道另一端的进程属于当前用户。
- 用量面板打开时才查，成功后 5 分钟内用缓存，手动刷新至少隔 60 秒，失败后翻倍退避到 1 小时。一次查询最长 15 秒。
- 手机桥每 60 秒会读一次用量，要走同一份缓存，不能因此多查。余额会随现有用量数据一起显示在已配对的手机上，开关说明或手机文档里要提到。
- 余额只留在内存，不落盘（**B133 已改**，2026-12-27 用户定：积分数和时间在本机存一份，重启后先显示）。返回结果只取积分数和套餐名，账号、订单编号直接丢掉。
- 不按进程名判断 WorkBuddy 是否在运行，直接看能不能连上：Windows 版从 5.12.1 起主进程改名为 `WorkBuddy-app.exe`，cc-switch 因此误判过「没在运行」。**B133 补充**：连不上之后再看一次进程，只用来区分「没开」和「开着但没连上」。

**怎么显示**

- 选「剩余」：主数字是可用积分，下面写「基础 500 · 奖励 2,894」。选「已用」：和现在一样。
- 总量大于 0 时可以画圆环。各个包到期时间不同，不显示统一的重置倒计时。

| 情况 | 显示 |
|---|---|
| 没打开开关 | 已用积分 + 「查看积分」 |
| WorkBuddy 没运行 | 有上次结果就显示并写明时间；没有就写「打开 WorkBuddy 后可显示」 |
| 没登录或登录过期 | 「请先在 WorkBuddy 里登录」 |
| Windows 拒绝访问（错误 5） | 「WorkBuddy 正以管理员身份运行，浮屿连不上」。cc-switch #9870 就是这个原因 |
| 被限流 | 保留上次结果，停一段时间再查 |
| 格式认不出、协议版本变了 | 「WorkBuddy 更新后暂时读不到」，不显示 0 |
| 企业账号不限额 | 「不限额」，不画圆环 |

读不到时一律不写成 0，免得用户以为用完了。

### 动手前要在真机上确认的

需要一台装了 WorkBuddy 国内版并已登录的电脑，由账号本人同意后操作：

1. Windows 和 macOS 各读一次，和 WorkBuddy 积分页的数字对上。
2. 加入 Buddy One 的账号，共享积分有没有算进去。
3. 退出 WorkBuddy、退出登录、以管理员身份运行，三种情况的提示对不对。
4. 两个网页地址和 `workbuddy://settings` 点开是什么。
5. 连接时 WorkBuddy 会不会弹确认，或在界面上留下痕迹。

第 1、2 条对不上就停在甲，不发乙。

## 顺带发现

`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/workbuddy.rs` 的 `EXES` 只有 `WorkBuddy.exe`、`WorkBuddyAI.exe`、`WorkBuddy AI.exe`，没有 5.12.1 起的 `WorkBuddy-app.exe`。新版 Windows 上「会话是否已退出」可能判断错。只看了代码和 cc-switch 的反馈，没有在真机上复现。**B130 已改**：`WorkBuddy-app.exe`、`WorkBuddyAI-app.exe` 都认，找窗口、来源名称和「在不在运行」用同一组名字。

同一文件里 macOS 国内版的应用标识写的是 `com.tencent.workbuddy` 和 `com.workbuddy.workbuddy`，而 [OpenGUI 的实测记录](https://github.com/Core-Mate/OpenGUI/blob/main/workbuddy-plugin/docs/mcp-config-reload-verification.zh-CN.md)（2026-10-09，5.7.6）是 `com.tencent.workbuddy.mac`。Homebrew 的 [workbuddy-cn](https://github.com/Homebrew/homebrew-cask/blob/main/Casks/w/workbuddy-cn.rb) 和 cc-switch 也是这个，B130 已加上，旧的两个留着。

## 来源

都在 2026-12-23 读取。

- cc-switch（MIT）：[quota.rs](https://github.com/farion1231/cc-switch/blob/main/src-tauri/src/services/workbuddy_account/quota.rs)（最后改动 2026-11-25），[#9870](https://github.com/farion1231/cc-switch/issues/9870)（Windows 权限不一致、修好后读到 411 积分、5.12.1 改进程名），[#9694](https://github.com/farion1231/cc-switch/issues/9694)（企业账号）
- TokenTracker（MIT）：[workbuddy-limits.md](https://github.com/xiufengsun/TokenTracker/blob/main/docs/workbuddy-limits.md)（写明国内版 5.8.3 用真实账号验证过，国际版没有），[workbuddy-ipc.js](https://github.com/xiufengsun/TokenTracker/blob/main/src/lib/workbuddy-ipc.js)（2026-10-24）
- CodexBar（MIT）：[workbuddy.md](https://github.com/steipete/CodexBar/blob/main/docs/workbuddy.md)（2026-12-22）
- Pulse（Apache-2.0）：[workbuddy.md](https://github.com/qunqin24/Pulse/blob/main/Docs/providers/workbuddy.md)（2026-12-04）；Pulse-Windows（Apache-2.0）：[workbuddy_desktop.rs](https://github.com/FHfanshu/Pulse-Windows/blob/main/crates/pulse-core/src/providers/workbuddy_desktop.rs)（2026-12-19）
- token-monitor（MIT）：[workbuddy.md](https://github.com/Javis603/token-monitor/blob/main/docs/providers/workbuddy.md)（2026-12-19），[#974](https://github.com/Javis603/token-monitor/issues/974)（令牌加密）
- Antumi（AGPL-3.0，只看文档，不能抄代码）：[WORKBUDDY.md](https://github.com/flyhero/antumi/blob/main/docs/WORKBUDDY.md)
- gaoren-workbuddy-checkin（MIT）：[api-notes.md](https://github.com/gaoren7716-lab/gaoren-workbuddy-checkin/blob/main/references/api-notes.md)（5.7.6 上的 WBIPC 记录，以及做法 D）
- WorkBuddy 开放平台：[Open API](https://open.workbuddy.cn/docs/openapi)、[第三方应用](https://open.workbuddy.cn/docs/third-party-app)
- 国内版：[腾讯云 WorkBuddy 软件许可及服务协议](https://rule.tencent.com/rule/202603180001)、[个人版订阅服务协议](https://rule.tencent.com/rule/202606290002)（都是 2026-12-17 生效）
- 国际版：[Service Agreement](https://www.workbuddy.ai/document/term)（2026-08，只读到约前三分之一的原文）、[Acceptable Use Policy](https://www.workbuddy.ai/document/acceptable-use-policy)（2026-06）
