# 插件上手机：剪贴板、遥控器与第三方插件（E113.12–E113.14）

> 状态：**已实现**（E113.12、E113.14 已归档；2026-12-10 起草，同日用户确认末尾三个问题按推荐做）。来源：群反馈 FB-107（群友想在手机上读电脑的剪贴板历史，维护者回复「这个好」）。上级：[下一代架构 PRD](../native-bridge-and-multishell-prd.md) 模块 M3；手机 App 本体是 `E113.6`，设计预览见 [docs/design/mobile-app/preview.html](../../design/mobile-app/preview.html) 第 12–14 屏。

## 一句话

手机远控现在只开放了 AI 会话、审批和待办。桌面上的剪贴板、音乐、系统控制、计时器、文件中转、动作都已经是插件平台的服务，接到手机上的成本很低。这份方案定三件事：

1. **怎么开放**：网关不再一个功能手写一套接口，改成统一的「插件上手机」通道。内置功能由网关直接适配，第三方插件在清单里声明后也能上手机。
2. **怎么授权**：按「只读 / 可写 / 能控制电脑」三档，只能在电脑上授权，手机上只能关；每次写操作都记审计。
3. **手机上怎么呈现**：点首页的电脑胶囊进入「电脑」页，剪贴板和遥控器做原生页面，其余插件用通用卡片。

## 现在有什么

`mobile-bridge` 的网关（`plugins/v3/official/mobile-bridge/src/handlers.ts`）直接调用插件平台服务。下表是可以接到手机上的服务和它们已有的方法（`packages/plugin-services/src/services/`）：

| 服务 | 已有方法 | 事件 | 手机上能做什么 |
|---|---|---|---|
| `clipboardV1` | `history`、`copyText`、`pasteText` | `captured`（带 `masked` 敏感标记） | 看电脑的复制历史；把文字发到电脑剪贴板；直接粘到电脑当前光标处 |
| `mediaV1` / `lyricsV1` | `nowPlaying`、`playPause`、`next`、`previous`、`seek` | 有 | 看正在播放、切歌、拖进度、看歌词 |
| `systemControlV1` | 读：`snapshot`、`levels`、`stats`、`audioOutputs`、`topMemoryApps`、`keepAwakeStatus`；写：`setVolume`、`setMuted`、`setBrightness`、`setAudioOutput`、`setKeepAwake`、`launchApp`、`trimMemoryApps` | 有 | 音量、静音、亮度、切音频输出、防休眠、启动应用、看内存 |
| `timersV1` | `list`、`start`、`pause`、`resume`、`extend`、`remove`、`dismissRinging` | 有 | 看倒计时和番茄钟、暂停、延长、关掉响铃 |
| `fileShelfV1` | `list`、`add` | 无 | 看文件架，把手机文件放上去 |
| `actionsV1` | `list`、`run` 等 | 无 | 一键运行电脑上保存好的动作 |
| `calendarV1` | `events`、`sources` | 无 | 看今天的日程（只读） |

已经开放的：`agentsV1`、`agentsTranscriptV1`、`agentsControlV1`、`approvalsV1`、`todosV1`、`systemControlV1`（网关目前只用它查状态）。

## 决定（待拍板）

| # | 决定 | 理由 |
|---|---|---|
| 1 | 不把这些功能塞进 `E113.6`，另开三个任务（见文末）。`E113.6` 只把网关的接口改成可登记新功能的结构 | `E113.6` 的验收是会话、审批、待办加两条链路实测，范围不再扩大 |
| 2 | 剪贴板做第一个示范：双向；看历史和发到电脑默认开（2026-12-11 用户改定），粘到光标处也默认开（2026-12-17 用户改定，原来默认关） | 群友点名要的；双向（读历史 + 发到电脑 + 粘到光标处）是手机端独有的价值 |
| 3 | 遥控器（音乐、系统、计时器）合成一个「电脑」页，不加顶栏图标 | 首页顶栏已有 4 个图标，再加就挤；电脑胶囊本来就代表「这台电脑」 |
| 4 | 第三方插件通过清单声明 + 运行时登记上手机，手机端用通用卡片渲染，不开网页视图 | 回答群友「插件能否远程」；通用卡片不执行插件代码，安全、不用审核 UI |
| 5 | 授权沿用 [`system-control/v1` 的分级授权](system-control.md) 的做法：授权表存在插件数据目录外，只有设置窗口能授予 | 不另造一套权限，第三方插件不能自己给自己开权限 |
| 6 | 翻译、AI 服务、主题市场、更新不上手机 | 手机自己有，或只对电脑有意义 |

## 设计

### 1. 网关：一条通用通道

手机和网关之间加三个方法、一个事件，所有插件共用：

- `surfaces.list()`：返回这台电脑上允许给手机用的所有「面板」（每个面板属于一个插件，带标题、图标、档位、卡片描述）。
- `surfaces.call({ surface, method, params })`：调用面板上的一个方法。网关先查授权表和档位，再转给插件。
- `surfaces.subscribe({ surface })` / `unsubscribe`：手机打开某个面板时才订阅它的事件，没人看时不推。
- 事件 `surfaces.changed`：面板的数据变了（例如剪贴板新复制了一条）。

落地后的格式（`mobile-bridge` 0.4.0，`src/surfaces.ts`）：

