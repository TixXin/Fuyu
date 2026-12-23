---
status: active
last_reviewed: 2026-12-23
---

# 行为清单：手机远控

- 范围：官方插件 `plugins/v3/official/mobile-bridge/`（版本 0.39.5）、它和手机共用的协议包 `packages/mobile-client/`，以及主程序里只给它用的部分（手机功能授权、手机新建会话授权、审批放行里给手机的那几道）。手机 App（`src/mobile/`）只写它和电脑之间的约定。
- 依据是 `0c13725cb` 的代码，只写现状。没跑过任何东西；「推出来的」是照代码读出的结果，「没核实」是代码和提交里看不出来的。
- 路径缩写：`M/` = `plugins/v3/official/mobile-bridge/src/`，`C/` = `packages/mobile-client/src/`，`K/` = `src/desktop/tauri/crates/fuyu-kernel/src/`，`T/` = `src/desktop/tauri/src/`，`W/` = `src/desktop/ui/windows/settings/`。
- 编号：G 是现状规则，M 是修过、必须保住的规则。
- 锁屏提醒见 [agents-and-messages.md](../agents-and-messages.md)「AI 代理：手机推送」，这里不重复。新版的分法见 [features/agents.md](../features/agents.md)「手机远控」。

## 1. 安全：密钥和存什么

| 编号 | 东西 | 放哪、什么样 | 代码 |
|---|---|---|---|
| G1 | 电脑身份密钥（P-256） | 系统凭据库里的插件密钥 `identity`（JSON：公钥加私钥 JWK）。第一次启动时生成 | `M/store.ts:177-189` |
| G2 | 自建中转的访问码 | 凭据库 `relayAccessCode`。去首尾空格、最长 256 字；清空就删掉。设置页只知道「有没有」 | `M/host.ts:243-252` |
| G3 | 中转房间密钥 | 凭据库 `relayRooms`：当前房间和正在退役的旧房间。房间号由密钥推出 | `M/roomState.ts:4,26-34` |
| G4 | 已配对手机 | 插件数据目录 `devices.json`：电脑编号、旧房间号、设备列表（编号、公钥、名字、配对时间、最后在线、改名记录、推送登记）。不放任何私钥。最多 16 台 | `M/store.ts:141-175` |
| G5 | 设置 | 插件数据目录 `config.json`，带 `configVersion`。里面没有密钥 | `M/store.ts:56-66` |

## 2. 安全：配对

两条路：扫二维码；同一局域网不扫码（要对 6 位数字）。

### 2.1 扫码

| 编号 | 规则 | 代码 |
|---|---|---|
| G6 | 二维码是 `fuyu-pair:1:` 开头的一段编码，内容：电脑编号、公钥、名字、局域网和 Tailscale 地址、中转地址和房间（自建的带访问码）、一次性令牌、过期时间、唤醒信息 | `C/pairing.mjs:4-9,35-51`、`M/runtime.ts:280-295` |
| G7 | 令牌 24 字节随机，5 分钟有效，只能用一次；同时最多留 4 个，多了丢最早的 | `C/pairing.mjs:5`、`C/gateway.mjs:35-41,88-97` |
| G8 | 取消配对、重新开始配对、到时间，都作废令牌 | `M/host.ts:146-165,253-273` |
| G9 | 局域网、Tailscale、中转一个地址都没有时不出码（`NO_ADDRESS`） | `M/runtime.ts:280-284` |
| G10 | 开了中转时，出码前先单开一个临时房间给这次配对 | `M/runtime.ts:285-286` |
| G11 | 已有 16 台时新手机配对被拒（`too-many-devices`）；已配过的同一台重新扫码不占名额，原记录改写、配对时间刷新 | `C/gateway.mjs:199-204,170-189` |

### 2.2 不扫码配对

| 编号 | 规则 | 代码 |
|---|---|---|
| G12 | 默认关。只有「局域网」和「可被发现」都开着才接受，且只在直连上接受，中转上一律拒（`pair-closed`） | `M/runtime.ts:190-191`、`C/pairRequest.mjs:102-103` |
| G13 | 先承诺后揭示：双方各出 32 字节随机数，先交哈希、再交原文，6 位数字由两个公钥和两个随机数算出；两边对不上原文就拒 | `C/pairSas.mjs`、`C/pairRequest.mjs:186-212` |
| G14 | 电脑上要在灵动岛（或系统通知按钮）点「允许」，手机上也要点确认，两边都确认了才进名单。按钮带着这次的数字，旧提示点了不算 | `M/pairPrompt.ts:55-67,105-110`、`C/pairRequest.mjs:228-250` |
| G15 | 时限：手机 15 秒内要揭示随机数；之后电脑端 60 秒没点就当拒绝，整个过程最多 2 分钟 | `M/pairPrompt.ts:6,118`、`C/pairRequest.mjs:7-8` |
| G16 | 同一时间只处理一台（`busy`）；出数字每分钟最多 5 次、每小时最多 20 次 | `C/pairRequest.mjs:9-12,32-37,109-110` |
| G17 | 被拒、超时、对不上的来源要冷却：第 1、2、3 次起分别 15 秒、5 分钟、15 分钟；按 IP 和设备编号分别记，30 分钟不犯清零。手机主动取消不记 | `C/pairRequest.mjs:5,13-14,39-90,150-155` |
| G18 | 只认配对协议 2；旧手机 App 发来旧请求回 `upgrade-required`，电脑提示手机要更新 | `C/pairRequest.mjs:92-104`、`M/pairPrompt.ts:135-139` |

