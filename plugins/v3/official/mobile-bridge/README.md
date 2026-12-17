# 手机远控 · Phone remote

`@fuyu/mobile-bridge` · 浮屿官方插件 · Windows / macOS

扫码配对手机，在手机上看和回复电脑上的 AI 会话、处理审批、同步待办。手机和电脑之间全程端到端加密，经过中继时中继也看不到内容。

> 手机端 App（React Native + Expo）正在做（E113.6），这一版先把电脑这一侧和配对、加密、选路都备好。

## 怎么用

1. 在「设置 → 插件 → 手机远控」打开「开启手机远控」。
2. 点「生成配对二维码」，用浮屿手机 App 扫。二维码 5 分钟内有效，只能用一次，用过或过期就作废。
   同一 Wi‑Fi 下也可以不扫码：手机打开浮屿会自己找到这台电脑，点「连接」后岛上弹出确认，两边的 6 位核对码一样就点「允许」。
3. 配好的手机列在「已配对的设备」里，能看到固定短编号、配对原名（改名后仍保留）以及现在走的是局域网、Tailscale 还是中继；不想让它再连就点「吊销」，正连着的会马上断开，电脑也会平滑切换到新的中继通道并自动同步给其余已配对手机；在手机上点「取消配对」也会同步从这里移除并作废推送登记。

手机会按 **局域网 → Tailscale → 中继** 的顺序同时去连：局域网和 Tailscale 各等 1.5 秒，连不上就用中继，谁先通用谁。

## 手机能做什么

| 能力 | 说明 |
|---|---|
| 看会话 | 电脑上各家 AI Agent 的会话列表、对话历史与当前仓库的只读文件改动对照（分支、文件清单、增删行数、红绿对照；敏感密钥文件不传正文），新消息实时推过去 |
| AI 额度 | 在电脑页和会话页查看 Claude Code、Codex、Antigravity、Cursor、GLM、Kimi、WorkBuddy、DeepSeek Harness 及中转余额的窗口用量、刷新倒计时与错误/过时说明；支持手动刷新、预警阈值与已用/剩余口径同步、按电脑筛选与置顶排序，以及离线加密缓存和额度用完提醒 |
| 发消息 | 通过终端静默发送到会话（tmux、WezTerm、VS Code 终端、空闲的 CLI）；打开「允许远程控制桌面」后，没有静默通道时才允许切到前台代为输入；无法回复时向手机说明原因，电脑锁屏期间的消息会在解锁后按顺序自动补发 |
| 审批 | 看等你审批的请求并允许或拒绝；要先在插件详情里给它「代你审批」的权限（想在支持按会话放行的代理上选「本会话都允许」，需在插件详情明确切到「允许按会话放行和拒绝」这一档，并每次确认放行范围）。电脑上关掉岛窗口后，只有手机连着、权限含允许时审批才等手机，否则立刻交回终端 |
| 待办 | 查看、新增、勾选、删除，和岛上的待办实时同步 |
| 水母画风 | 手机 App 选「跟随电脑」时，水母和岛上的画风一样，岛上换了手机跟着换（要浮屿 0.3.17-beta.5 起，「主题市场」开着） |
| 剪贴板 | 看电脑的复制历史，文字和图片缩略图都有，打开着时新复制的实时出现（密码、验证码等敏感条目不传）；点开图片分块取原图（有进度、能取消），局域网和 Tailscale 单张最大 20 MB，走中继不超过 5 MB；长按图片可以分享或保存；把文字发到电脑剪贴板、粘到电脑当前光标处；看历史和发到电脑默认开，不想要可以在本插件详情的「哪些插件能上手机」里关掉；粘到光标处默认关，要单独打开，每次都会在岛上提示 |
| 电脑页 | 正在播放、声音与屏幕、计时器、文件中转和动作：看是只读档，切歌和计时器是可写档，音量、亮度、音频输出、防休眠和运行动作是「能控制电脑」档；看默认开，其余在本插件详情的「哪些插件能上手机」里打开。音量这类系统操作还要在本插件详情里打开「声音」「显示」「电源」权限；动作只列不用输入文字的，要确认的动作先在电脑上跑一次 |
| 文件互传 | 手机选照片、视频或文件放到电脑的文件架，岛上显示进度；点文件架上的文件取回手机，再分享或保存。放文件要文件中转的「可写」档，取回要「只读」档。局域网和 Tailscale 单个最多 100 MB，走中继单个最多 3 MB 而且要慢一些（中继限流量）。收到的文件放在本插件数据目录的 `received` 文件夹 |
| 桌面视图 | 看电脑的窗口列表，点开一个才截一张图（不是实时画面；走中继时图更小），图上框出能点的按钮和输入框，点一下或从元素列表里选，再「按一下」或「输入文字」；界面变了会自动重新识别。默认关，在本插件详情的「哪些插件能上手机」里打开「桌面视图」，能点还要在同一页允许「桌面操控」，没允许时只能看。密码管理器、钥匙串、系统设置和浮屿自己的窗口看不了也点不了；电脑锁屏时不能用。手机上常驻急停按钮，按下后 30 秒内手机和插件都不能操作电脑；每次截图和点按都会在岛上提示并记下来 |
| 其他插件 | 在清单 `fuyu.mobile` 里声明了面板的插件，也按同一份授权上手机（只读、可写、能控制电脑三档，只能在电脑上打开） |