- 面板用 `{ plugin, surface }` 两个字段定位：内置的 `plugin` 是 `builtin:<名字>`（如 `builtin:clipboard`、`surface` 为 `clipboard`），第三方是插件包名加清单里的面板 `id`。
- `surfaces.list()` 返回 `{ surfaces: [{ plugin, surface, title, card, methods: [{ name, level }], events, allowed: { read, write, control } }] }`。没授权的也列出，手机据 `allowed` 画灰；第三方插件要在运行中登记过才出现。
- `surfaces.call({ plugin, surface, method, params? })` 的错误码：`UNKNOWN_SURFACE`（没有这个面板）、`NOT_DECLARED`（方法不在清单或适配器里）、`NOT_GRANTED`（这一档没授权）、`RATE_LIMITED`、`TIMEOUT`（插件 15 秒没回）、`UNAVAILABLE`（授权关口或插件不在），插件自己 `respond` 的错误码原样转发。
- 订阅也要只读档；`surfaces.changed` 有两种：`{ plugin, surface, event, data }`（只发给订阅了这个面板且插件仍有只读授权的手机）和 `{ list: true }`（面板登记、撤销或授权变了，手机重新 `surfaces.list`）。
- 剪贴板适配器（`mobile-bridge` 0.5.0 起）：`history`（只读，文字和图片都列，条目 `{ id, text, truncated, copiedAt, favorite, kind: "text" | "image", image?: { width, height, bytes } }`，带 `masked` 的条目整条不传，`hidden` 给出被跳过的条数，`mobile-bridge` 0.23.0 起附加可选 `maxImageBytes` 表示当前链路图片大小上限）、`image({ id, size?: "thumb" | "original" })`（只读，回 `{ id, size, mime, width, height, bytes, data }`，`data` 是 base64；上限按这台手机当前的链路：缩略图局域网 / Tailscale 256 KB、中继 20 KB（缩略图最长边 128 px，实际只有几 KB），链路不明按中继算；超出回 `TOO_LARGE`，没有这张图或是敏感条目回 `NOT_FOUND`。`mobile-bridge` 0.7.1 起 `image` 取原图只给一帧装得下的（≤ 96 KB），更大的回 `TOO_LARGE`，要走下面的分块取）、原图分块取（`E113.16` 修 `E113.13` 的问题：以前原图整张放进一帧，超过约 140 KB 就超出单帧 256 KB 的上限，哪条链路都传不过去）：`imageOpen({ id })`（只读，照常限流）回 `{ transfer, id, name, mime, width, height, bytes, chunkBytes, chunks, paceMs }`；`imageChunk({ transfer, index })`（只读，`stream`）回 `{ index, data, paceMs }`，`data` 是 base64url；`imageDone({ transfer })`（只读，`stream`）。块大小、中继间隔、闲置丢弃和每台手机最多 3 个都和文件中转一样，原图上限局域网 / Tailscale 20 MB、中继 5 MB，每块都重查当前链路；错误码 `TOO_LARGE`、`NOT_FOUND`、`BUSY`、`BAD_PARAMS`、`FAILED`。手机发图片到电脑剪贴板（`mobile-bridge` 0.23.0 起，可写档）：`imagePut({ mime, bytes, width?, height? })`（只收 `image/png` / `image/jpeg`，单边 ≤ 4096 px，上限同原图：局域网 / Tailscale 20 MB、中继 5 MB，过授权关口、限速并记审计）回 `{ upload, chunkBytes, chunks, paceMs, maxBytes }`；`imagePutChunk({ upload, index, data })`（可写，`stream`，按序收 base64url 块并每块重查链路与写权限）回 `{ received, paceMs }`；`imagePutDone({ upload })`（可写，`stream`，在内存校验真实 PNG/JPEG 文件头与 ≤ 4096 像素尺寸后调桌面 `clipboard/v1.copyImage`，桌面端尚无该方法时回 `UNSUPPORTED`）回 `{ ok: true, id?, width, height, bytes }`；`imagePutCancel({ upload })`（可写，`stream`）。其余方法：`copyText`（可写）、`setFavorite({ id, favorite })`（`mobile-bridge` 0.24.0 起，可写，单条收藏 / 取消收藏，只读档位拒绝，敏感或不存在的条目回 `NOT_FOUND`，桌面 `clipboard/v1` 尚未提供时回 `UNSUPPORTED`）、`remove({ id })`（`mobile-bridge` 0.24.0 起，可写，删除单条记录，权限与错误码同上；`mobile-bridge` 0.32.7 起遇到收藏条目回 `FAVORITE_PROTECTED`，要求先取消收藏再删除）、`pasteText`（控制）；事件 `captured` 带 `{ id, kind, copiedAt, bytes, item? }`，`item` 是和 `history` 同格式的新条目（取不到时省略），敏感条目和文件不发，只在有手机订阅时才去取；事件 `changed`（`mobile-bridge` 0.24.0 起）在桌面 `clipboard/v1` 触发 `changed` 时向正在看剪贴板的手机推 `{ at }`，用于同步电脑端的收藏和删除。
- `clipboard/v1` 为此加了：历史条目的 `masked`、`kind`、`image` 字段；`history({ images: true })` 才列图片（默认照旧只列文字）；`image({ id, size?, maxBytes? })` 取缩略图（128 px，PNG 超过 `maxBytes` 时转 JPEG）或原图 PNG，`maxBytes` 1 KB 到 20 MB、默认 20 MB，错误码 `not-found`、`masked`、`too-large`；以及写操作 `copyImage({ data, mime, width?, height? })`（PNG/JPEG base64，≤ 20 MB，长边超 4096 px 时在电脑端等比缩小，解码前限制 ≤ 16384 px 且 ≤ 6400 万像素，全局解码并发上限 2 个，写入系统剪贴板并进历史，返回 `{ ok, id?, width, height }`）、`setFavorite({ id, favorite })`（幂等收藏/取消收藏，敏感或隐私条目回 `masked`，不存在回 `not-found`）、`remove({ id })`（删单条，敏感或隐私条目回 `masked`，不存在回 `not-found`，收藏条目回 `favorite` 要求先取消收藏，仅限插件通道不影响岛上自己的删除）。三个写方法按宿主 `caller` 把关（E113.19.35）：只放行内置插件、市场/开发/内置来源的 `@fuyu/mobile-bridge` 宿主，或声明并获授 `computer:control` 的第三方插件宿主；受限宿主与窗口调用一律拒。`mobile-bridge` 0.24.1 起 `imagePut` / `imagePutDone` 放宽文件头尺寸上限到 16384 px / 6400 万像素，把 > 4096 px 大图交给电脑端 `copyImage` 缩小并回传实际尺寸。