## 3. 安全：连上以后认人

| 编号 | 规则 | 代码 |
|---|---|---|
| G19 | 每次连接都重新握手：三组 ECDH（临时对临时、临时对电脑长期、手机长期对电脑临时）加双方随机数推出两把 AES-256-GCM 密钥，一个方向一把 | `C/handshake.mjs:117-150`、`C/crypto.mjs:80-84` |
| G20 | 握手时间和电脑差超过 10 分钟拒（手机钟不准就连不上）；握手随机数记 20 分钟，重放拒 | `C/handshake.mjs:6,110`、`C/gateway.mjs:68-75,193-197` |
| G21 | 不带令牌的连接只认名单里「编号对、公钥也对」的手机，否则 `not-paired` | `C/gateway.mjs:207` |
| G22 | 之后每一帧带递增序号，序号当作加密随机数；不比上一帧新就丢（防重放、乱序） | `C/channel.mjs:15-25,79-88` |
| G23 | 收到请求时再核一遍：这台手机还在名单里、公钥没换，否则断开 | `C/gateway.mjs:238-243,331-333` |
| G24 | 电脑指纹是公钥 SHA-256 前 10 字节，4 位一组，设置页显示 | `C/crypto.mjs:74-78` |

## 4. 安全：名单、断开、撤销

| 编号 | 规则 | 代码 |
|---|---|---|
| G25 | 电脑上撤销一台：从名单删掉、断开它的直连（4403 `revoked`）、清掉推送登记、取消它的新建会话资格、停掉它开的会话、换中转房间 | `M/runtime.ts:300-308`、`C/gateway.mjs:107-117`、`T/agent_status/control.rs` 的 `forgetMobileDevice` |
| G26 | 手机上解除配对（`device.unpair`）：回完应答才删，之后同样换房间。只能删自己 | `M/unpairHandler.ts`、`C/gateway.mjs:119-125` |
| G27 | 手机远控没在运行时撤销：直接改 `devices.json`，同样取消新建会话资格、换房间 | `M/host.ts:279-290` |
| G28 | 换房间：还留着的手机在旧房间里收到新房间号，各自用新房间连上一次才算换完；旧房间最多留 30 天、最多 16 个。新房间密钥存不下来就继续用旧的并提示 | `M/roomState.ts:5-6,59-63,218-250` |
| G29 | 手机改了名，设置页和授权记录带着原来的名字 | `C/gateway.mjs:208-215`、`M/surfaces.ts` 的 `deviceIdentity` |
| G30 | 同一编号换了公钥或重新配对，视为换了人：旧的新建会话资格作废 | `M/newSession.ts:51-76`、`K/plugin_kernel/mobile_new_session_grants.rs:257-277` |
| G31 | 手机全断开后：停止订阅对话、停止盯功能面板、释放防休眠、不再替审批「占座」 | `M/runtime.ts:193-209,320-335` |

名单读不出或损坏：

| 编号 | 规则 | 代码 |
|---|---|---|
| G32 | 读不出时隔 0.3、0.7、1.5 秒再试；还不行就不启动、不覆盖原文件。之后每 15 秒再试，读到了自动恢复 | `M/bookKeeper.ts:7,35-66` |
| G33 | 文件内容坏了：改名为 `devices.json.damaged-<时间>` 留着 | `M/bookKeeper.ts:68-77` |
| G34 | 这两种情况下，局域网开着时仍占住端口，对手机一律回 `records-unreadable`，不让它误以为自己被解除 | `M/bookKeeper.ts:80-91`、`M/host.ts:166-171` |

## 5. 安全：权限分几档

手机能做什么由三套授权各管各的，都只能在设置窗口里放宽（主窗口只能收回）。

### 5.1 审批（主程序 `approvals/v1`）

| 编号 | 档位 | 手机能做 | 代码 |
|---|---|---|---|
| G35 | 没授权 | 看得到待审批（声明了 `approvals:read`），不能决定 | `M/approvalScope.ts:135-137` |
| G36 | 只能拒绝 | 拒绝 | `K/agent_approval/grants.rs:19-40` |
| G37 | 允许和拒绝 | 再加单次允许、回答提问 | 同上 |
| G38 | 本会话允许 | 再加「本会话一直允许」（范围由电脑给，手机只能原样挑） | 同上、`M/approvalScope.ts:5,31-60,138-150` |

- G39：装手机远控时的授权弹窗里，审批默认勾的是最高档「本会话允许」，可以去掉（弹窗带风险提示）。别的插件要审批权得去详情页自己选，默认「只能拒绝」。设置里的批量「全部允许」不含审批。`W/pluginGrantNeeds.ts:25-27,67-94`、`W/PluginGrantPrompt.tsx:28-30,69-72`、`W/PluginApprovalGrantGroup.tsx:22,61-66`。
- G40：改审批授权只能在设置窗口；`K/agent_approval/grants.rs:222-231`。写授权文件失败时，收紧照样生效、放宽不生效（同上 `:130-152`）。
- G41：插件替人做决定限每 10 秒 5 次（按插件，不按手机）；最近 50 条记在内存里。`K/agent_approval/grants.rs:14-17,161-200`。