## 设置

改了马上生效。

| 设置 | 默认 |
|---|---|
| 开启手机远控 | 关（关着时不开端口、不联网） |
| 在手机上显示的名字 | 电脑名 |
| 局域网和 Tailscale 直连 | 开，端口 47821 |
| 让同一 Wi‑Fi 下的手机找到这台电脑 | 开（只在直连开着时生效） |
| 中继：不用 / 自建中继 | 不用 |
| 中继地址、接入码 | 空；接入码存在系统凭据里，不写进配置文件 |
| 允许远程控制桌面 | 关 |
| 手机连着时不让电脑休眠 | 关；手机都断开后自动放开（有 AI 代理在跑时的自动防休眠请在「设置 → AI Agent → 防休眠」里调整） |
| 推送网关 | 空（不发锁屏提醒）；填自托管中继的 `https://` 地址，或以后的官方地址 |

## 自建中继

中继是开源、无状态的盲中继，只转发密文，不落盘。用 Docker Compose 一条命令部署，见仓库的 `packages/mobile-relay/README.md`。部署好后把 `wss://你的域名/ws` 填进「中继地址」，设了接入码的一并填上。

## 锁屏提醒

App 被系统关掉、或者在后台时，电脑上来了审批、会话等你回复、这一轮做完、出错或额度用完，手机锁屏上会有提醒。要先在「推送网关」填一个地址（自托管中继打开推送的方法见 `packages/mobile-relay/README.md`「推送网关」），手机下次连上电脑会自动登记，四类提醒可在手机上按电脑分别开关，也可以在会话页单独静音某条会话。手机正在前台看的那条会话不重复提醒；同一会话短时间内的多次状态变化会自动合并，不连响；同一条审批只提醒一次，在电脑上处理掉后锁屏上那条会换成「已处理」。

提醒的标题和正文用配对时的密钥加密，且摘要里的常见密钥、令牌、`Authorization` 头和网址凭据会先打码成 `[REDACTED]`（打开手机 App 看全文不受影响）；网关、苹果和谷歌只看得到固定文案「电脑上有事等你处理」；会话名、命令、路径和电脑名都在密文里。电脑只存网关发的凭据，不存手机的推送令牌；取消配对时登记一起删掉，网关上的凭据也作废。协议见 `docs/architecture/plugins/mobile-push.md`。

## 安全

- 电脑第一次开启时生成自己的身份密钥（P-256），私钥存在系统凭据管理器里；设置页显示的「本机指纹」就是它的公钥指纹。
- 每次连接都用双方的长期密钥加一次性临时密钥协商出新的会话密钥（ECDH + HKDF），每条消息用 AES-256-GCM 加密，带递增序号，重放和乱序的旧消息直接丢弃。
- 没配对过的手机、已吊销的手机、只拿到公开信息冒充的手机都连不上。
- 同一 Wi‑Fi 下的手机点「连接」时，岛上会弹出确认，带一个 6 位核对码；手机上显示同一个码再点允许。核对码由双方的公钥算出，有人在中间冒充任一方，两边的码就对不上。一次只处理一台手机的请求，60 秒没回应算拒绝。

## 开销和数据来源