- 电脑页的内置适配器（`mobile-bridge` 0.6.0 起，返回的都是给手机裁剪过的字段）：
  - `builtin:media` / `media`：`nowPlaying`（只读）；`playPause`、`next`、`previous`、`seek({ positionMs })`（可写）；事件 `changed` 带新的曲目。
  - `builtin:system` / `system`：`snapshot`（只读，回 `{ levels: { volume, muted, brightness, brightnessSettable }, outputs, keepAwake, at }`，音量和亮度是 0–100 的整数）；`setVolume({ level })`、`setBrightness({ level })`、`setMuted({ muted })`、`setAudioOutput({ id })`、`setKeepAwake({ active })`（控制）；事件 `changed` 带新的 `snapshot`。`system-control/v1` 本身的授权没开时回 `SYSTEM_NOT_GRANTED`，手机提示去本插件详情打开「声音」「显示」「电源」。
  - `builtin:timers` / `timers`：`list`（只读，不列插件藏起来的计时器）；`start({ minutes? })`（不带 `minutes` 是秒表）、`pause`、`resume`、`extend`、`remove`（都带 `{ id }`）、`dismissRinging`（可写）；都回新的列表；事件 `changed`。手机网关在 `timers/v1` 里按用户本人算（`timer/host/index.mjs` 的 `actorOf`，只认从市场、开发目录或内置装的 `@fuyu/mobile-bridge` 宿主），所以能停岛上用户自己开的计时器。
  - `builtin:file-shelf` / `files`：`list`（只读，只给文件名、大小、时间，不给电脑上的路径；`E113.16` 起多回 `maxBytes`：这台手机当前链路上单个文件的上限）。手机和文件架互传文件（`E113.16`，`mobile-bridge` 0.7.0 起，实现在 `src/shelfTransfer.ts`）分三步，块大小 64 KB，数据是 base64url：
    - 放文件（可写档）：`put({ name, bytes })` 回 `{ upload, chunkBytes, chunks, paceMs }`，过授权关口、限速（离散档）并记一条审计；`putChunk({ upload, index, data })` 按顺序发，回 `{ received, paceMs }`；`putDone({ upload })` 把文件改成正式名字放上文件架，回 `{ item }`（和 `list` 的条目同格式）；`putCancel({ upload })` 删掉半截文件。收到的文件放在本插件数据目录的 `received/` 下，名字去掉路径和非法字符，重名加「 (2)」；传的时候岛上有一条带进度的活动（`ctx.activities`），传完变成「放到了文件架」，取消或失败就撤掉。
    - 取文件（只读档）：`fetch({ id })` 回 `{ transfer, name, bytes, chunkBytes, chunks, paceMs }`；`fetchChunk({ transfer, index })` 回 `{ index, data, paceMs }`，可以按任意顺序重取；`fetchDone({ transfer })` 收尾。
    - 上限：局域网 / Tailscale 单个 100 MB，中继和链路不明 3 MB；`paceMs` 是两块之间至少隔多久，直连 0，中继 2400 ms（中继默认每台每分钟 4 MB 流量，超了直接断线，一块 64 KB 在线上约 117 KB）。传到一半换到中继、文件又超过中继上限，下一块回 `TOO_LARGE`。
    - 分块调用（`putChunk`、`putDone`、`putCancel`、`fetchChunk`、`fetchDone`）是 `SurfaceMethod.stream`：只查网关手里的授权表，不再过关口、不限速、不记审计，所以电脑上关掉这一档，下一块就回 `NOT_GRANTED`。每台手机同时最多 3 个传输（`BUSY`），60 秒没动静的传输自动作废，换了手机的 `upload` / `transfer` 回 `NOT_FOUND`。
    - 错误码：`TOO_LARGE`（超过这条链路的上限）、`NOT_FOUND`（文件不在了，或传输已作废）、`IS_FOLDER`（文件夹不能取回）、`BUSY`、`BAD_PARAMS`（块顺序或大小不对、没传完就 `putDone`）、`FAILED`（读写磁盘出错）。
    - 手机端（`src/mobile/app/files.tsx`）：文件中转格子点进去，「照片和视频」用 `expo-image-picker`（iOS 转成兼容格式，最多 10 个），「文件」用 `expo-file-system` 的 `File.pickFileAsync`；传输一次一个排队，显示进度、能取消；点文件架上的文件取回到手机缓存目录，取完弹系统分享（`expo-sharing`，iOS 在这里存到「文件」或相册），还能预览，安卓多一个「存到文件夹」。超过 `maxBytes` 的不发，直接提示回到同一网络再传。
  - `builtin:actions` / `actions`：`list`（只读，只列开着、这台电脑能跑、没被撤回、不缺密钥、不要输入文字的动作）、`run({ id })`（控制，按 `island` 入口跑，不替用户确认：要确认的动作回 `state: "needs-confirm"`，先在电脑上跑一次）。