### 5.2 功能面板（剪贴板、媒体、系统、计时器、文件中转、动作、日程、桌面视图、别的插件的面板）

三档：看（`read`）、改（`write`）、控制（`control`）。

| 编号 | 面板 | 默认给 | 各方法要的档 |
|---|---|---|---|
| G42 | 剪贴板 | 看、改、控制 | 看历史和图片=看；发到电脑剪贴板、收藏、删除=改；**粘到光标处=控制** |
| G43 | 正在播放 | 看、改 | 看=看；播放、切歌、拖进度=改 |
| G44 | 声音与屏幕 | 看、控制 | 看=看；音量、亮度、静音、换输出、防休眠=控制 |
| G45 | 计时器 | 看、改 | 列表=看；开、暂停、加时、删、关铃=改 |
| G46 | 文件中转 | 看、改 | 列表和取文件=看；传上去=改 |
| G47 | 动作 | 看、控制 | 列表=看；运行=控制（只列不用输入、不缺密钥、没停用的） |
| G48 | 日程 | 看 | 只读 |
| G49 | 桌面视图 | 看、控制 | 所有方法都要控制 |
| G50 | 别的插件的面板 | 不给 | 一个面板一档，由插件声明 |

代码：默认值 `K/plugin_kernel/mobile_surface_grants.rs:16-46,137-150`；各方法档位在 `M/clipboardSurface.ts:136-205`、`M/mediaSurface.ts:31-40`、`M/systemSurface.ts:59-66`、`M/timersSurface.ts:52-67`、`M/shelfSurface.ts:23-32`、`M/actionsSurface.ts:42-57`、`M/desktopSurface.ts:160-167`。

| 编号 | 规则 | 代码 |
|---|---|---|
| G51 | 收掉「看」连带收掉「改」和「控制」；给「改」或「控制」连带给「看」 | `K/plugin_kernel/mobile_surface_grants.rs:246-270` |
| G52 | 授权文件读不出：按旧版的较小默认算（新增的默认档一律记成没给），不覆盖原文件 | 同上 `:152-175,190-200` |
| G53 | 改和控制类操作限频（按手机加面板）：连续类每 10 秒 40 次，单次类每 10 秒 5 次；看不限 | 同上 `:11-13,285-307` |
| G54 | 改和控制类记审计（含被拒、超频、失败），内存里最近 100 条，手机也能看、能收回 | 同上 `:14,309-322`、`M/surfaces.ts:298-319` |
| G55 | 手机只能收回授权，不能给自己加 | `M/surfaces.ts:310-319` |

### 5.3 插件自己的总开关

| 编号 | 规则 | 代码 |
|---|---|---|
| G56 | 「允许远程控制电脑」（默认开）关掉后：手机不能传附件，要抢前台才能发话的会话（如 Claude 桌面版）标成不能发，发话时也不允许抢前台 | `M/handlers.ts:145-156,168-175,278,300-304` |
| G57 | 这个总开关不管功能面板和审批，它们各看各的授权（推出来的：`allowDesktopControl` 只在上面这些地方用到） | `M/handlers.ts` |
| G58 | 手机远控总开关（默认开）关掉就停掉整个服务 | `M/host.ts:192-214` |

## 6. 安全：什么情况下绝不能放行

### 6.1 审批

| 编号 | 规则 | 代码 |
|---|---|---|
| G59 | 没授权、超出档位、超频：一律拒，并记一笔 | `K/agent_approval/host.rs:366-399,434-458` |
| G60 | 只能决定「正在显示、还没人决定过」的那条；迟到的回 `not-found` 或 `already-decided` | 同上 `:400-405` |
| G61 | Cursor 的权限请求手机不能决定；非提问类不能用「回答」，提问类只收「回答」且要过答案校验 | 同上 `:406-420` |
| G62 | 「本会话允许」要求范围编号和电脑当前那条一致（`SCOPE_MISMATCH`）；范围种类只认 5 种（命令前缀、整条命令、路径、工具、自动接受修改） | `M/approvalScope.ts:5,31-60,135-150` |
| G63 | 提问类解析不出合法的问题，标成手机不能决定 | 同上 `:62-71` |
| G64 | 附言最长手机端 2000 字、电脑端 500 字，控制字符去掉 | 同上 `:127`、`K/agent_approval/host.rs:24,255-265` |
| G65 | 审批权没到「允许」档的手机，不能用 `acceptEdits` 发话或新建会话，选项里也不给 | `M/editApproval.ts`、`M/handlers.ts:278-279,300`、`M/newSession.ts:133-139,206-208` |
| G66 | 灵动岛关着时，审批只有在「岛上审批」开着、没暂停、不在游戏勿扰、且手机连着并有相应档位时才等手机；否则退回终端 | `K/agent_approval/server.rs:66-94,315-333`、`T/agent_approval/audience.rs:12-25`、`M/attendance.ts` |

### 6.2 桌面视图（看屏幕、点控件）