- 关着时什么都不跑：不开端口、不联网、没有后台计时。
- 开着时开一个直连端口（只在开启直连时），配了中继就和中继保持一条 WebSocket 连接，每 25 秒发一次心跳。
- 打开「让同一 Wi‑Fi 下的手机找到这台电脑」时，用 mDNS（UDP 5353 组播，只在本地网络）回答手机的查找，广播里有电脑名、设备编号和公钥，不含会话内容；关掉就不再广播。
- 读取的是浮屿自带的 Agent 会话、会话历史、审批、待办和岛外观服务；查看会话改动时仅在电脑端已知的本地会话仓库内通过 `child_process` 参数数组调用只读 `git`（不经 shell、禁用外置工具和钩子、过滤密钥文件，构建时自动登记 `fuyu.nodeApis`）。
- 配对过的设备名和公钥存在本机的插件数据目录（`devices.json`）里；登记了推送的手机另存一张网关凭据和一个随机盐。
- 填了推送网关时，手机登记推送和每条提醒各向网关发一次 HTTPS 请求，没有常驻连接和后台计时；发不出去最多再试两次。

---

# Phone remote

Pair a phone with a QR code to read and answer the AI sessions on this computer, handle approvals and sync todos. Everything between the phone and the computer is end-to-end encrypted; a relay in between never sees the content.

> The phone app (React Native + Expo) is in progress (E113.6). This version gets the computer side, pairing, encryption and link selection ready.

## Using it

1. Turn on **Turn on phone remote** in Settings → Plugins → Phone remote.
2. Click **Show pairing code** and scan it with the Fuyu phone app. The code works once, for 5 minutes.
   On the same Wi-Fi you can skip the code: the phone app finds this computer by itself; tap **Connect**, then on the island click **Allow** if both sides show the same 6-digit check code.
3. Paired phones are listed under **Paired devices** with their fixed short ID, original paired name when renamed, and the link they use now (LAN, Tailscale or relay). **Revoke** cuts a phone off at once and smoothly rotates the relay channel while syncing remaining paired phones; unpairing from the phone also removes it here and revokes its push registration.

The phone tries **LAN → Tailscale → relay** at the same time, waits up to 1.5 s for each direct link, and falls back to the relay.

## What the phone can do

| Feature | Notes |
|---|---|
| Sessions | The session lists, histories, and read-only repository file diffs (branch, changed files, line counts, and paginated diffs with secret files withheld) of the AI agents on this computer, with new messages pushed live |
| AI quota | View usage windows, reset countdowns, balances, and actionable stale/error hints for Claude Code, Codex, Antigravity, Cursor, GLM, Kimi, WorkBuddy, DeepSeek Harness, and relays on the Computer and Session views; supports manual refresh, synced warning thresholds and used/remaining mode, per-computer visibility/pinning/urgency sorting, encrypted offline cache, and quota-reached alerts |
| Send | Silently to terminals (tmux, WezTerm, the VS Code terminal, an idle CLI); with **Allow remote control of the desktop** on, it may bring a window to the front when there is no silent channel; reports clear reasons when a session cannot take replies, and forwards lock/unlock status so messages queued while locked send automatically once unlocked |
| Approvals | See pending requests and allow or deny them; grant the plugin the approval permission in its details first (to use "Allow for session" on agents whose hooks natively support narrow session-scoped rules, switch the grant explicitly to "allow for session and deny" and confirm the scope each time). With the island closed on the computer, approvals wait for the phone only while it is connected and the permission includes allowing; otherwise they go back to the terminal at once |
| Todos | List, add, tick and delete, kept in sync with the island |
| Jellyfish look | With **Match computer** picked in the phone app, its jellyfish uses the island's look and follows when you change it (needs Fuyu 0.3.17-beta.5 or later with the theme market on) |
| Clipboard | Read the computer's copy history with text and image thumbnails, new copies appearing live while it is open (sensitive entries such as passwords and codes are never sent); open an image to fetch the original in chunks with progress and cancel, up to 20 MB each over the local network or Tailscale and 5 MB over the relay, or long-press it to share or save; send text to its clipboard, or paste at its cursor. Reading history and sending text are on by default and can be turned off under **Plugins on the phone** in this plugin's details; pasting at the cursor is off by default, has its own switch and shows a notice on the island each time |
| Computer page | Now playing, sound and screen, timers, the file shelf and actions: looking is the read level, skipping and timers are write, and volume, brightness, audio output, keep awake and running actions are control. Read is on by default; turn the rest on under **Plugins on the phone** in this plugin's details. System changes such as volume also need the sound, display and power permissions in this plugin's details; only actions that take no text are listed, and one that asks for confirmation must be run once on the computer first |
| File transfer | Send photos, videos or files from the phone to the computer's file shelf, with progress on the island, and tap a file on the shelf to bring it to the phone to share or save. Sending needs write on the file shelf, fetching needs read. Up to 100 MB per file over the LAN or Tailscale, 3 MB and slower over the relay (the relay caps traffic). Received files go to the `received` folder in this plugin's data folder |
| Desktop view | See the computer's windows and capture one only when you open it (no live stream; smaller over the relay). Buttons and text fields are outlined on the picture: tap one or pick it from the element list, then Press or Type text; when the window changes it is read again. Off by default: turn on **Desktop view** under **Plugins on the phone** in this plugin's details, and allow **Desktop control** on the same page to click; without it the phone can only look. Password managers, the keychain, system settings and Fuyu's own windows can't be seen or clicked, and nothing works while the computer is locked. A Stop button is always on screen: it blocks phones and plugins from controlling the computer for 30 s. Each capture and press shows on the island and is logged |
| Other plugins | Plugins that declare panels under `fuyu.mobile` reach the phone through the same grants (read, write, control; only the computer can turn them on) |