- 手机上的「插件权限」和「手机做过的事」（`mobile-bridge` 0.6.0 起）：`surfaces.revoke({ plugin, level })` 只能关（关只读连带关另两档），回 `{ allowed }`；`surfaces.audit()` 回 `{ entries: [{ at, device, plugin, level, method, outcome }] }`，和电脑设置页是同一份。没有开某一档的方法。
- 桌面视图（E113.9，`mobile-bridge` 0.8.0 起）：`builtin:desktop` / `desktop`，把 `computer-control/v1` 接到手机，方法全是「能控制电脑」档，默认开（2026-12-17 用户定，原来默认关；老用户已存的选择不变），可在电脑设置「手机远控」详情里关掉（打开时连带只读，收回时整组关）：
  - `status`：回 `{ available, canAct, stoppedMs }`（`stoppedMs` 是急停还剩的毫秒数，手机按自己的时钟换成截止时间，不受两台机器时钟差影响）。`canAct` 是本插件在详情里是否允许了「桌面操控」（`computer-control/v1` 的第二道授权）；没允许时手机降成「仅查看」。
  - `windows`：回 `{ windows: [{ windowId, app, title, focused, minimized, restricted, width, height }] }`，前台窗口排第一，最多 60 个，太小或没名字的窗口不列；受保护的（密码管理器等）照列但 `restricted: true`，手机上点不开。
  - `capture({ windowId })`：只在手机调用时截一张，不轮询；回 `{ windowId, mime, width, height, bytes, data, at }`，`data` 是 base64 JPEG。按链路限大小：局域网 / Tailscale 先按 1600 宽、质量 70 截，上限 2 MB；中继或链路不明依次试 960 / 720 / 480 宽，上限 120 KB（中继单帧 256 KB），都超出回 `TOO_LARGE`。
  - `snapshot({ windowId })`：回 `{ generationId, windowId, takenAt, truncated, nodes }`，只留有 `press` / `focus` / `setValue` 动作的元素，最多 400 个；每个元素带 `box: { x, y, w, h }`（相对窗口的 0–1 比例，手机直接叠在截图上，出了窗口的为 `null`），名字最多 120 字，`secure` / `password` 一类的输入框不给 `value`。
  - `act({ windowId, generationId, ref, action, value? })`：`action` 只收 `press`、`focus`、`setValue`（`setValue` 要带 `value`，最多 4000 字），回 `{ ok: true, mode }`。失败按原因回错误码：`STALE_REF`（界面变了，手机自动重拍快照和截图后提示再点一次）、`SCREEN_LOCKED`、`RESTRICTED_APP`、`WINDOW_GONE`、`RATE_LIMITED`、`UNSUPPORTED`、`COMPUTER_NOT_GRANTED`（「桌面操控」没允许）、`STOPPED`（急停后 30 秒内）。
  - `stop()`：调 `computer-control/v1` 的 `stop()`，作废全部 `@ref` 并暂停所有写操作 30 秒，回 `{ stopped, stoppedMs }`；手机常驻急停按钮。
  - 其他错误码：`OS_NOT_ALLOWED`（电脑上的浮屿没有辅助功能或屏幕录制权限）、`UNAVAILABLE`（这版浮屿没有 `computer-control/v1`）。
  - 审计和岛上提示：`capture`、`act`、`stop` 照常记审计并在岛上提示；`status`、`windows`、`snapshot` 只读结构、不出画面，授权照查但不记审计（`SurfaceMethod.quiet`），免得一次浏览把最近 100 条挤满。
- 官方天气插件（1.9.0 起）是第三方面板的示例：清单声明只读面板 `now`（方法 `current`），首选城市天气变了就重新 `register` 一张 `status` 卡片。