| 编号 | 规则 | 代码 |
|---|---|---|
| G67 | 看窗口列表、读界面结构、截图只要桌面视图面板的控制档（默认给），不另外弹授权；点控件和输入还要插件的系统级「电脑控制」权限 | `M/desktopSurface.ts:160-167`、`K/plugin_kernel/computer_control.rs:142-192`、`plugins/v3/official/mobile-bridge/README.md` |
| G68 | 浮屿自己的窗口、密码管理器（1Password、Bitwarden、KeePass 等）、钥匙串、系统设置、系统凭据和锁屏界面：不给看结构、不给截图、不给点 | `K/computer_control/guards.rs:9-32,81-95`、`T/plugin_kernel/computer_control.rs:57-64` |
| G69 | 锁屏时读界面结构和点控件一律拒。看窗口列表和截图没有锁屏检查（见旧 bug） | `T/plugin_kernel/computer_control.rs:66-84,94-96,143,198-211`、`K/plugin_kernel/computer_control.rs:142-176` |
| G70 | 急停后 30 秒内拒绝点控件和输入，电脑端记录的控件引用全部作废；看列表和截图不受急停影响 | `K/plugin_kernel/computer_control.rs:14`、`T/plugin_kernel/computer_control.rs:213-236`、`M/desktopSurface.ts:136-153,155-159` |
| G71 | 密码类控件的值不发给手机 | `M/desktopSurface.ts:22,92` |

### 6.3 剪贴板

| 编号 | 规则 | 代码 |
|---|---|---|
| G72 | 标成敏感的条目不进历史、不推送、取不到图 | `M/clipboardSurface.ts:47,53,142,211,216` |

### 6.4 手机新建会话

| 编号 | 规则 | 代码 |
|---|---|---|
| G73 | 默认关。要：总开关开、这台手机在允许名单里、名单里记的指纹和配对时间和现在的一致 | `K/plugin_kernel/mobile_new_session_grants.rs:257-277`、`K/agent_status/control/new_session.rs:352-390` |
| G74 | 只能选电脑上事先加好的文件夹（最多 20 个）。启动时重新核对：还在、没变成链接指到别处、在 Claude Code 里点过信任 | `K/plugin_kernel/mobile_new_session_paths.rs:115-190` |
| G75 | 不许加的文件夹：盘符根、包含用户主目录的、别人的主目录、浮屿数据目录、主目录下的代理和密钥配置目录（`.claude`、`.ssh` 之类）、系统目录、网络盘 | 同上 `:8-30,341-420` |
| G76 | 目前只支持 Claude Code；权限模式上限由电脑设（默认只有普通和计划） | `K/plugin_kernel/mobile_new_session_grants.rs:32,51-60` |
| G77 | 限频：两次间隔 30 秒、10 分钟 3 个、一天 20 个、同时运行 2 个；被拒的请求每分钟最多 10 次 | `K/plugin_kernel/mobile_new_session_log.rs:18-28`、`K/plugin_kernel/mobile_new_session_grants.rs:339,359,386` |
| G78 | 插件这层另限每台手机每分钟 15 次开新会话、30 次读选项和记录；请求里多一个不认识的字段就拒 | `M/newSession.ts:6-25,116-124` |
| G79 | 同一个请求编号 24 小时内重发，回上次的结果，不再开一个 | `K/agent_status/control/new_session.rs:391-398` |
| G80 | 首条消息最长 32KB、不许控制字符 | 同上 `:407-415` |

## 7. 连接

### 7.1 三条路和先后

| 编号 | 规则 | 代码 |
|---|---|---|
| G81 | 三种地址：局域网直连、Tailscale 直连、中转。设置里「局域网」默认开，中转默认关 | `M/model.ts`、`C/pairing.mjs:82-88` |
| G82 | 手机同时拨所有候选，按局域网、Tailscale、中转的优先级取：前面的直连超过 1.5 秒没通才让位；整轮最多 10 秒，握手最多等 8 秒 | `C/race.mjs:1-2,18-93`、`C/client.mjs:6` |
| G83 | 同一网络下上次连通的那条排最前；走蜂窝网时不试局域网 | `C/pairing.mjs:90-101` |
| G84 | 局域网地址只取私网 IPv4，跳过虚拟网卡（docker、veth、utun 等）；Tailscale 地址（100.64/10 段）单列，最多 2 个 | `C/node/endpoints.mjs:6,19-23,41-44` |
| G85 | 每次连上，电脑在欢迎包里把当前地址、中转房间和唤醒信息发给手机，手机合并保存 | `M/runtime.ts:181-184`、`src/mobile/src/core/link.ts:164-200` |

### 7.2 直连服务

| 编号 | 规则 | 代码 `C/node/directServer.mjs` |
|---|---|---|
| G86 | 默认端口 47821（可改 1024–65535），监听所有网卡；只认 `/ws`、不带查询参数，另有 `/healthz` | `:38-59`、`M/model.ts` |
| G87 | 最多 16 条连接（超出回 503）；单帧上限 256KB | `:8,35,53-56` |
| G88 | 连上 10 秒内要报到（`join`），报到后 10 秒内要握手成功（握手中或在等人点允许可顺延） | `:5-6,74-95` |
| G89 | 每 30 秒探活一次，没回应就断 | `:7,128-134` |
| G90 | 端口被占报 `PORT_IN_USE`，其他监听失败报 `LISTEN_FAILED`，整个服务不启动 | `M/runtime.ts:216-228` |