## Settings

Changes apply at once.

| Setting | Default |
|---|---|
| Turn on phone remote | Off (no port, no network while off) |
| Name shown on the phone | The computer's name |
| Direct over LAN and Tailscale | On, port 47821 |
| Let phones on the same Wi-Fi find this computer | On (only while direct links are on) |
| Relay: none / my own relay | None |
| Relay address, access code | Empty; the access code is kept in the system credential store, not the config file |
| Allow remote control of the desktop | Off |
| Keep the computer awake while a phone is connected | Off; released once no phone is connected (for automatic keep-awake while AI agents run, configure Settings → AI Agent → Keep awake) |
| Push gateway | Empty (no lock screen alerts); enter your self-hosted relay's `https://` address, or the official one later |

## Your own relay

The relay is open source and stateless: it forwards ciphertext only and writes nothing to disk. Deploy it with one Docker Compose command, see `packages/mobile-relay/README.md` in the repository, then enter `wss://your-domain/ws` (and the access code, if you set one).

## Lock screen alerts

When the app has been closed by the system or is in the background, approvals, sessions waiting for your reply, finished turns, errors, and quota-exhausted alerts on the computer show up on the phone's lock screen. Enter an address under **Push gateway** first (to turn push on in a self-hosted relay, see "Push Gateway" in `packages/mobile-relay/README.md`); phones register the next time they connect, and each of the four categories can be toggled per computer on the phone, or individual sessions can be muted from the session view. The session currently open in the foreground is suppressed; rapid status changes in the same session are coalesced so the phone does not buzz repeatedly; each approval alerts once, and once it is handled on the computer the lock screen entry is replaced with "handled".

Titles and bodies are encrypted with the pairing keys, with common API keys, tokens, `Authorization` headers and URL credentials in the preview masked as `[REDACTED]` (full text inside the app is unaffected); the gateway, Apple and Google only see the fixed text "Something on your computer needs you", while session names, commands, paths and the computer's name stay inside the ciphertext. The computer keeps the gateway's grant, not the phone's push token; unpairing deletes the registration and voids the grant at the gateway. The protocol is in `docs/architecture/plugins/mobile-push.md`.

## Security

- The computer makes its own identity key (P-256) the first time it is turned on and keeps the private key in the system credential store; the fingerprint in the settings is its public key's.
- Each connection agrees on fresh session keys from both sides' long-term keys plus one-time keys (ECDH + HKDF). Every message is sealed with AES-256-GCM and a rising sequence number; replayed or older messages are dropped.
- Unpaired phones, revoked phones and phones that only copied public details cannot connect.
- When a phone on the same Wi-Fi taps **Connect**, the island asks you first and shows a 6-digit check code; allow only if the phone shows the same code. The code comes from both sides' public keys, so anyone posing as either side in between makes the codes differ. One request at a time; no answer within 60 s counts as no.

## Cost and data

- While off nothing runs: no port, no network, no background timers.
- While on it opens one direct port (when direct links are on) and, with a relay set, keeps one WebSocket to it with a heartbeat every 25 s.
- With **Let phones on the same Wi-Fi find this computer** on, it answers phones' lookups over mDNS (UDP 5353 multicast, local network only). The announcement carries the computer's name, device id and public key, never session content; turn it off to stop announcing.
- It reads Fuyu's own agent session, history, approval, todo and island look services; when viewing session changes, it runs read-only `git` commands via `child_process` argument arrays (no shell, external tools and hooks disabled, secret files withheld, auto-declared in `fuyu.nodeApis`) strictly inside the session's known local repository.
- Paired device names and public keys are kept in the plugin's data folder on this computer (`devices.json`); a phone registered for push adds a gateway grant and a random salt.
- With a push gateway set, registering a phone and each alert make one HTTPS request to the gateway; there is no standing connection or background timer, and a failed send is retried at most twice.