- 刷新节奏与状态（`mobile-bridge` 0.11.0 起，E119.24.3）：`surfaces.list()` 的每一项多 `updatedAt`（毫秒时间戳，卡片最近一次更新的时刻；内置面板为 `null`）和可选的 `error`（`{ code, message }`，最近一次更新失败）。卡片可以带 `staleAfterMs`（10 秒到 24 小时，默认 10 分钟，`register` 时随卡片给）；手机显示「更新于 x 分钟前」，超过就变灰、写「已过期」。清单里声明了 `refresh` 方法的面板，手机下拉刷新时会调它（插件做完自己再 `register` 一次）；没声明的不调。`list` 卡片的条目多可选的 `icon`（固定图标名，手机对照表在 `core/surfaceIcons.ts`，认不得的用盒子图标，不接受图片），超过 5 条时手机在卡片底部给「查看全部 n 条」，点开整页显示全部（最多 50 条）。
- 命令视图上手机（`mobile-bridge` 0.11.0 起，E119.24.3）：清单面板写 `view: "<命令 id>"`（该命令必须在同一插件的 `fuyu.commands` 里且 `mode: "view"`），不写 `methods` / `events`，可选 `staleAfterMs`。网关用 `commands/v1` 的 `view` 取数据（`mobile-bridge` 的可选注入 `commands/v1`；旧版浮屿没有视图时面板的 `error.code` 是 `UNAVAILABLE`），只认 `list` 视图（别的类型回 `error.code: "UNSUPPORTED_VIEW"`，手机提示画不了），裁剪成 `list` 卡片：条目标题、副标题加最多 3 个附件文字拼成一行说明（最多 160 字）、图标名、最多 50 条（按节顺序，条目 id 超过 64 字或重复的跳过）、卡片标题取视图的 `navigationTitle`。每条只收一个主动作：`primary` 的，没有就第一个，跳过宿主自己做的 `copy` / `openUrl`。
  - 网关替这个面板提供三个方法：`refresh`（只读，重取视图，回 `{ updatedAt, card, error? }`）、`run`（可写，参数 `{ id }`，对这条的主动作发 `commands/v1.action`，回 `{ ok: true, message? }`）、`runDanger`（控制，同 `run` 但只对 `style: "destructive"` 的主动作；用错的方法回 `BAD_PARAMS`）。面板声明的 `level` 是上限：`read` 只有 `refresh`，`write` 加 `run`，`control` 再加 `runDanger`。三档授权沿用现有的授权表、限速、审计和岛上提示，`view` 面板不用额外授权。错误码：`NOT_FOUND`（条目已不在视图里、或没有动作）、`TIMEOUT`、`FAILED`，`UNSUPPORTED_VIEW`。
  - `surfaces.list()` 先给缓存的卡片（第一次是 `null`），距上次更新超过 15 秒就在后台重取，卡片或错误变了发 `{ list: true }` 让手机重新列；手机下拉刷新走 `refresh`。视图用同一个 `viewId` 一直开着，面板消失或插件停用时 `closeView`。网关不为视图面板开订阅事件。`register` 一个带 `view` 的面板会被拒绝（`bad-params`）。
  - 清单校验（`@fuyu/plugin-manifest`）：`view` 指向的命令不存在回 `unknown-command`，不是 `view` 模式回 `not-view`；同时写 `methods` 或 `events` 回 `view-methods` / `view-events`；`staleAfterMs` 只给带 `view` 的面板用，范围 10000–86400000。
  - 向后兼容：旧岛屿不认 `view`（`methods` 为空的面板列不出来），旧手机 App 不认新字段（`updatedAt`、`error`、`staleAfterMs`、条目 `icon`）就当没有。
- 卡片词汇的共用类型（`SurfaceCard`、`SurfaceStatusCard`、`SurfaceListCard`、`SurfaceControlsCard`，在 `@fuyu/plugin-services` 的 `fuyuMobile.d.mts`，别名到 `MobileCard*`）：手机和以后的托盘卡片共用，字段原样保留，只加不改。

内置功能（剪贴板、音乐、系统、计时器、文件中转、动作、日历）由 `mobile-bridge` 自带的适配器直接调用对应服务，不需要那些插件改代码。现在 `handlers.ts` 里待办那一套手写接口，之后也可以搬成一个适配器，但不急，搬迁和改写分开提交。

### 2. 第三方插件怎么上手机

两步，缺一步都不行：

1. **清单里声明上限**（审核时能看到）：

   ```json
   {
     "fuyu": {
       "mobile": {
         "surfaces": [
           { "id": "quotes", "level": "read", "methods": ["list"], "events": ["changed"] },
           { "id": "alerts", "level": "write", "methods": ["setAlert"] }
         ]
       }
     }
   }
   ```

2. **宿主代码运行时登记**：`mobile-bridge` 提供服务 `fuyu.mobile/v1`（官方插件只能提供 `fuyu.*` 的服务，所以不叫 `mobile/v1`）。插件调 `register({ surface, card? })` 登记面板；手机调用时网关查过清单和授权，给这个插件单独发一个 `call` 事件（`{ id, surface, method, level, params, device }`），插件做完用 `respond({ id, result | error })` 回结果，15 秒不回按超时；数据变了用 `publish({ surface, event, data })` 推给打开着这个面板的手机。网关只转发清单里声明过的方法和事件，超出清单的一律拒绝。

`card` 是通用卡片描述，手机照着画，只有这几种：

| 卡片 | 用途 | 例子 |
|---|---|---|
| `status` | 一个大数字或一行状态，加一行小字 | 天气、股票、系统负载 |
| `list` | 一列条目，每条可带一个按钮 | 下载队列、提醒列表 |
| `controls` | 按钮、开关、滑杆 | 番茄钟、智能家居开关 |

文字、图标名、颜色都只能从固定集合里选。卡片不执行插件代码，也不加载插件给的网页。

### 3. 三档授权

| 档位 | 能做什么 | 例子 | 默认 |
|---|---|---|---|
| **只读** | 读数据、收事件 | 剪贴板历史、正在播放、计时器、日程、系统状态 | 内置：打开（含剪贴板、桌面视图）；第三方：关 |
| **可写** | 改浮屿自己的数据，不碰别的应用 | 发文字到电脑剪贴板、新建计时器、文件放上文件架、暂停音乐 | 内置：打开（音乐、计时器、文件中转、剪贴板；2026-12-17 用户定，原来默认关）；第三方：关 |
| **能控制电脑** | 影响别的应用或系统 | 粘到当前光标处、调音量亮度、启动应用、运行动作 | 内置：打开（音量亮度防休眠、运行动作、粘到光标处、桌面视图；2026-12-17 用户定，原来默认关），在电脑上关；第三方：关，打开时二次确认。默认开不经二次确认，手动打开时照旧弹确认；岛上提示、限速、写死的拒绝规则不变 |