### 7.3 局域网发现

| 编号 | 规则 | 代码 |
|---|---|---|
| G91 | 「可被发现」默认关。开了才用 mDNS 广播 `_fuyu-remote._tcp`，内容：协议版本 1、电脑编号、名字、公钥、端口 | `C/discovery.mjs:1-2,21-23`、`M/runtime.ts:230-238` |
| G92 | 广播不出去只记一条日志，其余照常 | 同上 `:233-237` |
| G93 | 每 30 秒重新加入组播（应对换网卡）；改电脑名立即重新广播 | `C/node/announce.mjs:7,38-95` |
| G94 | 手机只接受私网 IPv4 地址，最多 4 个；版本、编号、公钥格式不对就忽略 | `C/discovery.mjs:38-44` |

### 7.4 中转

| 编号 | 规则 | 代码 |
|---|---|---|
| G95 | 三种模式：关、官方、自建。官方中转地址现在是空的（用不了）；自建地址只认 `ws`/`wss`，最长 512，不能带查询参数和账号 | `C/hostedRelay.mjs:1-18`、`M/model.ts` 的 `isRelayUrl` |
| G96 | 进房间带房间证明（由房间密钥算出）；访问码只在自建模式带 | `C/relayLink.mjs:72-80`、`M/runtime.ts:88-91,253-254` |
| G97 | 断线重连从 1 秒开始翻倍到 30 秒，进房间成功后回到 1 秒 | `C/relayLink.mjs:3-4,52-56,94-98` |
| G98 | 每 25 秒发一次心跳；对方离开房间就只丢那台手机的会话 | `C/relayLink.mjs:5,38-43,101-102` |
| G99 | 中转只转密文；中转链路不关连接（大家共用一条），撤销靠删会话加换房间 | `C/relayLink.mjs:25-31`、`C/gateway.mjs:107-117` |
| G100 | 中转上的限制比直连紧（截图 120KB、剪贴板原图 5MB、文件更小），数值在各面板里 | `M/desktopSurface.ts:7-8`、`M/clipboardSurface.ts:11-13`、`M/shelfSurface.ts` |

### 7.5 手机端怎么重连（两边的约定）

| 编号 | 规则 | 代码 `src/mobile/src/core/link.ts` |
|---|---|---|
| G101 | 连不上按 0、1、3、8、15、30 秒重试，之后一直 30 秒 | `:9` |
| G102 | 电脑回 `DENIED` 或 `NOT_PAIRED` 就不再自动重试 | `:164-200` 一带 |
| G103 | 回到前台：离开不到 20 秒先用 600 毫秒探一下旧连接，否则直接重连 | `:10-11` 与 `setActive` |
| G104 | 换到 Wi-Fi 时试着从别的路切回局域网；换到蜂窝网时丢掉局域网连接 | `setNetwork`、`moveToLan` |
| G105 | 单个请求 15 秒超时；不扫码配对的确认最多等 75 秒 | `C/rpc.mjs:1`、`C/client.mjs:7` |

### 7.6 电脑睡眠、锁屏、唤醒

| 编号 | 规则 | 代码 |
|---|---|---|
| G106 | 电脑睡着时手机连不上。插件的「手机连着时一直不让电脑休眠」默认开：有手机连着就申请防休眠，全断开或插件停止时释放 | `M/runtime.ts:94-112,331-334` |
| G107 | 没有电源权限时设置页提示「这一项还没生效」；授权一变马上重试 | `M/keepAwakeBridge.ts:19-44` |
| G108 | 主程序另有一套「代理在跑时防休眠」，默认开、范围是「手机连着时」、用电池时不开 | `K/system/keep_awake.rs:18-30,39-52`、`K/agent_approval/audience.rs` 的 `attend_report` |
| G109 | 欢迎包带最多 4 组网卡地址和广播地址；手机用它发网络唤醒包（端口 9，定向广播和全网广播都发） | `C/node/endpoints.mjs:24-39`、`C/wake.mjs:3,87-121` |
| G110 | 锁屏和解锁推给手机（`desktop.lock`）；电脑保持唤醒的状态变化推 `desktop.keepAwake` | `M/handlers.ts` 的 `onLock`、`M/keepAwakeBridge.ts:69-114` |

没找到电脑端「从睡眠醒来」的专门处理：直连靠探活断掉旧连接，中转靠连接出错后重连（推出来的）。

## 8. 看会话、点审批、遥控

### 8.1 看会话

| 编号 | 规则 | 代码 |
|---|---|---|
| G111 | 会话列表带上每条待审批的个数；看对话、工具输出、用量、斜杠命令都不另设授权（配上了就能看） | `M/handlers.ts:231-262,306`、`M/sessionCounts.ts` |
| G112 | 对话一页 1–200 条；`cursor`（往后）和 `before`（往前翻）不能同时用；旧电脑端不认 `before` 时退回普通一页 | `M/handlers.ts:242-255` |
| G113 | 实时更新只发给订阅了那条会话的手机；每台手机最多订 8 条，再多丢最早的；断开就全退订 | `M/handlers.ts:83-135,343,366` |
| G114 | 工具输出上限：直连 256KB，中转 32KB | `M/toolOutput.ts:1-7` |
| G115 | 斜杠命令最多 100 个、说明 120 字；电脑端不支持时给空列表不报错 | `M/slashCommands.ts` |

