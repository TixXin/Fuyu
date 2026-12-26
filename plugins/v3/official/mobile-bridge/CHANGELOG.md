# 更新记录 · Changelog

## 0.39.8

- 手机重新配对或重新连接时，等新的连接正常通信了，电脑才更新名单、换掉原来的连接。
- 电脑锁屏时，手机上的桌面视图只显示「已锁屏」，解锁后再看。

- When a phone pairs again or reconnects, the computer updates its list and replaces the earlier connection only once the new one is talking normally.
- While the computer is locked, the desktop view on the phone only says so; look again after unlocking.

## 0.39.7

- 已配对的手机改了名字后，等它在这次连接里正常通信了，电脑上的名单才跟着更新。

- When a paired phone has a new name, the list on the computer now picks it up once the phone is talking normally on that connection.

## 0.39.6

- 电脑上读到 WorkBuddy 国内版的可用积分后，用量里一起带给手机；手机不会让电脑为此多查一次。

- When the computer has read the credits left in WorkBuddy (China edition), they now reach the phone with the usage; the phone never makes the computer ask for them.

## 0.39.5

- 已配对手机的记录有一次读不出时，不再换新的电脑编号、清空配对：先重试，仍读不出就保留原文件、不覆盖，能读到后自动恢复；文件损坏时改名留底，重启浮屿后可以重新配对。这段时间里走直连的手机会收到「电脑暂时读不到配对记录」，不会被当成取消了配对。
- 配对记录和设置先写到磁盘上再替换旧文件，刚配对完就断电不再把记录变空。
- 直连端口打不开、启动失败时，推送和用量检查跟着停掉，不再留在后台。

- When the list of paired phones cannot be read once, the computer no longer takes a new id and drops every pairing: it retries, then keeps the original file without writing over it and recovers by itself once the list can be read. A damaged list is kept under another name, and phones can be paired again after restarting Fuyu. Meanwhile phones on a direct link are told that the pairing records cannot be read, not that they were removed.
- The list of paired phones and the settings are written to the disk before they replace the old file, so a power cut right after pairing no longer empties the list.
- When the direct port cannot be opened and the start fails, push and usage checks now stop too instead of staying in the background.

## 0.39.4

- 会话列表里留着一条以前出错的会话时，手机锁屏的实时进度不再被当成「出错」结束：只有正在显示的那条会话自己出错才算。

- An older failed session left in the list no longer ends the live progress on the phone's lock screen as an error: only a failure of the session being shown does.

## 0.39.3

- 手机取电脑剪贴板原图时，所有手机同时在传的原图合起来最多 40 MB，超过时先提示稍后再试，免得几台手机一起取大图把官方插件共用的内存撑爆、连带其他官方插件重启。
- 几台手机同时取原图时改为一张一张载入；上次没传完、已经过期的原图不再占名额，不会误报「太忙」；停用插件后，还在排队的原图直接放弃。

- Clipboard originals sent to phones now share a 40 MB cap across all phones; past it a phone is asked to try again in a minute, so several phones fetching large images at once cannot exhaust the memory shared by the official plugins and restart them all.
- Originals requested at the same time are now loaded one by one, and expired unfinished transfers no longer use up a phone's slots and cause a false "busy"; originals still waiting are given up when the plugin is turned off.

## 0.39.2

- 局域网请求配对状态一致性修复：核对码承诺校验不通过后，紧跟到达的取消消息不会抹除单来源冷却退避记录。

- LAN pair request state fix: when a commitment check fails during reveal, an immediately following cancel message no longer clears the per-source cooldown record.

## 0.39.1

- 局域网请求配对收尾修复：电脑端通知和岛上活动的「码一致，允许」「拒绝」按钮绑定当前请求的 6 位核对码，点击过时通知上的旧按钮不会误批准新请求；手机在配对确认阶段主动取消不再按电脑拒绝计入单来源 5 分钟退避（仍受每分钟 5 次、每小时 20 次的全局上限约束），冷却期内返回 `rate-limited` 让手机正确提示「尝试太多，请扫码配对或稍后再试」而非「电脑上拒绝了」。

- Follow-up fixes for LAN pair requests: the computer's notification and island activity buttons now bind to the active request's 6-digit check code so clicking a button on a stale notification never approves a newer request; cancelling from the phone no longer triggers the per-source 5-minute denial backoff (while still counting against the global per-minute/per-hour draw limits), and attempts during cooldown now return `rate-limited` so the phone shows the rate-limit hint instead of saying the computer refused.

## 0.39.0

- 局域网请求配对改用带承诺的核对码：双方先交换承诺再揭示随机数，核对码由双方公钥和随机数一起算出；手机点「核对码一致」、电脑点「码一致，允许」后才配好，确认前手机拿不到电脑的地址。岛上的按钮改为「码一致，允许」。旧版手机 App 的局域网配对请求会被拒绝，并在电脑上提示升级手机 App 或扫码配对。「让同一 Wi‑Fi 下的手机找到这台电脑」仍默认关。核对码揭示后没完成的配对（断开、取消、超时）都计入失败并退避，局域网请求配对另有每分钟和每小时的总次数上限，超过后暂停并提示扫码配对；待确认的手机在确认前调不了任何接口。

- LAN pair requests now use a commitment-based check code: both sides exchange commitments before revealing their nonces, and the code is derived from both public keys and both nonces. Pairing completes only after **Codes match** on the phone and **Codes match, allow** on the computer, and the phone gets no addresses before that. Requests from older phone apps are turned down with a notice on the computer to update the phone app or scan the code. **Let phones on the same Wi-Fi find this computer** stays off by default. A pairing that ends after the check code was revealed without completing (disconnect, cancel, timeout) counts as a failure with backoff, LAN pair requests also have per-minute and per-hour caps after which they pause and point to scanning, and a phone awaiting confirmation cannot call any method.

## 0.38.1

- 「让同一 Wi‑Fi 下的手机找到这台电脑」（局域网请求配对）改为默认关，老用户更新后也会关；扫码或粘贴配对码配对不受影响。需要时在设置里重新打开，打开时会提示只在可信网络里临时使用。

- **Let phones on the same Wi-Fi find this computer** (LAN pair requests) is now off by default and is turned off on update; pairing by scanning or pasting a code is unchanged. You can turn it back on in settings, which now advises using it only briefly on a trusted network.

## 0.38.0

- 支持手机锁屏与灵动岛实时进度推送：`push.register` / `push.setPrefs` 新增可选 `live` 开关与隐私级别（默认仅一级信息，不含会话标题），新增 `push.liveToken` 登记 iOS 实时活动更新令牌（经中继用途隔离的 `la` 授权码，与普通推送隔离）；安卓沿用 FCM 密文数据通道发送进行中进度；所有密文与现有推送使用同一端到端密钥；老版中继返回 400 时自动降级停发并标记，老版手机与老版电脑照常兼容。

- 实时进度的序号改由电脑统一发放：新增 `push.liveOrder`，手机本地更新与电脑远程推送共用同一个单调序号，并带电脑本次启动的 `boot` 标识，手机断开或电脑重启后远程进度照常显示；手机在后台时也走远程推送，转后台或断开会补发一次；整轮结束清空后立即重置该设备各会话节流水位，避免短时间内再次启动漏发。

- Live progress ordering is now issued by the computer: new `push.liveOrder` gives phone-local updates and remote pushes one monotonic sequence plus a per-launch `boot` id, so remote progress keeps working after the phone disconnects or the computer restarts; a phone in the background also receives remote pushes, with one catch-up push when it goes to background or disconnects; ending a live turn clears per-session throttle watermarks on that device so an immediate restart is not suppressed.

- Added encrypted Live Activity and Android live progress push support: `push.register` and `push.setPrefs` accept optional `live` toggle and privacy level (basic level by default without session titles), and new `push.liveToken` registers iOS Live Activity update tokens with purpose-isolated relay grants (`la`); Android receives encrypted live progress over FCM data messages; older relays degrade gracefully on 400 and older phones/desktops stay compatible.

## 0.37.0

- 支持「手机上新建会话」首版协议：`desktop.about.features` 新增 `agents.newSession`，新增 `agents.newSessionOptions`、`agents.newSession` 与 `agents.newSessionLog` 三个方法；默认完全关闭，仅电脑端浮屿设置显式开启并勾选手机、受信任目录与代理后才生效。严格拒绝 `path` / `cwd` 等多余字段，要求必填 `clientId`，解除配对时同步从电脑端允许名单移除该手机；老版电脑与老版手机 App 照常兼容。

- Added first-version protocol support for starting new AI sessions from a phone: `desktop.about.features` now advertises `agents.newSession` with `agents.newSessionOptions`, `agents.newSession` and `agents.newSessionLog`. Off by default until explicitly enabled in desktop Fuyu settings for specific paired phones, trusted folders and agents. Strictly rejects unknown fields such as `path` / `cwd`, requires `clientId`, and removes revoked devices from the desktop allowlist; older computers and phone apps remain compatible.

## 0.36.4

- 修复插件停止或卸载瞬间，异步状态回调仍尝试向已销毁上下文发布状态导致的未捕获异常；若在途防休眠请求晚于停止完成，也会再次释放防休眠；同时修复直连链路已验证后再发新握手时未重新设置握手超时的问题。