- 授权按「插件 × 档位」记，所有已配对手机共用。授权表放 `<fuyuHome>/mobile-surface-grants.json`，写法照 `system_control_grants.rs`：只有设置窗口能授予，岛只能撤销，插件窗口都不行。内置面板记成 `builtin:<名字>`（如 `builtin:clipboard`）。打开可写或控制时连带打开只读，关只读时一并关掉另两档。
- 网关不直接碰授权表：内置插件 `device-events` 提供授权关口 `mobile-grants/v1`（不可被第三方 `replaces`），`authorize` / `record` / `revoke` 只认 `@fuyu/mobile-bridge` 的宿主代码，限速、审计和岛上提示都在这一侧做。电脑上的授权页在设置窗口「手机远控」插件的详情里（`windows/settings/MobileSurfaceGrantGroup.tsx`）。
- 手机上只能看和关，不能开。手机的「插件权限」页写明「在电脑上授权」。
- 剪贴板的只读和可写（看历史、发到电脑）默认开，在电脑上可以关；「粘到光标处」属于控制档，2026-12-17 起用户定改为默认开（原来默认关），手动打开仍二次确认，可单独关。打码（敏感）条目照旧不传。用户在电脑上关掉过的会记住，不会被默认值改回去。
- 「能控制电脑」档的调用在岛上提示：第一次立即弹，之后同一台手机、同一插件 1 分钟内的合并成一条（例如「手机 1 分钟内粘了 3 次文字」）。审计照旧逐条记。
- 审计：最近 100 条写操作和控制操作（时间、手机名、插件、方法、结果，不记剪贴板明文），在电脑设置页和手机「插件权限」页都能看。
- 限速沿用 `system-control/v1` 的数字：连续操作（音量、亮度）10 秒 40 次，离散操作 10 秒 5 次。
- `system-control/v1` 的写操作本来就有自己的授权；手机这一档是另加的一道，两道都打开才放行。

### 4. 剪贴板细节

- **读**：只传文字条目和图片缩略图。带 `masked` 的条目（密码、验证码等）永远不传，手机上显示「敏感内容，没有同步」。图片原图点开时再取：局域网和 Tailscale 直接传，走中继时单张不超过 5 MB（可调）。服务现在只返回文字历史，图片要给 `clipboardV1` 加一个 `image({ id, size })` 方法。
- **发到电脑**：`copyText` 写进电脑剪贴板（可写档）。
- **粘到光标处**：`pasteText` 直接打到电脑当前窗口（控制档）；可以带回车（`enter`），焦点在终端时等于输入一行并执行。它不需要「桌面操控」授权，只看这一档的开关（2026-12-17 起默认开）。配合手机的「按住说话」，手机就成了电脑的语音键盘。
- **实时**：App 在前台时，电脑每复制一条，手机列表顶部立刻出现。「自动放进手机剪贴板」默认关：iOS 每次读写剪贴板都会弹提示，而且 App 在后台时系统不让读写。
- **反方向**：手机复制的内容不会自动传到电脑，只在用户点「发到电脑」时传，避免泄露。

### 5. 「电脑」页

- 入口：点首页的电脑胶囊，弹出整页「电脑」。页头的电脑名可以点开切换电脑（原来的小菜单挪到这里）。
- 内容按格子排：剪贴板（最近两条）、正在播放、声音与屏幕、计时器、文件中转、动作，再往下是第三方插件的卡片，最后一行「管理哪些插件能上手机」。
- 没授权的格子显示为灰色，写着「在电脑上打开」，点开说明去哪里开。
- 掉线时整页变灰，保留上次的数据和时间。

### 6. 流量与链路

| 内容 | 局域网 / Tailscale | 中继 |
|---|---|---|
| 文字、状态、控制指令 | 都可以 | 都可以 |
| 剪贴板图片缩略图 | 可以 | 可以（压到 20 KB 以内） |
| 剪贴板图片原图 | 单张 ≤ 20 MB，分 64 KB 一块 | 单张 ≤ 5 MB，每块隔 2.4 秒，超出提示「回到同一网络再取」 |
| 文件中转 | 单个 ≤ 100 MB，分 64 KB 一块 | 单个 ≤ 3 MB，每块隔 2.4 秒，超出提示「回到同一网络再传」 |

### 7. 这版不做

- 手机通知同步到岛上（类似 KDE Connect）：只有 Android 能做，iOS 不允许读其他应用的通知，以后单独评估。
- 远程看屏和点选操控：见上面「桌面视图」（`E113.9`）；连续画面、按坐标点和组合键不做。
- 翻译、AI 服务、截图触发：手机自己就有，或和 `E113.9` 重叠。

### 8. 中继房间保护：房主证明、一次性配对房与解配平滑换房

盲中继不存账号和设备表，房间准入与生命周期由以下四条规则保证（`mobile-bridge` 0.20.1 起）：

1. **`mobile` 永远不能顶掉 `desktop`**：
   - 中继（`packages/mobile-relay/src/rooms.mjs`）在同名 `deviceId` 重连替换前先核对角色：若房内已有连接是 `role: "desktop"`，任何 `role: "mobile"` 的入房请求（即使冒用电脑的 `deviceId`）一律以 `ROLE_CONFLICT`（关闭码 `4409`）拒绝，绝不关闭或覆盖在位 `desktop`。
   - 单设备并发连接上限按 `(roomId, deviceId)` 计数，避免外部连接在其他无关房间冒用电脑 `deviceId` 占满槽位。