### 8.2 点审批

授权和能不能放行见第 5.1、6.1 节。

| 编号 | 规则 | 代码 |
|---|---|---|
| G116 | 新审批和关掉的审批实时推给手机，同时推一次会话变化 | `M/handlers.ts:330-338` |
| G117 | 发给手机前按这台电脑的授权过滤：没到最高档就去掉「本会话允许」的范围；提问解析不出就标不可决定 | `M/approvalScope.ts:62-91` |
| G118 | 决定有四种：`allow`、`deny`、`allowSession`、`answer`。`answer` 不能带附言，范围编号只能配 `allowSession`，答案只能配 `answer` | 同上 `:104-133` |
| G119 | 电脑端错误原样换成手机错误码（见 9.3） | 同上 `:8-18,93-102` |

### 8.3 发话和打断

| 编号 | 规则 | 代码 |
|---|---|---|
| G120 | 文字最长 32768；带附件时可以没文字，拼上附件路径后仍不能超 32768 字节；最多 5 个附件 | `M/handlers.ts:61-81,281-298` |
| G121 | 同一台手机同一个 `clientId`，24 小时内（最多记 500 个）只发一次；没发成功的可以重发 | `M/sendOnce.ts:1-37` |
| G122 | 抢前台代为输入要电脑开着「允许远程控制电脑」，且手机要求了或这条会话只能这样发 | `M/handlers.ts:151-155,301` |
| G123 | 会话在等人回应时不能发（`SESSION_BUSY`）；在跑时只有 `steer`（插话）能发，只有 Claude Code 和 Codex 支持 | `K/agent_status/control/mod.rs:62-78` |
| G124 | 正文为空或带换行、制表以外的控制字符拒（`BAD_TEXT`） | 同上 `:50-61` |
| G125 | 手机开的会话续聊时再查一遍：新建会话开关还开着、开它的手机还在名单且指纹没变、权限模式没超上限、同时运行不超过 2 个 | `K/agent_status/control/phone_follow_up.rs:188-300` |
| G126 | 发不了时给原因码，手机按它说明（要装编辑器扩展、界面类会话不支持、没有可用通道、缺辅助功能权限等） | `K/agent_status/control/classify.rs:92-124`、`K/agent_status/control/l1.rs:586-640` |
| G127 | 打断直接转给主程序，插件这层不另加条件 | `M/handlers.ts:305` |
| G128 | 旧电脑端没有控制服务时，能力查询回「只能看」（`DESKTOP_TOO_OLD`） | 同上 `:263-280` |

### 8.4 传附件给会话

| 编号 | 规则 | 代码 |
|---|---|---|
| G129 | 要开着「允许远程控制电脑」，会话得在这台电脑上、而且能发话 | `M/handlers.ts:168-215` |
| G130 | 单个上限：局域网和 Tailscale 20MB，中转 5MB；每会话 50 个、50MB，总共 200 个、200MB；每台手机同时传 3 个 | `M/sessionAttachmentRules.ts:3-12,75-77`、`M/sessionAttachments.ts:196-216` |
| G131 | 扩展名白名单（图片、PDF、文本和数据类），不在名单的一律改成 `.bin`；文件名去路径、去非法字符 | `M/sessionAttachmentRules.ts:14-50` |
| G132 | 存在插件数据目录，目录和文件只给本人读写；24 小时过期；额度不够只回收这台手机自己传的 | `M/sessionAttachments.ts:99-171,224-228` |
| G133 | 别的手机不能接着传、不能引用别人的附件 | 同上 `:186-190,335-346` |

### 8.5 功能面板里的遥控

档位见第 5.2 节，桌面视图和剪贴板的禁区见第 6.2、6.3 节。

| 编号 | 规则 | 代码 |
|---|---|---|
| G134 | 文件中转：直连单个 100MB、中转 3MB（中转上故意放慢），每台手机同时 3 个，闲置 60 秒作废；重名自动改名；收到后电脑上提示 | `M/shelfTransfer.ts:7-12,58-91,200`、`M/shelfNotices.ts` |
| G135 | 剪贴板图片：原图上限直连 20MB、中转 5MB，大的分块传 | `M/clipboardSurface.ts:11-16,100-118` |
| G136 | 动作的输出截 2000 字 | `M/actionsSurface.ts:35-37` |
| G137 | 别的插件的面板：调用 15 秒没回应算超时；插件停了待回的调用全部失败 | `M/mobileService.ts:8,188-223` |
| G138 | 待办、外观、用量另有直接方法（`todos.*`、`appearance.get`、`agents.usage`），不走面板授权 | `M/handlers.ts:239-241,309-326` |

## 9. 出错时的提示

### 9.1 电脑设置页

| 代码 | 中文大意 |
|---|---|
| `PORT_IN_USE` | 端口被占，换一个 |
| `LISTEN_FAILED` | 直连端口开不了，检查防火墙 |
| `NO_ADDRESS` | 直连和中转都没开，手机连不上 |
| `NOT_RUNNING` | 先打开手机远控 |
| `START_FAILED` | 启动失败；认不出的错误码也显示这句 |
| `BOOK_UNREADABLE` | 名单暂时读不出，读到会自动恢复，不用重配 |
| `BOOK_DAMAGED` | 名单坏了，原文件留着没覆盖；重启浮屿后重新配对 |