- Fixed an unhandled error when an asynchronous status callback tried to publish bridge state right after the plugin was stopped or unloaded, ensured late in-flight keep-awake activations release after stop, and re-armed the direct-server handshake timeout when an already-verified link starts a new handshake.

## 0.36.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.18-beta.4）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.18-beta.4) with the interfaces and permissions actually required.

## 0.36.2

- 在电脑上给本插件点了「允许」电源权限之后，「手机连着时不让电脑休眠」会马上重试生效，设置页里那行「还没生效」的提示也随之消失，不用等手机重新连。没有手机连着时，这行提示不再显示。

- After you tap Allow for the power permission on the computer, "keep the computer awake while a phone is connected" is retried right away and the "not working yet" line in settings goes away, without waiting for the phone to reconnect. With no phone connected that line is no longer shown.

## 0.36.1

- 默认开之后的几处返修。手机看电脑窗口：「桌面视图」里读窗口列表和读窗口里的界面文字，现在也会写进手机操作记录，并和截图一样在岛上提示（同一台手机一分钟内只提示一次，其余合并成一条「又操作了 N 次」）。设置页：读到真实状态之前，「开启手机远控」「允许远程控制桌面」「手机连着时不让电脑休眠」三个开关先置灰且不打勾，读取失败时显示错误而不是默认的「开」；「不让电脑休眠」在电脑还没点「允许」电源权限时，会多一行提示告诉你去哪里点。配置文件：文件在但坏了、是数组或读不出时，不再当成新装全开，按旧默认（三项关）处理，并且不改写原文件；只有文件不存在才算新装。官方托管中继和推送的默认固定为不自动选「托管」，以后填上官方地址也不会让新装默认连上去，需要用户自己选。配对握手：先登记再开始握手，补了走完整握手的测试；卸载时等待启动完成最多 10 秒，不再被钥匙串弹框无限卡住，启动晚到的实例会自己停掉。

- Follow-up fixes after the defaults change. Phone view of the computer: listing windows and reading the interface text of a window in "Desktop view" are now written to the phone activity log and shown on the island like a screenshot (one notice per phone per minute, the rest merged into "N more times"). Settings page: until the real state has been read, the three switches "Turn on phone remote", "Allow remote control of the desktop" and "Keep the computer awake while a phone is connected" are greyed out and unchecked, and a failed read shows the error instead of a default "on"; "keep awake" shows an extra line pointing to Allow when the computer has not yet allowed the power permission. Config file: a file that exists but is broken, is an array or cannot be read is no longer treated as a fresh install with everything on; it reads as the old defaults (all three off) and the file is left untouched, and only a missing file counts as a fresh install. The default for the hosted relay and push is pinned to not choosing "hosted" on its own, so filling in an official address later will not make new installs connect to it by default; the user has to choose it. Pairing handshake: tracking now starts before the handshake and a test covers the full handshake path; unloading waits at most 10 seconds for a start in flight, so a keychain prompt can no longer hold it forever, and a start that finishes late stops itself.

## 0.36.0

- 默认值变化（用户已确认）：「开启手机远控」「允许远程控制桌面」「手机连着时不让电脑休眠」三项默认从关改成开。新装、或装了但从没动过设置的电脑，更新后这三项都是开的，插件一装好就监听局域网并等待配对；启动失败（比如端口被占用）只在设置页状态行显示原因，不影响插件本身。已经动过设置的用户不受影响：配置文件里已有的值一律当作你的选择保持原样（含旧默认写进去的「关」），只补上一个 `configVersion` 标记，且只迁移一次；老文件里缺这三项之一的，按旧默认（关）处理。官方托管中继和推送的默认不变。设置页的说明文字同步改成「默认开」。默认开启后会更常在插件启动、重载的同时开始监听，因此顺带修了两个竞争：插件在启动过程中被卸载或重载时，旧实例不再留下仍在监听的端口；手机正在配对握手的瞬间，配对房间不会被误关。

- Default change (confirmed by the user): "Turn on phone remote", "Allow remote control of the desktop" and "Keep the computer awake while a phone is connected" now default to on instead of off. A new install, or one that never had its settings touched, gets all three on after the update, so the plugin starts listening on the LAN for pairing as soon as it is installed; a failed start (for example a busy port) only shows its reason in the settings status line and does not break the plugin. People who have changed any setting are unaffected: every value already in their config file is kept as their choice (including an "off" written there as the old default), and only a `configVersion` marker is added, once; an old file missing one of the three is read with the old default (off). The hosted relay and push defaults are unchanged. The settings hints now say "On by default". Because the bridge now starts listening more often while the plugin is loading or reloading, two races were fixed along the way: a plugin unloaded or reloaded mid-start no longer leaves its old port bound, and a pairing room is no longer closed while a phone's pairing handshake is being answered.

## 0.35.3

- 三处低风险加固。附件：存储空间满时只会回收上传这台手机自己的旧附件，不再删别的手机的；附件文件和目录只有本机当前用户能读（Windows 沿用用户目录自带的权限）。配对码：不再把电脑网卡的 MAC 地址和广播地址写进二维码和配对码，这些信息只在配对成功后经加密通道下发，老配对码照常能用。会话实时更新：每台手机最多同时订阅 8 个会话，超过时回收这台手机最久没用的一个，一台手机不会再占满全部名额。老版电脑与老版手机 App 照常兼容。