2. **无状态房主证明（`r2-` 房间号与 `roomProof`）**：
   - 电脑在本地密钥库（`secrets/v1`）生成并持有一份 P-256 房间秘密 `roomSecret`（不发给中继、不写入明文 `devices.json`），导出 65 字节未压缩公钥 `pk`，由 `roomId = "r2-" + base64url(SHA-256("fuyu-room/v2|" || pk)).slice(0, 32)` 派生房间号（35 个 URL 安全字符，兼容原有 8–128 字符房间号格式）。
   - `role: "desktop"` 入房时在 `join` 帧携带 `roomProof: { v: 2, pk, ts, nonce, sig }`，其中 `sig` 是用房间私钥对 `"fuyu-room-proof/v2|<roomId>|<deviceId>|<ts>|<nonce>"` 做出的 ECDSA P-256 SHA-256 签名。
   - 中继无状态校验三件事，不落盘、不存房间表：① `pk` 按同一哈希算出的房间号必须恒等于 `join.roomId`；② `ts` 与中继当前时间差不超过 ±5 分钟，且 `(roomId, nonce)` 未在 10 分钟防重放窗口内出现过；③ `sig` 通过 `pk` 验签。验过的新 `desktop` 连接允许替换同房间自己残留的半开旧连接；时间差超限回 `ROOM_PROOF_CLOCK`（`4401`，自建和官方都一样，电脑设置页会写明「电脑时间不准」），其余验不过的回 `ROOM_PROOF_INVALID`（`4401`）拒绝，不影响已在房内的合法电脑。
   - **兼容策略**：官方模式（`FUYU_RELAY_MODE=official`）强制要求 `desktop` 只能进入 `r2-` 房间号并携带有效 `roomProof`（未带或仍用旧房间号回 `ROOM_PROOF_REQUIRED` / `4401`）；自建中继默认保留老版无 `r2-` 前缀、不带 `roomProof` 的房间号照常入房（老电脑连新自建中继无需改配置），但任何以 `r2-` 开头或附带 `roomProof` 的 `desktop` 入房在自建中继上同样强制验 `roomProof`；老版自建中继会忽略 `join` 里多余的 `roomProof` 字段，把 `r2-` 当普通房间号转发（新电脑连老自建中继照常工作）；手机入房不带 `roomProof`，老手机连 `r2-` 房间无需改动。
3. **解除配对后平滑换房（其余手机零失联）**：
   - 无论在电脑设置里点「吊销」还是手机端调 `device.unpair` 解除配对，电脑都会立即生成新的 `roomSecret` 与新正式房间 `newRoom`，先存进本地密钥库，存好后加密 `welcome` 才开始只下发 `newRoom`。存不进去（例如钥匙串锁着）会重试 3 次，仍不行就继续用旧房间并写日志，等下次移除手机再换：否则电脑重启会退回旧房间，而手机已经只认新房间。被移除的手机留在旧房间里也通不过握手。第一次升级到 `r2-` 房间时同理，存不进去就先用原来的房间。
   - 若解配后已无任何剩余配对手机，电脑直接关闭旧房间连接，只驻守 `newRoom`。
   - 若还有其余已配对手机（含当时在线走中继的手机，以及当时离线、唤醒后只能走中继的手机）：电脑把旧房间转入并行过渡列表 `retiringRooms`（保存在本地密钥库，重启不丢，每台手机只挂在它还认得的那一个旧房上，没有手机需要的旧房立刻收掉，所以连着移除几台也不会把离线手机认得的房间挤掉；单房最长保留 **30 天**），同时连接 `newRoom` 和过渡旧房：
     - 已撤权的手机已被从 `DesktopGateway` 配对表移除，即便再进过渡旧房也无法通过 3DH 握手（回 `not-paired`），更拿不到 `welcome` 里的 `newRoom`；
     - 其余原本在线于旧房的手机会在换房时收到重连触发（或下次重连），连上后在加密 `welcome` 中拿到 `newRoom` 并自动写入手机钥匙串（老手机已具备 `mergeEndpoints` 自动更新能力）；
     - 当时离线、在蜂窝网络下只能走中继的剩余手机，之后上线连入过渡旧房时同样完成 3DH 握手、从 `welcome` 收到并持久化 `newRoom`、发回加密 `ready` 帧；
     - 电脑按 `deviceId` 记录每台剩余手机是否已在换房后完成握手拿到 `newRoom`：一旦所有剩余手机都已确认，**立即提前关闭并清退过渡旧房**，不必干等 30 天。
   - **到期未确认的兜底**：若某台手机连续离线超过 **30 天**仍未连过中继，30 天到期后过渡旧房自动关闭弃用；该手机下次回到与电脑同一 Wi‑Fi（局域网直连或 mDNS 发现）或同一 Tailscale 网络直连成功时，会从直连握手的加密 `welcome` 中自动更新为最新 `newRoom`，无需重新配对。
4. **配对二维码使用一次性短时配对房**：
   - 点「生成配对二维码」时，若开启了中继，电脑单独生成一间仅本次配对有效的临时 `r2-` 配对房写入二维码（绝不把长期正式房间放进二维码），临时驻守最长 5 分钟（`PAIRING_TTL_MS`）。
   - 新手机扫码握手成功后，加密 `welcome` 下发电脑真正的长期正式房间，手机立即保存正式房间；一旦配对码被消费（且配对房无活跃会话）、用户点「作废」或 5 分钟到期，电脑永久关闭并丢弃该临时配对房。任何拍到过期或已作废二维码的人拿到的都只是已关闭的死房间号，无法触碰正式房间。