原文在 `M/text.ts`；`M/settings.tsx` 按代码取句子。中转另有状态：连接中、已连上、断开重连、拒绝连接、已停止，外加电脑时间差超过 5 分钟的专门提示。

### 9.2 中英文

设置页和配对提示两套文案一一对应（`M/text.ts`）。发给手机的错误多是「错误码加一句英文」，手机按错误码出自己的中英文。

### 9.3 发给手机的错误码

| 类别 | 错误码 |
|---|---|
| 握手被拒 | `replayed`、`pairing-expired`、`too-many-devices`、`not-paired`、`records-unreadable`、`pair-closed`、`upgrade-required`、`rejected`、`rate-limited`、`busy`、`timeout` |
| 请求通用 | `UNKNOWN_METHOD`、`BAD_PARAMS`、`FAILED`、`UNSUPPORTED`、`UNAVAILABLE` |
| 审批 | `PERMISSION_DENIED`、`NOT_PERMITTED`、`SCOPE_MISMATCH`、`NOT_FOUND`、`ALREADY_DECIDED`、`RATE_LIMITED`、`UNSUPPORTED_KIND` |
| 功能面板 | `UNKNOWN_SURFACE`、`NOT_DECLARED`、`NOT_GRANTED`、`TIMEOUT`、`TOO_LARGE`、`BUSY`、`SYSTEM_NOT_GRANTED`、`COMPUTER_NOT_GRANTED`、`OS_NOT_ALLOWED`、`STOPPED`、`FAVORITE_PROTECTED`、`UNSUPPORTED_VIEW` |
| 发话和附件 | `DESKTOP_CONTROL_NOT_GRANTED`、`DESKTOP_TOO_OLD`、`SESSION_BUSY`、`BAD_TEXT`、`DELIVERY_FAILED`、`QUOTA_EXCEEDED`、`ATTACHMENT_NOT_FOUND`、`ATTACHMENT_EXPIRED` |
| 新建会话 | `NEW_SESSION_NOT_ALLOWED`、`DEVICE_NOT_ALLOWED`、`DIR_NOT_ALLOWED`、`DIR_GONE`、`DIR_CHANGED`、`DIR_NOT_TRUSTED`、`AGENT_NOT_ALLOWED`、`AGENT_NOT_INSTALLED`、`PERMISSION_MODE_NOT_ALLOWED`、`TOO_MANY_RUNNING`、`SPAWN_FAILED` |

出处：`C/gateway.mjs:191-216,310-320`、`C/pairRequest.mjs`、`M/approvalScope.ts`、`M/surfaces.ts`、各面板文件、`K/agent_status/control/new_session.rs`。这张表是照代码收的，不保证一个不漏。

## 10. 协议和版本兼容

手机 App 和电脑分开发版，发出去的 App 收不回来。仓库里有两个标签：`mobile-v0.1.0`（`5b84942c1`，2026-12-17）和 `mobile-v0.2.0`（`226ab0cda`，2026-12-23）；两个版本装在多少手机上没核实。下表「0.1」「0.2」按这两个标签的源码判断。

### 10.1 配对和握手（全部不能改）

| 项 | 现在的样子 | 谁依赖 |
|---|---|---|
| 配对码 | 前缀 `fuyu-pair:1:`，体 `{v:1,id,pk,nm,lan,ts,tk,exp,rl?:{u,r,a?},wk?:[{m,b}]}` | 0.1、0.2；手机见 `v` 不是 1 就拒 |
| 握手帧 | `alg` 为 `ecdh-p256-aes256gcm`，头 `{v:1,k:hello\|welcome\|denied,e,d,n}`，附加数据 `fuyu-mobile/1\|类型\|头` | 0.1、0.2 |
| hello 体 | `{name≤64,pub,n(16 字节),ts, token \| req:2+pc \| req:1}` | 带码配对和重连：0.1、0.2；`req:1` 只有 0.1 发 |
| 会话密钥 | 三次 ECDH，HKDF 标签 `fuyu-mobile/v1 session`、`fuyu-mobile/v1 hello` | 0.1、0.2 |
| 加密帧 | `{type:"cipher",alg:"aes-256-gcm",seq,iv,data,aad?,to?}`，附加数据 `fuyu-mobile/1\|方向\|序号\|aad` | 0.1、0.2 |
| welcome 体 | `{desktop{id,name},endpoints{lan,tailscale,relay},wake?,pair?{v,c}}`；手机收到后发 `{t:"ready"}` | 0.1、0.2（`pair` 只有 0.2 用） |
| 拒绝原因和关闭码 | 原因见 9.3；关闭码 4400、4401、4403、4408、1001 | 0.1、0.2；手机按这些决定重试还是清配对 |
| 配对核对码 | `fuyu-pair-commit/2`、`fuyu-pair-sas/2`，`PAIR_PROTOCOL` 为 2 | 0.2 |
| 中继消息 | `join{roomId,deviceId,role,accessCode?,authToken?,roomProof?}`；`joined`、`peer-joined`、`peer-left`、`error{code,to}`、`ping`/`pong` | 0.1、0.2，还有自托管的旧中继 |
| 局域网发现 | 服务 `_fuyu-remote._tcp`，TXT `v=1,id,n,pk` | 0.1、0.2 |