- Three low-risk hardenings. Attachments: when storage is full only the uploading phone's own old attachments are reclaimed, never another phone's, and attachment files and folders are readable only by the current user (Windows keeps the permissions of the user's own profile folder). Pairing code: the computer's network card MAC and broadcast addresses are no longer written into the QR and pairing code; they are sent only over the encrypted channel after pairing, and older codes still work. Live conversation updates: each phone can follow at most 8 sessions at once and the least recently used one is released when it asks for more, so one phone can no longer take every slot. Older computers and phone apps remain compatible.

## 0.35.2

- 堵住一个审批绕过：电脑把某台手机的审批权限设成「只能拒绝」或「不能审批」（或读不到这个设置）时，手机不能再用「自动接受编辑」续聊让 Claude 不经批准直接改文件。这种情况下手机桥会拒绝带「自动接受编辑」的发送，手机上的权限模式里也不再出现这一项；能批准的两档照常，「默认」「计划」不受影响。老版手机 App 仍可能发出这个请求，会收到「电脑没有让手机批准改动」的提示；老版电脑与新版手机 App 照常兼容。

- Close an approval bypass: when the computer limits a phone to deny-only or no approvals (or the setting cannot be read), the phone can no longer continue a chat in "Auto-accept edits" so that Claude edits files without asking. The bridge refuses such a send, and the permission mode list on the phone no longer shows that option; the two levels that can approve behave as before, and Default and Plan are unaffected. Older phone apps may still send it and will see a plain notice that the computer does not let the phone approve edits; older computers keep working with newer phone apps.

## 0.35.1

- 连续添加手机时，新配对码不再可能扫了没反应：之前电脑开配对房间、建口令之间有一小段空档，这时上一台手机重连会把刚开的新房间当成没人用关掉，新手机扫码后 8 秒才报「电脑没有回应」。现在房间开好之前不会被收掉；取消配对、口令用掉或过期后，房间照常关闭，口令的有效期和一次性不变。老版电脑与老版手机 App 照常兼容。

- Adding phones one after another no longer risks a pairing code that does nothing: there was a short gap between the computer opening the pairing room and creating the pairing code, and a previous phone reconnecting in that gap made the bridge close the new room as unused, so the next phone waited 8 seconds and reported that the computer did not answer. The room can no longer be closed before it has finished opening; it is still closed when pairing is cancelled or the code is used up or expires, and the code's lifetime and one-time use are unchanged. Older computers and phone apps remain compatible.

## 0.35.0

- 彻底移除电脑端的会话 `git.status` / `git.diff`（0.32.6 起已关闭）：手机桥不再有任何调用 `git`、启动进程或按会话目录读文件的代码。手机上改为「本次编辑」，只用手机已加载的会话记录里编辑工具写下的内容整理，不需要电脑端配合。老版手机 App 连上本版本时「改动」入口自然不出现；老版电脑与新版手机 App 照常兼容。

- Remove the desktop-side session `git.status` / `git.diff` for good (disabled since 0.32.6): the bridge no longer has any code that runs `git`, starts a process or reads files from a session folder. The phone now offers "Edits in this session", built only from the edit-tool calls in the conversation the phone has already loaded, with nothing needed from the computer. Older phone apps simply no longer show the old Changes entry on this version; older computers keep working with newer phone apps.

## 0.34.1

- AI 额度透传数据偏旧原因（`staleReason`）与 Codex 官方用量开关状态（`prefs.codexOfficialUsage`）：当 Codex 未开启电脑端官方用量或 Claude Code 仅读自 `claude-hud` / `statusline` 且数据偏旧时，手机端能直接说明原因并指引如何更新；README 补齐「AI 额度」能力说明。老版电脑与老版手机 App 照常兼容。

- Forward AI quota stale reasons (`staleReason`) and the desktop Codex official usage flag (`prefs.codexOfficialUsage`): when Codex is reading local rollout logs only or Claude Code comes from `claude-hud` / `statusline` and goes stale, the phone now explains why and how to refresh it; added AI quota to the README feature table. Older desktops and phone apps remain compatible.

## 0.34.0

- 代理正在跑时也能从手机「现在插话」：`control.sendPrompt` 多了可选参数 `steer: true`，手机桥原样转给电脑。电脑在支持的地方把消息直接送进代理自己的队列（Claude 桌面版按 ⌘⏎，跑在终端里的 Claude Code、Codex 照常回车排队），这一轮不停下；`control.capabilities` 在支持时多给 `canSteer: true`。等你批准时仍不插话。老版手机不带这个参数，照旧等这一轮结束再发。

- Talk to a running agent from the phone without waiting: `control.sendPrompt` takes an optional `steer: true`, which the bridge passes to the computer. Where it is supported the message goes straight into the agent's own queue (⌘Return in the Claude desktop app, a normal Return for Claude Code and Codex running in a terminal) without stopping the current turn, and `control.capabilities` adds `canSteer: true`. Nothing is slipped in while the agent waits for an approval. Older phones never send it and keep waiting for the turn to end.

## 0.33.0

- AI 额度支持真刷新、电脑端偏好同步与更精确的窗口提示：`agents.usage` 接受可选 `{ refresh: true }` 参数透传电脑端强制刷新，返回可选 `prefs`（预警阈值、已用/剩余显示口径、桌面隐藏代理清单）与代理级 `error` 错误码；额度预警按电脑端阈值判断，额度用完推送正文带上具体窗口或模型名称。老版电脑与老版手机 App 照常兼容。

- Real refresh, desktop preference sync, and window-specific alerts for AI usage: `agents.usage` now accepts optional `{ refresh: true }`, forwards optional desktop `prefs` (`warnPercent`, `show`, `hidden`) and provider-level `error` codes, aligns quota alert thresholds with desktop settings, and includes the specific window or model name in quota-exhausted push bodies. Older desktops and phone apps remain compatible.

## 0.32.7

- 剪贴板远控删除保护收藏条目（Q-66）：电脑端 `clipboard/v1` 的 `remove` 遇到收藏条目返回 `favorite`，手机桥转为明确的 `FAVORITE_PROTECTED` 错误码并提示先取消收藏后再删除（仅限制插件/手机通道，电脑岛上自己的删除行为不变）；老版电脑与老版手机 App 照常兼容。

- Protect favorited clipboard items from remote plugin removal (Q-66): translate desktop `clipboard/v1` `remove` error `favorite` into `FAVORITE_PROTECTED` so the phone asks the user to unfavorite an item before deleting it (island UI deletion is unchanged). Older desktops and phone apps remain compatible.

## 0.32.6

- 手机上的「查看改动」暂时关闭：电脑端不再提供 `git.status` / `git.diff`，手机 App 会自动隐藏「改动」入口。0.30.0 到 0.31.1 的这项功能有安全问题（特定仓库内容可让电脑读出不该给的文件，或执行仓库配置里的命令），修复已在代码里，等安全复审通过后再打开。请尽快更新到本版本。

- The phone's Changes view is switched off for now: the desktop no longer serves `git.status` / `git.diff`, and the phone app hides the entry automatically. Versions 0.30.0 to 0.31.1 of this feature had security issues (crafted repository content could make the desktop reveal files it should not, or run commands from repository configuration). The fixes are in the code and the view returns once the security review passes. Please update to this version.

## 0.32.5

- 再收紧手机只读查看会话改动（`git.status` / `git.diff`）：
  - 旧版 git 也不会执行仓库配置里的命令：环境固定 `GIT_ALLOW_PROTOCOL=none`（仓库里的 `protocol.file.allow=always` 压不过它），git 低于 2.44 或仓库是 partial clone 时不提供改动查看；
  - 仓库根等于 home、是 home 的祖先或文件系统根时不提供改动查看；
  - 未跟踪文件只有常见源码与文本类型才显示内容，其余返回新增的 `blocked: "untracked-type"`；已跟踪文件的改动不受限；
  - 敏感名单补 `.envrc`、shell 历史、`gh` / `rclone` / `gcloud` 配置、`.dev.vars`、`.s3cfg`、`.boto`、`kubeconfig`、`creds*`、钥匙串与浏览器登录库等明确的凭据；`application-*.yml`、`secrets.rs` 这类普通源码或配置名不一刀切；
  - 硬链接数大于 1 的普通文件不读内容；
  - 全局同时最多 2 个 git 请求、最多排队 8 个，超出返回 `BUSY`；子进程超时先 SIGTERM、再 SIGKILL 并强制结束等待；状态输出被截断时丢弃最后一个不完整条目。老版手机 App 遇到未知的 `blocked: "untracked-type"` 显示空内容提示，照常工作。

- Tighten the phone's read-only changes view (`git.status` / `git.diff`) further:
  - Repository-configured commands cannot run even under older git: the environment pins `GIT_ALLOW_PROTOCOL=none` (a repository's `protocol.file.allow=always` cannot override it), and git older than 2.44 or a partial clone disables the view;
  - A repository root equal to the home folder, one of its ancestors or a filesystem root disables the view;
  - Untracked files show content only for common source and text types; others return the new `blocked: "untracked-type"`; changes to tracked files are unaffected;
  - The sensitive list adds `.envrc`, shell history, `gh` / `rclone` / `gcloud` configs, `.dev.vars`, `.s3cfg`, `.boto`, `kubeconfig`, `creds*`, keychains and browser login stores; ordinary names such as `application-*.yml` or `secrets.rs` are deliberately not blanket-blocked;
  - Regular files with more than one hard link are never read;
  - At most 2 git requests run at once with a queue of 8, beyond that `BUSY` is returned; timed-out processes get SIGTERM, then SIGKILL, and the wait is always ended; a truncated status listing drops its last incomplete entry. Older phone apps show an empty-content notice for the unknown `blocked: "untracked-type"` and keep working.

## 0.32.4

- 按会话静音不再压掉「要审批」提醒（Q-61）：静音某条会话仅关闭「等你回复」「任务完成」「出错或额度用完」三类推送，会卡住代理的审批提醒照常发送（仍受「等你批准」总开关与当前正在查看该会话的前台抑制控制）；老版手机 App 与老版电脑端照常兼容。

- Keep approval alerts active for muted sessions (Q-61): per-session mute now suppresses only `attention`, `done`, and `error` pushes while still delivering `approval` alerts that block an agent (still respecting the per-computer approval switch and foreground active-session suppression). Older phone apps and desktops remain compatible.

## 0.32.3

- 加固会话附件上传授权、会话核验与并发/数量配额（Q-56）：
  - `control.uploadStart` / `control.uploadChunk` / `control.uploadDone` / `control.uploadCancel` 四个方法均须先通过电脑端「允许远程控制桌面」授权校验（与 `control.sendPrompt` 同一道判断），未开启时拒绝并返回既有原因码 `DESKTOP_CONTROL_NOT_GRANTED`；
  - `control.uploadStart` 在建目录和落盘前先核验目标 `(provider, sessionId)` 为电脑端当前已知会话（不存在时回 `NOT_FOUND`）；
  - 并发预占位堵住并行 `uploadStart` 绕过单设备未完成上传上限（3 个，0 字节同样计数）的竞态，并为单会话（50 个）与全电脑（200 个）补齐文件个数配额，0 字节文件同样计入配额。老版手机 App 与老版电脑端照常兼容。

- Harden session attachment upload authorization, session validation, and quotas (Q-56):
  - All four `control.upload*` methods now enforce the desktop "Allow remote control of the desktop" authorization gate (sharing the same check and `DESKTOP_CONTROL_NOT_GRANTED` error code as `control.sendPrompt`);
  - `control.uploadStart` verifies that `(provider, sessionId)` exists in the desktop's active `agents.sessions()` list before touching disk (returning `NOT_FOUND` otherwise);
  - Synchronously reserves per-device pending upload slots before async hashing to prevent parallel starts (including 0-byte uploads) from bypassing the 3-upload limit, and counts 0-byte files toward per-session (50 files) and total (200 files) attachment quotas. Older phone apps and desktops remain compatible.

## 0.32.2

- 收紧手机只读查看会话改动（`git.status` / `git.diff`）的读取范围（E113.19.32）：
  - 符号链接：路径上任何一级是符号链接一律拒绝；叶子是符号链接（未跟踪或已跟踪）不再读取目标内容，`git.diff` 返回新增的 `blocked: "symlink"`、`lines` 为空；读文件改用不跟随链接的方式打开并核对打开的是校验过的普通文件，真实路径必须在仓库内、不落在 `.git` 内并再过一遍敏感名单；
  - 外部程序与联网：git 环境固定 `GIT_NO_LAZY_FETCH=1`，并加 `-c protocol.allow=never`、`core.alternateRefsCommand=`、`gpg.*.program=`，partial clone 缺对象时不再触发 `remote.*.uploadpack` 等外部程序；
  - 字面路径：所有带路径的调用加 `--literal-pathspecs`，路径不得以 `:` 开头或含 `.git` 段，文件名里的 `*`、`[ab]` 不会再扩大 diff 范围；
  - 仓库根：只认会话目录向上第一个 `.git` 目录，且 `--absolute-git-dir` 必须等于 `<根>/.git`、`core.worktree` 未设置；`.git` 是文件的 `git worktree` 与子模块里的会话、被重定向工作区的仓库不再显示「改动」入口（有意取舍）；
  - Windows：git 以从 `PATH` 解析的绝对路径启动（忽略空项、相对项与仓库内的结果），子进程工作目录用系统临时目录并配合 `git -C`，仓库里放 `git.exe` 不会再被执行；找不到 git 时功能不可用；
  - 敏感名单补 `.kube/config`、`.docker/config.json`、`*.tfstate*`、`*.tfvars`、`.yarnrc.yml`、`id_rsa` / `id_ed25519` 等带任意后缀的私钥名，以及 `.bak` / `.old` 等备份后缀。老版手机 App 遇到未知的 `blocked: "symlink"` 显示空内容提示，照常工作。

- Tighten what the phone's read-only changes view (`git.status` / `git.diff`) can read (E113.19.32):
  - Symlinks: a symlink anywhere on the path is rejected; a symlink leaf (untracked or tracked) no longer has its target read and `git.diff` returns the new `blocked: "symlink"` with empty `lines`; files are opened without following links and verified to be the checked regular file, and the real path must stay inside the repository, outside `.git`, and pass the sensitive-name list again;
  - External programs and network: the git environment pins `GIT_NO_LAZY_FETCH=1` and adds `-c protocol.allow=never`, `core.alternateRefsCommand=` and `gpg.*.program=`, so missing objects in a partial clone can no longer trigger `remote.*.uploadpack` or other programs;
  - Literal paths: every call that takes a path uses `--literal-pathspecs`, paths may not start with `:` or contain a `.git` segment, and file names with `*` or `[ab]` can no longer widen a diff;
  - Repository root: only the first `.git` directory found above the session directory counts, `--absolute-git-dir` must equal `<root>/.git` and `core.worktree` must be unset; sessions inside `git worktree` checkouts and submodules (where `.git` is a file) and repositories with a redirected worktree no longer show the Changes entry (deliberate trade-off);
  - Windows: git is launched by an absolute path resolved from `PATH` (empty, relative and in-repository entries are ignored) with the system temp folder as its working directory plus `git -C`, so a `git.exe` planted in a repository is never run; without git the feature is unavailable;
  - The sensitive-name list now also covers `.kube/config`, `.docker/config.json`, `*.tfstate*`, `.tfvars`, `.yarnrc.yml`, private-key names such as `id_rsa` / `id_ed25519` with any suffix, and `.bak` / `.old` style backups. Older phone apps show an empty-content notice for the unknown `blocked: "symlink"` and keep working.

## 0.32.1

- 电脑端会话附件落盘扩展名改为安全白名单（Q-55）：仅放行常见图片、PDF 与非可执行纯文本/数据类扩展名（如 `.png` / `.jpg` / `.pdf` / `.txt` / `.md` / `.json` / `.log` 等），其余扩展名（如 `.exe` / `.bat` / `.ps1` / `.lnk` / `.sh` / `.svg` / `.html` 等）或无扩展名文件一律改以 `.bin` 落盘；老版手机 App 与老版电脑端照常兼容。

- Allowlist disk extensions for desktop session attachments (Q-55): only safe image, PDF, and plain-text/data extensions (such as `.png`, `.jpg`, `.pdf`, `.txt`, `.md`, `.json`, `.log`) are preserved on disk, while all other extensions (such as `.exe`, `.bat`, `.ps1`, `.lnk`, `.sh`, `.svg`, `.html`) or extensionless files are written as `.bin`. Older phone apps and desktops remain compatible.

## 0.32.0

- 上报电脑端实际防休眠状态并下发局域网唤醒准备字段（E113.19.33）：
  - `desktop.about` 新增可选字段 `keepAwakeActive`（读取桌面 `system-control/v1.keepAwakeStatus()`），并订阅 `system-control/v1` 的 `keepAwake` 变化事件去重推送可选事件 `desktop.keepAwake`（`{ active, agentActive?, manualActive? }`），让手机电脑页实时显示「保持唤醒中」标记；
  - 配对码（可选 `wk`）与握手 `welcome`（可选 `wake`）附带电脑私有局域网网卡的 MAC 与定向广播 IPv4（最多 4 项，过滤回环与虚拟网卡），供手机保存并为后续原生包接入局域网唤醒做准备；
  - 澄清设置里「手机连着时不让电脑休眠」与电脑端「设置 → AI Agent → 防休眠」的关系。老版手机 App 与老版浮屿照常兼容。

- Report live desktop keep-awake status and share Wake-on-LAN targets (E113.19.33):
  - `desktop.about` now includes optional `keepAwakeActive` (read from `system-control/v1.keepAwakeStatus()`) and forwards deduplicated optional `desktop.keepAwake` events (`{ active, agentActive?, manualActive? }`) when `system-control/v1` reports keep-awake changes, enabling the "Staying awake" badge on the mobile Computer tab;
  - Pairing codes (optional `wk`) and handshake `welcome` payloads (optional `wake`) include up to 4 validated LAN NIC `{ mac, broadcast }` targets (excluding loopback/virtual adapters) so the phone can store them for future native Wake-on-LAN support;
  - Clarified the difference between the bridge's always-while-connected switch and desktop Settings → AI Agent → Keep awake. Older phone apps and older Fuyu builds remain fully compatible.

## 0.31.1

- 加固手机只读查看 Git 改动（`git.status` / `git.diff`）的外部命令防护（E113.19.32）：
  - 在调用 `git status` / `git diff` 前以同一套只读安全参数枚举所有生效过滤器（含本地、工作树、全局如 `git-lfs` 及 `include`/`includeIf` 引入的配置），严格校验过滤器名后逐一禁用 `clean` / `smudge` / `process` 并设 `required=false`（配置异常或非法过滤器名直接 fail-closed）；
  - 补齐 `core.attributesFile=`、`core.sshCommand=`、`core.editor=`、`core.askPass=`、`diff.ignoreSubmodules=all`、`status.submoduleSummary=false`、`--ignore-submodules=all` 与 `GIT_ATTR_NOSYSTEM=1`，防止外部属性文件或子模块内过滤器被触发；
  - 对带 `filter` 属性的文件仅返回文件名与可选标记 `filtered: true` / `blocked: "filtered"`（不传正文、不计失真增删行数）。老版手机 App 忽略新增可选字段并安全退回空内容提示，照常工作。

- Harden read-only Git inspection (`git.status` / `git.diff`) against repository-configured command execution (E113.19.32):
  - Enumerates all active Git filters (local, worktree, global such as `git-lfs`, and `include`/`includeIf` configs) under the same read-only safety flags, strictly validates filter names (failing closed on config errors or unsafe names), and overrides `clean`, `smudge`, `process`, and `required=false` on every `status`/`diff` call;
  - Adds `core.attributesFile=`, `core.sshCommand=`, `core.editor=`, `core.askPass=`, `diff.ignoreSubmodules=all`, `status.submoduleSummary=false`, `--ignore-submodules=all`, and `GIT_ATTR_NOSYSTEM=1` to block external attributes files and submodule recursion;
  - Marks filtered files with optional `filtered: true` in `git.status` and returns `blocked: "filtered"` with empty diff lines in `git.diff` instead of raw unfiltered content. Older phone apps ignore the new optional fields and fall back safely.

## 0.31.0

- 透传电脑端其余代理用量、余额数据与会话失败原因码：`agents.usage` 支持透传桌面 `agents/v1` 新增缓存的 Antigravity、Cursor、GLM、Kimi 窗口用量以及 WorkBuddy、DeepSeek Harness、OpenRouter、New API、Sub2API 的可选 `balance` 余额结构（含钱包余额与积分消耗，无数据时照旧省略空壳，余额变化同样触发 `agents.usageChanged`）；`agents.sessions` 原样透传桌面新增的可选 `failureReason` 字段（`quota` / `rateLimit` / `network` / `stopped` / `other`）。老版浮屿和老版手机 App 均照常工作。

- Forward additional desktop usage providers, balance data, and session failure reasons: `agents.usage` now forwards cached Antigravity, Cursor, GLM, and Kimi quota windows plus optional `balance` wallets/credits for WorkBuddy, DeepSeek Harness, OpenRouter, New API, and Sub2API (still omitting empty shells and emitting `agents.usageChanged` on balance updates); `agents.sessions` passes through the optional `failureReason` (`quota`, `rateLimit`, `network`, `stopped`, `other`) when present. Older Fuyu builds and older phone apps continue working seamlessly.

## 0.30.0

- 支持在手机会话页只读查看当前仓库的文件改动与红绿对照（E113.19.32）：
  - 新增可选只读方法 `git.status({ provider, sessionId })` 与 `git.diff({ provider, sessionId, path, cursor?, maxLines? })`（只读档位可用，不提供提交、推送、还原）；
  - 严格仅由电脑端从 `agents/v1.sessions()` 解析已知本地会话目录（忽略手机传入目录，远程会话返回非仓库），拒绝绝对路径、`..`、反斜杠、空字节、符号链接跳出仓库及未改动文件；
  - 使用 `node:child_process` 参数数组（不经 shell）固定调用只读 `git` 子命令，始终禁用外置 diff、textconv、钩子与 fsmonitor 并清理环境变量，设 5 秒超时与输出字节上限；
  - 对 `.env`、私钥、证书与密钥配置文件仅返回文件名和增删行数（`blocked: "sensitive"`，不传正文），二进制与超过 512 KiB 的超大文件返回明确标记，普通文本改动按行分段返回。老版手机 App 与老版电脑端照常兼容。

- Read-only repository changes and diff viewer for phone sessions (E113.19.32):
  - Added optional read-only methods `git.status({ provider, sessionId })` and `git.diff({ provider, sessionId, path, cursor?, maxLines? })` (available at read-only level, no commit/push/revert);
  - Resolves session working directories strictly on the desktop via `agents/v1.sessions()` (ignoring phone-supplied paths and treating remote sessions as non-repos), rejecting absolute paths, `..`, backslashes, NUL bytes, symlinks escaping the repo root, and untouched files;
  - Invokes fixed read-only `git` subcommands via `node:child_process` argument arrays without a shell, always disabling ext-diff, textconv, hooks, and fsmonitor with a sanitized environment, 5 s timeout, and strict output caps;
  - Withholds contents of `.env`, private keys, certificates, and secret config files (`blocked: "sensitive"`, returning only path and line counts), flags binary and oversized (> 512 KiB) files, and paginates text diffs by line range. Older phone apps and older desktops remain fully compatible.

## 0.29.0

- 推送分类扩为四类（等你批准、等你回复、任务完成、出错或额度用完），新增按会话静音、正在看的会话不重复提醒与短时间状态变化合并：
  - `push.register` 支持四类 `kinds`（`approval` / `attention` / `done` / `error`）及可选 `mutedSessions`、`prefsVersion`；新增轻量方法 `push.setPrefs` 同步开关与静音名单（不重签推送网关凭据）；`push.presence` 新增可选 `viewing` 上报手机当前正在看的会话；
  - 接入 `Runtime.onQuotaAlert`，仅在有已注册且开启 `error` 推送的手机时监听额度用完（`exhausted`）事件并发送加密提醒（无此类设备时零空转）；
  - 同一会话 1.5 秒内的多次状态变化合并为最新一条，15 秒冷却期内使用不透明随机 `collapseId` 静默更新不连响；所有推送继续走端到端加密与盲服务器固定文案；
  - 修复推送标题里代理名映射不全露出内部标识的问题（Q-28），直接与电脑端共用代理显示名列表。老版手机 App 与老版电脑端照常兼容。

- Four push alert categories (approval, waiting for reply, finished, error / quota reached), per-session mute, active-session suppression, and burst coalescing:
  - `push.register` now supports all four `kinds` (`approval`, `attention`, `done`, `error`) plus optional `mutedSessions` and `prefsVersion`; added lightweight `push.setPrefs` to sync switches and muted sessions without re-granting at the push gateway; `push.presence` accepts optional `viewing` for the session currently open on the phone;
  - Wired `Runtime.onQuotaAlert` so `exhausted` quota alerts send encrypted `error` pushes (only subscribed while at least one registered phone has `error` enabled, zero idle polling otherwise);
  - Coalesces rapid per-session transitions within 1.5 s and downgrades repeat alerts within a 15 s cooldown to silent updates under an opaque random `collapseId`, keeping all content end-to-end encrypted behind fixed server copy;
  - Fixed missing provider display names in push titles (Q-28) by sharing the desktop agent name registry. Older phone apps and older desktops remain fully compatible.

## 0.28.0

- 支持手机端查看 AI 用量与额度，并推送额度快用完 / 已用完事件：新增可选只读方法 `agents.usage`（转发电脑端 `agents/v1.usage()`，规范化 5 小时 / 每周 / 模型已用比例与刷新时间，过滤过期窗口与无数据代理空壳），新增可选事件 `agents.usageChanged` 与 `agents.quotaAlert`（达到 80% 发 `low`、100% 发 `exhausted`，按重置周期去重，供后续 E113.19.23 推送分类接入）。老版浮屿缺少该方法时自动返回空清单，老版手机 App 忽略新方法与事件，双方照常工作。

- View AI quota and usage on the phone with low/exhausted events: added optional read-only `agents.usage` (forwarding desktop `agents/v1.usage()` with normalized 5-hour / weekly / model percentages and reset times while dropping expired windows and agents without data) plus optional `agents.usageChanged` and `agents.quotaAlert` events (`low` at 80%, `exhausted` at 100%, deduplicated per reset window for upcoming push-category alerts). Older Fuyu builds return an empty list and older phone apps ignore the new method and events.

## 0.27.0

- 支持手机端输入框斜杠命令清单：新增可选方法 `control.slashCommands({ provider, sessionId })`，按会话调用电脑端 `agents.control/v1.slashCommands` 返回该代理可用的命令名与一句说明（目前支持 Claude Code 的内置常用命令及项目与用户 `.claude/commands` 下自定义命令的名称与首行说明，跳过符号链接且不读正文；其他代理返回空清单）。老版浮屿不支持该方法时自动回退为空清单，老版手机 App 忽略新方法，双方照常工作。

- Slash command list for the mobile composer: added optional `control.slashCommands({ provider, sessionId })` forwarding to desktop `agents.control/v1.slashCommands` (currently returns Claude Code built-in commands plus project and user `.claude/commands` names and first-line descriptions without reading file bodies or following symlinks; other agents return an empty list). Older Fuyu builds gracefully return an empty list and older phone apps ignore the new method.

## 0.26.0

- 支持在手机会话输入栏发送图片、截图和文件给电脑端代理：新增分块上传方法 `control.uploadStart` / `control.uploadChunk` / `control.uploadDone` / `control.uploadCancel`（并在 `desktop.about.features` 声明 `control.attachments`），文件按会话哈希分目录落盘到插件数据目录的 `session-attachments/`，由电脑端重新生成安全文件名、限制单文件（直连 20 MiB / 中继 5 MiB）与单会话 50 MiB / 全局 200 MiB 配额、每 15 分钟清理超过 24 小时的过期文件；`control.sendPrompt` 新增可选 `attachments` 引用，核对设备与会话归属后将电脑端绝对路径按行附加到 prompt 末尾。老版手机 App 与老版浮屿照常工作。

- Send images, screenshots, and files to agents from the phone session composer: added chunked upload methods `control.uploadStart`, `control.uploadChunk`, `control.uploadDone`, and `control.uploadCancel` (advertised via `control.attachments` in `desktop.about.features`), storing files under per-session hashed subdirectories in the plugin's `session-attachments/` data folder with computer-generated safe filenames, per-file limits (20 MiB direct / 5 MiB relay), 50 MiB per-session / 200 MiB total quotas, and 24-hour TTL cleanup every 15 minutes; `control.sendPrompt` accepts optional `attachments` references, verifies device and session ownership, and appends absolute desktop paths line by line. Older phone apps and older Fuyu builds continue to work as before.

## 0.25.1

- AI 提问的锁屏推送正文现在直接显示第一道问题本身（优先读取归一后的 `questions` 第一题，也兼容老版浮屿从 `toolInput.questions` 读取，并照常对密钥类内容脱敏），没有问题文本时提示「点开回答」，不再只显示 `AskUserQuestion`。老版手机 App 和老版浮屿照常工作。

- Lock-screen notifications for AI questions now show the first question prompt itself (reading normalized `questions` first and falling back to `toolInput.questions` on older Fuyu builds, with the usual secret redaction) instead of only showing `AskUserQuestion`, falling back to "Tap to answer" when no prompt text is available. Older phone apps and older Fuyu builds continue to work as before.

## 0.25.0

- 不能从手机回复时会给出具体原因码，电脑锁屏或解锁时会通知手机自动补发排队消息。`control.capabilities` 新增可选字段 `reasonCode`（「允许远程控制桌面」关着时给 `DESKTOP_CONTROL_NOT_GRANTED`，也会原样透传桌面端给出的 `SCREEN_LOCKED`、`NO_ACCESSIBILITY`、`NEEDS_IDE_EXTENSION`、`UNSUPPORTED`、`NO_CONTROL_CHANNEL` 等原因码；宿主机缺少控制服务时给 `DESKTOP_TOO_OLD`）。可选订阅 `system-context/v1` 的 `lock` 事件，向已连接手机转发 `desktop.lock`（`{ locked }`），让锁屏期间排队的消息在电脑解锁后立即按顺序补发。老版手机 App 和老版浮屿照常工作。

- Sessions that cannot take phone replies now carry a structured `reasonCode`, and lock/unlock changes are forwarded so queued messages send automatically on unlock. `control.capabilities` adds optional `reasonCode` (`DESKTOP_CONTROL_NOT_GRANTED` when **Allow remote control of the desktop** is off, passing through desktop reasons such as `SCREEN_LOCKED`, `NO_ACCESSIBILITY`, `NEEDS_IDE_EXTENSION`, `UNSUPPORTED`, and `NO_CONTROL_CHANNEL`, or `DESKTOP_TOO_OLD` if the host lacks the control service). Optionally subscribes to `system-context/v1` `lock` events and emits `desktop.lock` (`{ locked }`) to connected phones. Older phone apps and older Fuyu builds continue to work as before.

## 0.24.1

- 剪贴板发图配合电脑端大图等比缩小：`imagePut` / `imagePutDone` 允许单边超过 4096 像素（上限 16384 像素且总像素不超过 6400 万，防止解压炸弹）的 PNG/JPEG 交给新版浮屿电脑端 `clipboard/v1.copyImage` 自动等比缩小到长边 ≤ 4096 像素并回传实际写入尺寸；老版电脑端或老版手机 App 照常使用。

- Proportional downscaling handoff for large clipboard photos: `imagePut` / `imagePutDone` now accepts PNG/JPEG images over 4096 px per side (capped at 16384 px and 64 megapixels against decompression bombs) so desktop `clipboard/v1.copyImage` scales the longest side down to ≤ 4096 px and returns the stored dimensions; older desktops and older phone apps keep working as before.

## 0.24.0

- 剪贴板支持单条收藏、取消收藏与删除：`builtin:clipboard` 面板新增可写档方法 `setFavorite({ id, favorite })` 与 `remove({ id })`，并转发桌面 `clipboard/v1` 的 `changed` 事件以便电脑端收藏或删除后手机端同步刷新。只读档位下协议层拒绝写操作并记审计；敏感或不存在的条目返回 `NOT_FOUND`；电脑端 `clipboard/v1` 尚未提供对应方法时返回 `UNSUPPORTED`，老版手机 App 照常使用。

- Favorite, unfavorite, and delete clipboard items from the phone: added write-level `setFavorite({ id, favorite })` and `remove({ id })` methods on `builtin:clipboard`, and forwarded `clipboard/v1` `changed` events so desktop-side edits sync to watching phones. Refused and audited under read-only grant; sensitive or missing entries return `NOT_FOUND`; older desktops without the underlying `clipboard/v1` methods return `UNSUPPORTED`; older phone apps keep working as before.

## 0.23.0

- 剪贴板支持手机发图片到电脑：在 `builtin:clipboard` 面板新增可写档分块上传方法 `imagePut` / `imagePutChunk` / `imagePutDone` / `imagePutCancel`（局域网 / Tailscale 上限 20 MB、中继上限 5 MB，校验 PNG/JPEG 魔数与长边 ≤ 4096 像素，只读档位拒绝并记审计）；`history` 新增可选 `maxImageBytes` 返回当前链路的图片大小上限。电脑端 `clipboard/v1` 尚未提供 `copyImage` 时返回 `UNSUPPORTED`，老版手机 App 照常使用。

- Send images from phone to computer clipboard: added write-level chunked upload methods `imagePut`, `imagePutChunk`, `imagePutDone`, and `imagePutCancel` on `builtin:clipboard` (20 MB over LAN/Tailscale, 5 MB over relay; validates PNG/JPEG signatures and ≤ 4096 px max side; refused and audited under read-only grant), plus optional `maxImageBytes` on `history`. Returns `UNSUPPORTED` if the desktop's `clipboard/v1` does not yet expose `copyImage`; older phone apps continue working as before.

## 0.22.2

- 清单声明「读取 AI 会话内容」权限（`agents:transcript`）：浮屿从这一版起要求第三方插件声明并经用户授权才能读 AI 会话全文；手机远控照旧直接可用，不用另外授权，插件详情里会列出它会读 AI 会话。

- The manifest now declares the **Read AI conversations** permission (`agents:transcript`). Fuyu now requires third-party plugins to declare it and get the user's approval before reading full AI conversations; the phone remote keeps working without a separate approval, and its plugin details now list that it reads AI conversations.

## 0.22.1

- 诊断信息带版本号：`desktop.about` 新增可选字段 `desktopVersion`（浮屿电脑端版本）和 `bridgeVersion`（手机远控插件版本），供手机端连接诊断页复制问题排查信息时读取；老版手机 App 忽略新字段，照常使用。

- Version metadata for diagnostics: `desktop.about` now returns optional `desktopVersion` (Fuyu desktop version) and `bridgeVersion` (Phone remote plugin version) for the mobile diagnostics copy action; older phone apps ignore the extra fields and keep working as before.

## 0.22.0

- 手机上可以直接回答 AI 提问：当电脑上的 Claude Code、OpenCode、MiMo 或 ZCode 提出选项问题时，手机桥会把每题的标题、问题、选项与说明、单选/多选和是否允许自填透传给手机；手机提交回答（`approvals.decide` 的 `decision: "answer"` 与 `answers`）后走电脑端原有回答路径回写，并与「允许」同受插件授权档位、限速与审计约束。没有归一结构或连着老版浮屿时不下发结构，手机自动退回「请在电脑上回答」；老版手机 App 照常能用。

- Answer AI questions directly from your phone: when Claude Code, OpenCode, MiMo, or ZCode asks a structured question on the computer, the bridge forwards each question's header, prompt, options and descriptions, single/multi-select mode, and custom-answer support; submitting `decision: "answer"` with `answers` over `approvals.decide` routes through the desktop's existing answer path under the same approval grant level, rate limit, and audit checks as allowing a command. Older Fuyu builds or unnormalized agents omit the structure and fall back to answering on the computer, and older phone apps keep working as before.

## 0.21.0

- 手机能回复 Claude 桌面版里的会话（只在 Mac 上）：需要先在设置里打开「允许远程控制桌面」。发消息时浮屿会把 Claude 窗口拉到前台、切到那条会话，核对输入框是空的、确实是这条会话后才粘贴并回车，再从会话记录确认 Claude 开始处理；任何一步对不上就不发，并告诉手机原因。剪贴板原来的内容会还原。开关开着时，老版手机 App 也能回复这类会话（手机桥替它表示同意拉前台）。没打开这个开关时，`control.capabilities` 对这类会话回 `canSendPrompt: false` 加 `needsDesktopControl: true`，手机会写明去哪里打开。

- The phone can reply to sessions running in the Claude desktop app (Mac only) once **Allow remote control of the desktop** is on. Fuyu brings Claude to the front, opens that session, checks the prompt box is empty and belongs to it, pastes and presses Return, then confirms in the session log that Claude started; if any step does not match, nothing is sent and the phone is told why. The clipboard is restored afterwards. With the switch on, older phone apps can reply to these sessions too (the bridge gives the consent on their behalf). With the switch off, `control.capabilities` answers `canSendPrompt: false` with `needsDesktopControl: true` for these sessions so the phone can say where to turn it on.

## 0.20.1

- 连接、设备列表与提醒细节加固：配对二维码每次使用独立的一次性中继连接通道，配完、作废或 5 分钟到期后自动收起；吊销或取消配对某台手机后，电脑会平滑切换到新的中继通道，同时在过渡期（最长 30 天）继续招呼还没来得及同步的其余已配对手机，无论当时在线还是离线都不会失联，超过过渡期后回到同一 Wi‑Fi 也会自动同步。已配对设备列表现在显示每台手机的固定短编号，手机改名后电脑上仍保留配对时的原名记录；调用插件权限与审计服务 `mobile-grants/v1` 时同步传入不可变 `deviceId`，面板操作限速和包大小按当前这条请求的实际连接通道判定。发往锁屏提醒的命令与回复摘要会自动把常见密钥、令牌、`Authorization` 头和网址里的凭据打码成 `[REDACTED]`，打开手机 App 后查看审批或会话全文不受影响。新的中继通道先存好才会启用，存不进去就继续用原来的，重启后手机不会失联。电脑时间和中继差了 5 分钟以上时，设置里会直接写明「电脑时间不准」。同一网络里有人发来写坏的请求地址时，手机远控会直接拒绝，不再因此停用。老版手机 App、老版浮屿和已有的自建中继照常能用。

- Stronger relay channels, clearer device identity, and masked alert previews: each pairing QR code now uses a one-time relay channel that closes as soon as pairing finishes, is discarded, or expires after 5 minutes; revoking or unpairing a phone smoothly moves the computer to a fresh relay channel while keeping the previous channel open during a transition window (up to 30 days) until every remaining paired phone—online or offline—syncs the new address, with automatic recovery on the same Wi-Fi afterwards. Paired devices in settings now show each phone's fixed short ID and keep its original paired name when renamed; calls to `mobile-grants/v1` include the immutable `deviceId`, and surface limits follow the actual link of each request. Lock-screen alert previews now mask common API keys, tokens, `Authorization` headers, and credentials in URLs as `[REDACTED]` while leaving the full text inside the unlocked app untouched. A new relay channel is used only once it has been saved; if it cannot be saved the current one stays, so phones are not lost after a restart. If the computer's clock is more than 5 minutes off from the relay, settings now say so. Malformed request addresses sent by anyone on the same network are refused instead of stopping phone remote. Older phone apps, older Fuyu builds, and existing self-hosted relays continue to work.

## 0.19.0

- 为官方托管中继和官方推送网关做好准备：设置里的「中继」和「推送网关」多了「官方托管」一档，选了以后手机和电脑经浮屿官方服务器转发，内容仍用你和手机之间的密钥加密，服务器看不到内容；随时可以改成自建或不用。官方地址还没开放，开放之前设置界面和以前完全一样，已有的设置不变。连不上官方中继时，局域网和 Tailscale 直连不受影响。新增配置项 `pushMode`（`off` / `hosted` / `custom`），`relayMode` 多了 `hosted`；老配置里填了推送网关的自动算「自建」，没填的算「不用」。

- Groundwork for the official hosted relay and push gateway: **Relay** and **Push gateway** in settings gain a "Fuyu hosted" choice. With it the phone and computer talk through Fuyu's servers, with the content still encrypted by keys only the two of them hold, so the servers cannot read it; you can switch to your own or turn it off at any time. The official address is not open yet, so until it is the settings look exactly as before and existing settings are unchanged. If the official relay cannot be reached, direct LAN and Tailscale links are unaffected. New setting `pushMode` (`off` / `hosted` / `custom`) and `relayMode` gains `hosted`; an older config with a push gateway entered counts as "custom", one without counts as "off".

## 0.18.0

- 手机上能看到回复边写边显示，也能把很长的会话一直往前翻到头。从手机发消息给 Claude Code 时，回复会逐段出现在手机上（只推手机正打开的那个会话，每秒最多约 10 次，密钥已打码），写完后由正式消息接管；会话很长时，「加载更早」可以一页一页往前翻，不再只能点一次。`desktop.about` 多了 `features`（`transcript.before`、`transcript.stream`）；`transcript.tail` 多了可选参数 `before`；新增手机事件 `transcript.stream`。老手机不认识这些就照旧，新手机连老版浮屿时也退回原来的样子。需要新版浮屿和新版手机 App。

- Replies now appear on the phone while they are still being written, and very long sessions can be paged back to the very first message. When a message is sent from the phone to Claude Code, the reply shows up piece by piece (only for the session open on the phone, at most about 10 updates a second, secrets masked) and the finished message takes over; in long sessions "Load earlier" pages back one screen at a time instead of working once. `desktop.about` gains `features` (`transcript.before`, `transcript.stream`), `transcript.tail` gains an optional `before`, and the phone gets a new `transcript.stream` event. Older phones ignore all of it, and a new phone on an older Fuyu behaves as before. Needs a newer Fuyu and the new phone app.

## 0.17.0

- 补发漏掉的审批提醒：审批到达时如果手机正开着 App（所以没发提醒），随后手机把 App 切到后台、或连接断开，这时仍在等你批准的审批会补发一次锁屏提醒；补发前会再确认这条审批还在等，已经提醒过的不会重复发。

- Catch-up alerts: an approval that arrived while the phone had the app open (so no alert went out) is now sent once the phone reports it moved to the background or the connection drops, as long as the approval is still waiting. Approvals that were already alerted are never sent twice.

## 0.16.0

- 手机端取消配对同步移除：新增 `device.unpair` 方法，手机点「取消配对」时同步把这台手机从电脑的已配对列表里删掉、作废它的推送登记并断开当前连接；调用者只能移除自己那台手机，无法移除其他已配对设备。

- Sync unpair from the phone: added `device.unpair` so unpairing on the phone also removes that phone from the computer's paired list, revokes its push registration, and closes the current connection. A caller can only remove itself and never another paired phone.

## 0.15.0

- 锁屏提醒：设置里填了「推送网关」后，App 被系统关掉或在后台时，电脑上来了审批、会话做完或出错，手机锁屏上会有提醒（三类可以在手机上分别关，手机开着 App 时不发）。同一条审批只提醒一次，在电脑上处理掉后锁屏上那条换成「已处理」。内容用配对密钥加密，网关只看得到固定文案。新增手机方法 `push.register`、`push.unregister`、`push.status`、`push.presence`；老手机不调就和以前一样。需要新版手机 App 和打开了推送的中继。

- Lock screen alerts: with a **Push gateway** set, approvals, finished turns and errors on the computer reach the phone's lock screen while the app is closed or in the background (each kind can be turned off on the phone; nothing is sent while the app is open). Each approval alerts once, and once handled on the computer the lock screen entry is replaced with "handled". Contents are encrypted with the pairing keys; the gateway sees only fixed text. New phone methods `push.register`, `push.unregister`, `push.status` and `push.presence`; older phones that never call them work as before. Needs the new phone app and a relay with push turned on.

## 0.14.0

- 审批支持按会话放行（`"allowSession"`）：仅当电脑上的浮屿支持且你在插件详情里给「手机远控」打开了「允许按会话放行和拒绝」这一档时，手机桥才把电脑给出的窄范围说明 `sessionAllow` 发给手机；手机提交「本会话都允许」时必须带回看到的范围标识 `sessionAllowId`，待审项已变化或范围对不上时直接拒绝（`SCOPE_MISMATCH`）。连着老版浮屿或仍停留在原有授权档位时，不向手机下发该选项，原有单次允许与拒绝不变。

- Approvals support session-scoped allow (`"allowSession"`): only when Fuyu on the computer supports it and you explicitly switch Phone remote to the "allow for session and deny" grant does the bridge forward the computer's narrow `sessionAllow` scope to the phone; a session-wide decision must carry back the exact `sessionAllowId` shown on the phone and is rejected with `SCOPE_MISMATCH` if the active request changed. Older Fuyu builds and existing grants never expose the option, keeping single-approval behavior unchanged.

## 0.13.0

- 手机卡片与视图桥统一迁入 `fuyu-view/v1`：第三方插件的视图命令（`metric` / `list` / `controls` / `grid` / `detail` / `form` / `stack`）与 `fuyu.mobile/v1` 注册面板均通过能力矩阵透明适配到手机端，不再对 `grid`、`detail`、`form` 报错拒显，同时保留旧版 `card` 字段兼容老版本手机 App。

- Converge phone cards and view bridges onto `fuyu-view/v1`: plugin view commands (`metric`, `list`, `controls`, `grid`, `detail`, `form`, `stack`) and `fuyu.mobile/v1` surfaces now adapt transparently through the mobile capability profile instead of rejecting `grid`/`detail`/`form`, while keeping the legacy `card` field for older phone apps.

## 0.12.0

- 手机连着时，插件会告诉浮屿「现在有人能批准」。关掉岛窗口后，只有手机真的连着、并且你给了这个插件「允许和拒绝」的授权，AI 的审批才继续等手机回答；手机一断开就立刻交回终端，不让 AI 干等。需要新版浮屿；老版本照旧。

- While a phone is connected, the plugin tells Fuyu that someone can answer approvals. With the island closed, an AI agent's approval only keeps waiting for the phone if it is really connected and you gave this plugin the "allow and deny" grant; as soon as the phone disconnects, the approval goes back to the terminal instead of leaving the agent waiting. Needs a newer Fuyu; older versions behave as before.

## 0.11.0

- 插件卡片和声明式视图对齐：第三方插件在清单面板里写 `view: "<命令 id>"`，就能把自己一条「视图命令」的列表直接显示成手机上的列表卡片，条目的主动作（可写档，标了「危险」的算控制档）在手机上点一下就执行，不用再写一份手机卡片。卡片多了「更新于 x 分钟前」，超过 `staleAfterMs`（默认 10 分钟）变灰；手机下拉刷新会调插件声明的 `refresh`；列表卡片条目可带固定图标名；超过 5 条时手机能整页「查看全部」。需要新版手机 App 才显示这些，老手机忽略新字段；需要新版浮屿的 `commands/v1` 视图（没有时视图面板显示更新失败）。

- Plugin cards line up with declarative views: a third-party plugin can write `view: "<command id>"` on a manifest surface and its view command's list is shown on the phone as a list card; each item's main action runs from the phone (write level, or control level when marked destructive), so authors no longer write a second phone card. Cards also show "updated x min ago" and grey out after `staleAfterMs` (10 minutes by default), pull-to-refresh calls the plugin's declared `refresh`, list items can carry a fixed icon name, and lists over five items open a full page. Needs the new phone app to show these (older phones ignore the new fields) and a Fuyu with `commands/v1` views (without it, view surfaces report an error).

## 0.10.0

- 手机发消息可以带一个编号：同一条消息因为断线重发，电脑上只执行一次（记最近 500 条、24 小时）。配合新版手机 App 的离线排队：没连上时消息先排队，连上后按顺序发出；App 被杀掉重启后，没发出去的消息要点一下才发。不带编号的老手机照旧能用。

- A phone can now tag each message with an id, so a message resent after a dropped connection runs only once on the computer (the last 500 ids are remembered for 24 hours). This backs the new phone app's offline queue: messages wait while disconnected and go out in order once connected, and after the app is killed and reopened, unsent messages need a tap before they go. Older phones that send no id keep working.

## 0.9.0

- 手机会话列表多了几样：最后一条回复的一行摘要、运行中的会话「运行 N 分钟」、每个会话等你批准的条数（审批来了或处理完，列表马上刷新）。工具调用带上电脑会话记录里有的结构化信息：改文件的路径和改前改后（或补丁）、加减行数、命令的退出码和耗时；记录里没有的不给。新增只读的「取完整输出」：工具输出被截断时，手机可以把整段取回来，局域网和 Tailscale 最多 256 KB，走中继最多 32 KB。都是可选字段，老手机照常能用。需要新版浮屿（老版本没有这些字段，取完整输出会报错）。

- The phone's session list shows more: a one-line summary of the last reply, "Running N min" for running sessions, and how many approvals each session is waiting on (the list refreshes as approvals arrive or close). Tool calls carry whatever structured data the computer's session record has: the edited file with its before and after (or patch), lines added and removed, and a command's exit code and duration; nothing is guessed. A new read-only "fetch full output" lets the phone get a truncated tool output in full, up to 256 KB over the local network or Tailscale and 32 KB over the relay. All new fields are optional, so older phones keep working. Needs a newer Fuyu (older versions lack these fields and fetching full output fails).

## 0.8.0

- 新增手机「桌面视图」：手机上看电脑窗口的截图，点图上框出来的按钮、输入框，或从元素列表里选，在电脑上执行；界面变了会自动重新识别。只在手机看的时候截图，不轮询；走中继时截图更小。手机上随时可以按「急停」，30 秒内手机和插件都不能操作电脑。要在电脑设置「手机远控」里打开「桌面视图 · 能控制电脑」才生效，默认关；电脑锁屏、受保护的应用、最小化的窗口都会如实提示。

- The phone gets a desktop view: see a screenshot of a computer window, tap a boxed button or field on it (or pick one from the element list) and it runs on the computer; if the window changed, the phone re-reads it. Screenshots are taken only while the phone is looking, never polled, and are smaller over the relay. The emergency stop button on the phone blocks the phone and plugins from controlling the computer for 30 seconds. It only works after turning on Desktop view · control the computer under 手机远控 in the computer's settings, and is off by default; a locked screen, protected apps and minimized windows each get a clear message.

## 0.7.1

- 修好手机取剪贴板图片原图：以前原图整张一次传，稍大一点（约 140 KB 以上）就超出单次消息的上限，局域网和中继都取不到。现在分块传，手机上显示进度、可以取消；局域网和 Tailscale 单张最大 20 MB，走中继最大 5 MB。手机上长按图片还能分享或保存。

- Fetching a clipboard image's original on the phone works again: it used to go in one message, so anything over about 140 KB was over the message limit on every connection. It now comes in chunks with progress and a cancel button, up to 20 MB over the local network or Tailscale and 5 MB over the relay. Long-press an image on the phone to share or save it.

## 0.7.0

- 手机和电脑文件架互传文件：手机挑照片、视频或文件放到电脑的文件架上，岛上显示传输进度，传完弹一条「放到了文件架」；手机也能点文件架上的文件取回来，再分享或存到手机。放文件要「可写」档，取文件是只读档。局域网和 Tailscale 单个文件不超过 100 MB，走中继不超过 3 MB（中继每块间隔 2.4 秒，免得超过中继的流量限制），超出直接提示。传到电脑的文件存在本插件数据目录的 received 文件夹里。

- Files now move both ways between the phone and the computer's file shelf: the phone picks photos, videos or files and puts them on the shelf, the island shows the progress and says when they land, and the phone can tap a shelf file to fetch it and share or save it. Putting needs the write level; fetching is read. Each file can be up to 100 MB over the local network or Tailscale and 3 MB over the relay (chunks go 2.4 s apart there to stay under the relay's traffic limit); bigger files get a clear message. Files from the phone are kept in the received folder in this plugin's data folder.

## 0.6.2

- 手机连着时更新插件或改连接设置，旧的直连端口现在一定会放开，新服务能正常启动、继续在局域网广播。以前偶尔卡住，岛上就不广播了，手机也只能连到旧服务上。

- When the plugin updates or a connection setting changes while a phone is connected, the old direct port is now always released, so the new service starts and keeps announcing on the local network. Before, it could get stuck, stop announcing, and leave the phone on the old service.

## 0.6.1

- 手机请求配对时，岛上向下弹出一张通知卡，写着哪台手机、6 位核对码，点「允许」或「拒绝」就能答复。以前只在收起条上挤一行，看不到核对码，按钮还是英文。

- When a phone asks to pair, the island now drops down a card with the phone's name and the 6-digit check code, with Allow and Deny buttons. Before, it was a single line on the collapsed strip that cut off the code, and its buttons were always in English.

## 0.6.0

- 手机的「电脑」页接上内置功能：正在播放（看歌、切歌、暂停、拖进度）、声音与屏幕（音量、静音、亮度、切音频输出、防休眠）、计时器（看、新建、暂停、继续、延长、删掉、关响铃）、文件中转（看文件架上有什么）、动作（运行保存好的、不用输入文字的动作）。看是只读档，切歌和计时器是可写档，音量亮度和运行动作是「能控制电脑」档；授权只能在电脑上开，手机上只能关。改音量、亮度、音频输出还要在本插件详情里打开「声音」「显示」「电源」三个系统权限，两道都开才放行。手机还能看「手机做过的事」（最近 100 条写操作和控制操作）。插件新要「声音」「显示」两个系统权限，装好后默认关。

- The phone's Computer page now reaches the built-in features: now playing (see the track, skip, pause, seek), sound and screen (volume, mute, brightness, audio output, keep awake), timers (see, start, pause, resume, extend, remove, silence), the file shelf (see what is on it) and actions (run saved actions that take no text). Looking is the read level, skipping and timers are write, and volume, brightness and running actions are control; only the computer can turn a level on, and the phone can only turn it off. Volume, brightness and audio output also need the sound, display and power system permissions in this plugin's details: both gates must be open. The phone can also list what the phones did (the last 100 writes and controls). The plugin now asks for the sound and display system permissions, off until you grant them.

## 0.5.1

- 局域网广播开不起来时（例如 5353 端口被占、系统不让加组播），在插件日志里记一条警告。以前悄悄失败，手机找不到电脑也查不出原因。

- When the LAN announcement cannot start (for example port 5353 is taken or the system refuses the multicast group), the plugin log now gets a warning. It used to fail silently, leaving no clue why phones could not find the computer.

## 0.5.0

- 手机剪贴板补齐：复制历史带上图片缩略图，点开取原图（局域网和 Tailscale 单张不超过 20 MB，走中继不超过 5 MB，超出提示回到同一网络再取）；手机打开剪贴板时，电脑新复制的文字和图片直接推到列表顶部。密码、验证码等敏感条目任何时候都不传，敏感图片也取不到。需要浮屿 0.3.17-beta.5 起。

- The phone clipboard is complete: the history carries image thumbnails and an image opens at full size (up to 20 MB each over the LAN and Tailscale, 5 MB over the relay; larger ones ask you to reconnect on the same network). While the clipboard is open on the phone, new text and images copied on the computer arrive at the top of the list. Sensitive entries such as passwords and codes are never sent, images included. Needs Fuyu 0.3.17-beta.5 or later.

## 0.4.0

- 插件可以上手机：网关新增通用通道 `surfaces.list / call / subscribe / unsubscribe` 和事件 `surfaces.changed`。手机调用前，电脑先按设置里「哪些插件能上手机」的授权查档位（只读、可写、能控制电脑），超出清单声明的方法一律拒绝，可写和能控制电脑的调用会限速并记下来。
- 剪贴板第一个上手机：看复制历史（密码、验证码等敏感条目整条不传）、把文字发到电脑剪贴板、直接粘到电脑当前光标处；默认关，要在电脑设置里打开。
- 新服务 `fuyu.mobile/v1`：第三方插件在清单 `fuyu.mobile` 里声明面板后，用 `register` 登记卡片、`call` 事件接手机的调用、`respond` 回结果（15 秒内）、`publish` 推更新。需要浮屿 0.3.17-beta.5 起。

- Plugins can reach the phone: the gateway gains the general `surfaces.list / call / subscribe / unsubscribe` methods and the `surfaces.changed` event. Before each phone call the computer checks the level the user allowed in Settings (read, write, control); methods the manifest does not declare are refused, and write and control calls are rate limited and logged.
- The clipboard comes first: read the copy history (sensitive entries such as passwords and codes are never sent), send text to the computer's clipboard, or paste it at the computer's cursor. Off by default; turn it on in the computer's settings.
- New service `fuyu.mobile/v1`: a plugin that declares panels under `fuyu.mobile` registers a card with `register`, takes phone calls from the `call` event, answers with `respond` within 15 seconds and pushes updates with `publish`. Needs Fuyu 0.3.17-beta.5 or later.

## 0.3.0

- 同一 Wi‑Fi 下的手机能自己找到这台电脑：电脑用 mDNS 回答手机的查找，手机点「连接」后岛上弹出确认，两边显示同一个 6 位核对码再点允许，不用扫码。设置里可以关掉「让同一 Wi‑Fi 下的手机找到这台电脑」。
- 手机连上时，电脑在加密的欢迎消息里一并告诉它中继地址，不扫码配上的手机离开家里 Wi‑Fi 也能走中继；改了中继设置，手机下次连上就跟着更新。

- Phones on the same Wi-Fi can find this computer on their own: the computer answers lookups over mDNS, and tapping Connect on the phone asks you on the island with a 6-digit check code both sides show; no QR code needed. Turn off "Let phones on the same Wi-Fi find this computer" in the settings to stop it.
- When a phone connects, the computer also sends its relay address in the encrypted welcome, so a phone paired without the QR code can use the relay away from home, and relay changes reach the phone the next time it connects.

## 0.2.0

- 手机 App 的水母能「跟随电脑」：把岛上选的水母画风发给手机，换了画风手机跟着换（要浮屿 0.3.17-beta.5 起，且「主题市场」开着）。

- The phone app's jellyfish can match the computer: the jellyfish look picked on the island is sent to the phone and follows when it changes (needs Fuyu 0.3.17-beta.5 or later with the theme market on).

## 0.1.0

- 第一版：扫码配对手机（二维码 5 分钟内有效、只能用一次），已配对设备列表能看当前链路、一键吊销；局域网、Tailscale、自建中继三路连接，端到端加密；手机可以看和回复 AI 会话、处理审批、同步待办；可选「允许远程控制桌面」和「手机连着时不让电脑休眠」，默认都关。

- First version: pair a phone with a one-time QR code that lasts 5 minutes, see each paired device's current link and revoke it with one click; connect over LAN, Tailscale or your own relay, end-to-end encrypted; the phone can read and answer AI sessions, handle approvals and sync todos. "Allow remote control of the desktop" and "Keep the computer awake while a phone is connected" are optional and off by default.