## 分几步、开哪些任务

| 任务 | 内容 | 前置 | 验收要点 |
|---|---|---|---|
| `E113.12` | 网关通用通道（`surfaces.*`）、`fuyu.mobile/v1` 登记服务、`mobile-grants/v1` 授权关口、清单 `fuyu.mobile` 校验、三档授权表、审计和岛上提示；内置适配器先接剪贴板 | `E113.5` | 授权表只有设置窗口能写；超出清单的方法被拒；限速和审计有单测 |
| `E113.13` | 手机剪贴板页：历史、搜索、筛选、发到电脑、粘到光标处、敏感条目不传、图片按链路取 | `E113.6`、`E113.12` | 局域网和中继各测一遍；敏感条目在手机上不出现；粘贴到 VS Code 成功并在岛上提示 |
| `E113.14` | 手机「电脑」页：音乐、声音与屏幕、计时器、文件中转、动作的适配器和格子，加通用卡片渲染和「插件权限」页 | `E113.12` | 三档授权在手机上表现正确；第三方示例插件（天气）能以 `status` 卡片出现 |

AI 代理会话（列表、会话记录、工具调用）走的方法和字段另见 [mobile-agent-protocol.md](mobile-agent-protocol.md)。

## 已拍板（2026-12-10）

1. **剪贴板怎么开**：只读和可写默认开（2026-12-11 用户改定，原来默认关），一个开关管「看历史」「发到电脑」；「粘到光标处」（控制档）2026-12-11 定为默认关，2026-12-17 用户改定为默认开，可单独关；手动打开仍二次确认。
2. **控制档的岛上提示**：第一次立即提示，之后同一台手机、同一插件 1 分钟内合并成一条；审计逐条记，不合并。
3. **市场审核**：声明了 `fuyu.mobile` 的第三方插件在市场审核时单独标出：只有只读面板标黄；含可写或控制档的标红，必须人工看过源码才能上架。


## 默认值变更（2026-12-17，用户定，E113.19.63）

用户确认「按这套方案改默认值」。落地后的事实：

- 内置面板：音乐、计时器、文件中转（可写）和剪贴板粘到光标处、音量与亮度防休眠、动作、桌面视图（控制）默认开；手机面板里没有待办或笔记这一项，原清单里的「待办与笔记」按计时器处理。第三方插件的手机面板仍默认关。「用电池时也保持唤醒」没有改，仍默认关。
- 老用户：`mobile-surface-grants.json` 多了可选字段 `defaultsEpoch`，`GRANTS_VERSION` 没改。读到没有 `defaultsEpoch` 的文件（或没有文件）时，只要「文件里有记录」或「手机桥的设备簿里有配对设备」，就把旧默认关、新默认开、且没存值的内置项逐档补写成「关」；不管判成什么，第一次加载都把授权文件连同 `defaultsEpoch: 1` 写下来（授权表可以是空的），所以之后才配对手机的新装用户不会被重判成老用户，补写也只跑一次。设备簿是 `<fuyuHome>/plugins-v3/data/@fuyu/mobile-bridge/devices.json`，和授权文件同在 `fuyuHome` 下（换数据目录两者一起搬），内核用授权文件所在目录拼出它；只看 `devices` 数组里有没有字段齐全的设备，不看文件在不在（手机桥首次启动就会写出没有设备的文件）。设备簿读不出、不是对象或 `devices` 不是数组：按老用户。
- 各类用户的结果：已配对手机的老用户（不论授权文件有没有、是不是空的）和文件里有任何记录的老用户，旧默认关的项继续是关，显式开和关都保留；真正新装（没有配对设备、文件没有记录）七项全开，之后再配对也不变回关；设备簿里只有被吊销后留下的空数组的人按新装算；只有第三方记录的用户，内置项也被固定为关。分不清的只有一类：没有配对设备、授权文件为空、但曾经把某项打开又关回旧默认的人（那个「关」当年被清掉了），会变成开。
- 需要用户点一次的授权放在装完后的「允许」框，只对手机远控（`@fuyu/mobile-bridge`）列出五项：手机可以批准 AI 代理的操作（审批最高档）、桌面操控（替你点击、输入，看窗口列表、界面文字和截图不需要它）、手机连着时电脑不休眠、手机可以调音量和声音输出、手机可以调屏幕亮度。每项默认勾选、可逐项取消，点「允许选中的 N 项」才生效；已授过的项不再列出，已有审批档不升级。设置页的批量「一键允许全部」不带审批。没点允许就仍是未授权。
- 授权文件在但坏了、读不出或版本不对：按旧默认（关）处理，且不改写原文件；文件不存在才算没有文件。手机桥 `config.json` 存在但坏了、是数组或空值、是目录或读不出时，三项（开启、允许远程控制桌面、保持唤醒）同样按旧默认关，不改写原文件；只有文件不存在才算新装、按新默认。App 的 `fuyu.push.v1` 值不是对象时当作新装；读存储抛错时 App 按关处理。
- 系统层的辅助功能和屏幕录制（macOS）仍只能用户在系统里点。

依据和逐项清单见 [remote-control-defaults.md](../../investigations/mobile/remote-control-defaults.md)。