出处：`C/handshake.mjs`、`C/pairing.mjs:44-90`、`C/channel.mjs`、`C/pairRequest.mjs`、`C/gateway.mjs`。

### 10.2 请求和事件

外层固定：请求 `{t:"req",id,m,p}`，回应 `{t:"res",id,ok,r|e{code≤64,message≤512}}`，事件 `{t:"evt",n,d}`。方法名只收 `^[a-z][A-Za-z0-9]*(\.[a-z][A-Za-z0-9]*)*$`。`desktop.about.protocol` 现在是 1（`M/handlers.ts` 的 `BRIDGE_VERSION`）。

| 方法或事件 | 0.1 | 0.2 |
|---|---|---|
| `desktop.about`、`desktop.lock`、`desktop.keepAwake`、`device.unpair` | 用 | 用 |
| `agents.sessions`、`agents.usage`、`agents.changed`、`agents.usageChanged`、`agents.quotaAlert` | 用 | 用 |
| `agents.newSessionOptions`、`agents.newSession` | 不用 | 用 |
| `transcript.tail` / `toolOutput` / `subscribe` / `unsubscribe` / `appended` / `stream` | 用 | 用 |
| `control.capabilities` / `sendPrompt` / `interrupt` / `slashCommands` / `upload*` | 用 | 用 |
| `approvals.list` / `decide` / `arrived` / `closed` | 用 | 用 |
| `surfaces.list` / `call` / `subscribe` / `unsubscribe` / `audit` / `revoke` / `changed` | 用 | 用 |
| `todos.list` / `add` / `update` / `remove` / `changed`、`appearance.get` / `changed` | 用 | 用 |
| `push.register` / `unregister` / `setPrefs` / `presence` | 用 | 用 |
| `pair.reveal` / `confirm` / `cancel` / `result`、`push.liveToken` / `liveOrder` | 不用 | 用 |

所以：0.1 用到的方法名、参数名、回应字段、事件名一个都不能改或删。表是按源码里出现过的名字收的，没逐个追到调用点。

内置功能面板的编号（`builtin:actions/actions`、`builtin:clipboard/clipboard`、`builtin:desktop/desktop`、`builtin:media/media`、`builtin:file-shelf/files`、`builtin:system/system`、`builtin:timers/timers`）和面板里的方法名同样当协议对待：手机代码按编号认面板，授权文件也按编号记。

### 10.3 旧版本靠什么过得去

| 编号 | 规则 | 依据 |
|---|---|---|
| G139 | 新字段一律可选，拿不到就不出现（不写 `null`）；老手机忽略不认识的字段和事件 | `docs/architecture/plugins/mobile-agent-protocol.md` 开头 |
| G140 | 手机靠 `desktop.about.methods` 判断新功能有没有；`features` 只有两处在用：`transcript.before`、`agents.newSession`。这几个名字不能改 | 手机端 `src/mobile/src/core/`、`ui/newSession/newSessionState.ts:50-60` |
| G141 | 手机靠错误码认旧电脑：`UNKNOWN_METHOD`、`METHOD_NOT_FOUND`、`NOT_DECLARED`、`DESKTOP_TOO_OLD`。没有的方法必须继续回 `UNKNOWN_METHOD` | 手机端 `ui/session/replyState.ts:54` 等 |
| G142 | `control.capabilities` 没开桌面控制时，除了 `reasonCode` 还要给 `needsDesktopControl: true`（老 App 只认后者） | `docs/architecture/plugins/mobile-agent-protocol.md`「不能回复的原因码与锁屏排队补发（E113.19.27）」 |
| G143 | 老手机发话不带 `allowForegroundFallback`：电脑开关开着且这条会话只能抢前台时，手机桥替它带上 | `M/handlers.ts:151-155`，提交 `3d2f3b987` |
| G144 | 老手机不带 `clientId`：照旧每次都执行 | `M/sendOnce.ts` |
| G145 | 手机版旧配对请求（`req:1`）一律回 `upgrade-required`，电脑上提示让它升级 | `C/pairRequest.mjs`、`M/text.ts` 的 `outdatedTitle` |
| G146 | 手机不认识的原因码或错误码，照旧显示电脑给的 `message`，所以每个错误都要带能看懂的话 | `docs/architecture/plugins/mobile-agent-protocol.md`「回复 Claude 桌面版的会话（L2，E113.19.15）」 |
| G147 | 第三方插件面板走 `fuyu.mobile/v1`；手机不认识的视图版本不渲染，老 App 不认的新字段当没有 | `M/viewCard.ts:51`、`docs/architecture/plugins/mobile-surface.md` |
| G148 | 推送载荷带版本号 `v`（现为 1），手机遇到不认识的版本只显示固定文案 | `docs/architecture/plugins/mobile-push.md`（格式和提醒规则不在本清单重复） |

电脑上存的 `devices.json`、授权文件、`config.json` 的旧数据兼容见第 1 节和第 6 节；重写后要读得了现有文件，否则已配对的手机全得重配。
