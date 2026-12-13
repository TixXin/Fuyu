# 手机 App 上线走查（E113.19.2）

2026-12-13 做的。上线标准见 [mobile-app-launch-plan.md](../../architecture/mobile-app-launch-plan.md)，总 issue #2058。

## 结论

**现在不能上线。**锁屏提醒在手机上整个没接上（L-55，P0）；另有 6 条 P1、16 条 P2 没解决（含别的会话改过但还没复核的）。换网络、性能、稳定性、iPad、真机这几项还没有任何证据。

三批修复已复核（首页、电脑页、审批页 `b385cd89c`；设置、配对和其余页 `8b21d750e`、`3a335618c`；会话页和往前翻历史 `8ec5e7076`、`504ddf5de`、`1b96533c4`），修好的条目后面有标记。**现在最要紧的是 L-55（锁屏提醒在 iPhone 和安卓上都不工作）**，其次 L-51、L-56。L-42 到 L-45 在 `c7a1ae19c` 又改过，还没复核。L-46 的隐私政策页送审前要补上。

最初最该先修的五条：

1. **L-03** 审批页在出错、离线时显示「没有等你处理的审批。」，用户会以为没事要批。
2. **L-04** 「取消配对」只删了手机这一头，电脑照样认这台手机，再点一下直接连上。
3. **L-05** 第一次用的人不知道电脑要先装「手机远控」插件，会卡在第一步。
4. **L-06 / L-07 / L-08** 电脑端方法报错或版本旧时，首页和电脑页一直转圈，会话页没有重试。
5. **L-12 / L-13** 系统字号调大后布局坏掉；未配对首页不能滚动，「连接」按钮会被挤出屏幕。

会话页的两个新功能是后补看的，其中 **L-42**（停在底部时页面不跟新内容，边写边显示的回复写在屏幕外）和上面五条一样要紧。

## 怎么测的

- iOS：模拟器 iPhone 17（iOS 27.0），开发包 + Metro，连本机假电脑 `scripts/mobile/fake-desktop.mjs`。没连过任何真电脑。
- **代码版本**：主体走查用的是 12:03 启动 Metro 时的代码（约等于 `21283b726`；Metro 带 `CI=1`，之后的改动没进包）。P0 和审批相关在 `b7d126a60` 上复核过。走查期间另外合进来的回复边写边显示、取完整输出、「本会话都允许」、推送原生底座**没走查**。
- 下面的行号按 `b7d126a60`，路径相对 `src/mobile/`。
- 看完整输出、边写边显示、「正在做什么」（L-42 到 L-45）另在 `b385cd89c` 上补看，用固定快照的 Metro。这时 E113.19.6 的改动已合入，看到 L-20 已改，它改的其他条目没复核。
- 截图在本机 `~/.fuyu-dispatch/agy-mobile/shots/`，不进仓库。
- 「看代码」的条目是读代码得出的，没在模拟器里复现。

## 问题单

级别：P0 用不了、丢数据或误批；P1 上线前必须修；P2 最好修。「归」是派给哪个任务。

### P0

**L-01 · P0 · 已修 · 首页行内审批、审批卡**
命令只显示前 2 行 / 8 行就能点「批准」，藏在后面的 `rm -rf` 看不到。`cadcad703`（E113.19.10）修了：看不全时按钮变成「看全文再批准」。复核：`ctl approve danger`，通过。截图 `home-inline-approve-truncated`、`approvals-long-command`（修前），`verify-home-danger`、`verify-approvals-expanded`（修后）。

**L-02 · P0 · 已修 · 审批卡**
改文件的审批只显示路径，看不到改了什么。同一提交修了：显示红绿改动和全部参数。复核：`ctl approve edit`，通过。截图 `verify-approvals`。

**L-55 · P0 · 锁屏提醒 · 归 E113.19.7**
- 复现：iPhone 上进设置 › 锁屏提醒。
- 现在：写「网页版没有锁屏提醒，请在手机 App 里使用。」；首页、审批页也不出说明卡。`062c97f0c` 起如此。
- 原因：三处导入带了 `.ts` 后缀（`src/push/index.ts:9`、`app/_layout.tsx:12-13`），Metro 取网页版空实现，不取 `.native.ts`。iOS 和安卓的包里都只有 `system.ts`、`useNotificationTaps.ts`，申请权限、取令牌、登记、点通知跳转在真机上都不会跑。
- 应该：导入不带后缀，让 Metro 按平台选；改完在包里确认有 `system.native`。修好后设置页、说明卡、拒绝权限的出路要重新看一遍。

### P1

**L-03 · P1 · 审批页 · 归 .6**〔已修，复核通过 `b385cd89c`〕
- 复现：`ctl scenario errors` 打开审批页；或连上后 `ctl down` 再看审批页。
- 现在：显示「没有等你处理的审批。」。
- 应该：出错写「没拿到审批列表」加重试；离线写电脑没连上、这里可能有漏的。
- 改：`app/(tabs)/approvals.tsx:40-55`、`src/ui/approvals/useApprovals.ts`。截图 `approvals-offline`。

**L-04 · P1 · 设置、我的电脑 · 归 .10（丙组；电脑端另开）**〔已修，复核通过 `8b21d750e`：在线、离线补删、老电脑、删完重新配对四种都对〕
- 复现：配对后点「取消配对」→ 首页「找到电脑」→ 点连接。
- 现在：直接连上，电脑不弹确认；确认框却写「取消后要在电脑上重新生成配对码，再扫一次才能连。」。
- 应该：取消时让电脑删掉这台手机（离线就下次连上补删）；做不到之前文案写实话，并提示去电脑上「手机远控」里移除。
- 改：`src/core/connection.ts:275`（`forget` 只清本地）、`src/i18n/zh.ts:133` 和 `en.ts`；电脑端要在 `packages/mobile-client/src/gateway.mjs` 和 `plugins/v3/official/mobile-bridge/` 加「移除自己」。

**L-05 · P1 · 未配对首页、配对步骤 · 归 .6（引导）**〔已修，复核通过 `b385cd89c`、`d7d3c817a`；指向的官网另见 L-46〕
- 现在：首页和「配对码在哪」只写「设置 › 手机远控 › 生成配对二维码」，没说要先在电脑上装「手机远控」插件；这个插件默认只在一个引导组合里带上（看代码：`docs/features/onboarding-bundles.json`），没装就找不到这个菜单。
- 应该：第一步写「电脑上浮屿 → 插件 → 装手机远控」，并给电脑版下载地址。
- 改：`src/ui/home/EmptyHome.tsx`、`src/ui/home/PairStepsSheet.tsx`、`src/i18n/zh.ts`、`en.ts`。截图 `home-unpaired`、`home-steps-sheet`。

**L-06 · P1 · 首页会话列表 · 归 .6**〔已修，复核通过 `b385cd89c`〕
- 复现：`ctl scenario errors`。
- 现在：一直转圈（等了 30 秒以上），没有文字。
- 应该：几秒后显示出错原因和重试。
- 改：`src/ui/home/SessionList.tsx:70-71`、`src/core/useFleetRpc.ts`。截图 `home-error-spinner`。

**L-07 · P1 · 电脑页、桌面视图 · 归 .6**〔已修，复核通过：电脑页 `b385cd89c`，桌面视图 `3a335618c`〕
- 复现：`ctl scenario errors` 或 `old`，进电脑页。
- 现在：一直「正在读取电脑上的功能…」；老版本也不说版本太旧。
- 应该：出错给原因和重试；老版本写要升到哪个版本。
- 改：`app/computer.tsx:54`、`app/desktop.tsx:71`、`:87`、`src/ui/computer/useSurfaces.ts`。截图 `computer-error`、`computer-old-desktop`。

**L-08 · P1 · 会话页 · 归 .6**〔复核没过 `504ddf5de`：没在运行的会话，出错、超时、离线三种卡和重试都对，重试后输入框的字还在；运行中的会话仍看不到，见 L-56〕
- 复现：`ctl scenario errors`，进任意会话。
- 现在：只有一行「连接失败，再试一次。」，没有按钮。
- 应该：加「重试」。
- 改：`app/session.tsx:226`、`src/ui/session/useTranscript.ts`。截图 `session-error`。

**L-09 · P1 · 待办 · 归 .6**〔已修，复核通过 `3a335618c`〕
- 复现：`ctl scenario errors`，进待办。
- 现在：列表空白，没有任何提示。
- 应该：出错提示加重试。
- 改：`app/(tabs)/todos.tsx:101`。

**L-10 · P1 · 会话页停止 · 归 .6**〔已修，复核通过 `8ec5e7076`：停止键不再出现，输入框上方写版本太旧〕
- 复现：`ctl scenario old`，进运行中的会话点停止。
- 现在：提示「连接失败，再试一次。」。
- 应该：写电脑上的浮屿版本太旧，升级后才能从手机停止（或不显示停止按钮）。
- 改：`app/session.tsx:129-137`。截图 `session-old-stop`。其他新方法在老版本上的表现没测。

**L-11 · P1 · 扫码 · 归 .6**〔已修，复核通过 `3a335618c`；按钮能跳系统设置，模拟器停在设置首页，是否直达浮屿那一页要真机看〕
- 复现：拒绝相机权限后进扫码。
- 现在：只有「扫码要用相机。」，没有出路（代码里没有任何 `openSettings`）。
- 应该：加「去系统设置打开」按钮。
- 改：`app/scan.tsx`。截图 `scan-no-camera`。

**L-12 · P1 · 未配对首页 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`〕
- 复现：iPhone SE，系统字号调大。
- 现在：页面不能滚动，XXXL 时底部「扫码连别的电脑」被切；最大字号时「连接」整个在屏幕外。
- 应该：整页可滚动。
- 改：`src/ui/home/EmptyHome.tsx:90` 起。截图 `se-home-found-xxxl`、`se-home-found-ax5`。

**L-13 · P1 · 全部页面 · 归 .11**
- 复现：`xcrun simctl ui "iPhone 17" content_size accessibility-extra-extra-extra-large`。
- 现在：大标题只剩一两个字（「假电…」「待…」），状态胶囊文字被切半，批准 / 拒绝文字被切，审批卡标题变「Ba…」。XXXL（非辅助功能档）正常。
- 应该：大标题和胶囊设 `maxFontSizeMultiplier`，按钮用最小高度不用固定高度，并排的格子在大字号时改单列。全仓库现在没有一处限制。
- 改：`src/ui/home/HomeTopbar.tsx`、`PairedHome.tsx`、`src/ui/Screen.tsx`、`src/ui/approvals/ApprovalCard.tsx`、`src/ui/session/ModeBar.tsx`、`src/ui/computer/`。截图 `home-bigfont`、`approvals-bigfont`、`session-bigfont`、`computer-bigfont`。
- 第二批复核时已配对的子页面也一样：「连接诊断」「自托管服务器」「桌面视图」「文件中转」「待办」的标题只剩一个字加省略号，「急停」两个字撑出按钮，「照片和视频」只剩「照…」。截图 `review-ax-todos`、`review-ax-desktop`、`review-ax-files`。
- 第三批复核时会话页运行选项条里的「默认」也被切掉一半。

**L-14 · P1 · 电脑页 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`〕
- 复现：开 VoiceOver（或 `inspect`）看电脑页。
- 现在：「正在播放」「声音与屏幕」「计时器」「动作」、插件卡每个都是一个「停用」的整块，里面的切歌、音量、静音按钮点不到。
- 应该：不可点的格子用 `View`，让里面的按钮各自可读。
- 改：`src/ui/computer/Tile.tsx:19-30`（`Pressable` 带 `accessibilityLabel` 又 `disabled` 会把子元素合并）。

**L-15 · P1 · 多屏点按区域小于 44 pt · 归 .11**

下面是加上 `hitSlop` 后仍不够的（高度，pt，约数）：

| 位置 | 现在 | 改哪里 |
|---|---|---|
| 设置里每一个可点的行（管理电脑、取消配对、连接诊断） | 约 18 | `app/(tabs)/settings.tsx:92` 的 `row` |
| 授权页「只读 / 可写 / 控制电脑」 | 24 | `app/grants.tsx:101` |
| 首页连接状态胶囊 | 26 | `src/ui/home/HomeTopbar.tsx:54` |
| 配对步骤里的「发链接」 | 26 | `src/ui/home/PairStepsSheet.tsx:85` |
| 电脑页的静音、防休眠、动作，桌面视图的「元素列表」 | 30 | `src/ui/computer/Tile.tsx:64` 的 `chip` |
| 长回复「显示全部」 | 约 31 | `src/ui/session/FoldText.tsx:17` |
| 排队消息的 × | 约 32 | `src/ui/session/OutboxList.tsx:43` |
| 剪贴板的分类胶囊、文件传输按钮 | 32 | `app/clipboard.tsx:145`、`src/ui/files/TransferRow.tsx:78` |
| 「拒绝并附一句话」、运行选项单选项 | 约 36 | `src/ui/approvals/ApprovalCard.tsx:163`、`src/ui/session/RunOptions.tsx` |
| 「粘贴配对码」「扫码连别的电脑」「给这台手机起个名字」 | 33–38 | `src/ui/home/EmptyHome.tsx:51`、`src/ui/PasteCodeButton.tsx` |
| 首页离线「现在重连」 | 38 | `src/ui/home/PairedHome.tsx:59` |
| 扫码页「取消」 | 约 39 | `app/scan.tsx:56` |

**L-16 · P1 · 设置 · 归 .10（丙组），链接内容归 .12**〔已修，复核通过 `3a335618c`；反馈只给 GitHub 和官网两条路；许可内容另见 L-53〕
- 现在：关于里只有版本和连接诊断，设计稿里的隐私政策、支持与反馈、开源许可都没有。
- 应该：上架要求 App 里能打开隐私政策；反馈和许可一起补上。
- 改：`app/(tabs)/settings.tsx`。

**L-41 · P1 · 会话页 · 归 .10（甲组；电脑端另开）· 看代码**〔已修，复核通过 `1b96533c4`：2000 条翻到第 1 条，10 次加载位置都没跳；老版电脑的提示另见 L-58〕
- 现在：「加载更早」只能点一次，最多看到最近 200 条，之后按钮消失，也没说前面还有。2000 条的会话翻不到头。
- 原因：手机点一次就记成「已展开」（`src/ui/session/useTranscript.ts:120-134`），一页 200 条（`src/core/transcriptSync.ts:7`）；手机桥和电脑端的一页上限也是 200，而且 `cursor` 只能往后取。
- 应该：能一直往前翻。`transcript.tail` 加「取某条之前」的参数（`plugins/v3/official/mobile-bridge/src/handlers.ts:116`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/`），手机按页往前取；老版电脑没有这个参数时写明只能看最近 200 条。

**L-42 · P1 · 会话页 · 归 .10（甲组）**
- 复现：进运行中的会话停在底部，`ctl stream s-run done`。
- 现在：页面不跟着往下走，整段回复写在屏幕外，只冒出「↓」蓝点；点「↓」到底后内容又继续长到屏幕外，有时连「↓」都没有。停在底部时来一条普通回复（`ctl append`），底部的状态行也被挤出去一半。有审批卡时（`ctl stream s-need`），临时气泡插在审批卡上面，「批准」一路被推出屏幕。
- 应该：在底部就一直贴底，审批卡留在眼前；往上翻着读时保持不动（这一点现在是对的，改的时候别弄坏）。
- 改：`app/session.tsx:174-218`。倒置列表开了 `maintainVisibleContentPosition` 又没有贴底阈值，临时气泡放在 `ListHeaderComponent` 里长高时列表保持原位。截图 `session-stream-not-following`、`session-stream-over-approval`。

**L-46 · P1 · 设置 › 隐私政策、配对步骤里的官网 · 归 官网（不在 .10）**
- 现在：`https://fuyu.ing/privacy` 打开是 404 或 522（14:07 左右连试 7 次没有一次 200），官网源码 `src/website/` 里也没有隐私政策页；首页 `https://fuyu.ing/` 7 次里 6 次正常、1 次 522，另一次单独试也是 522。
- 应该：隐私政策页上线后再送审（商店要求能打开）；查官网偶发 522。
- 改：`src/website/` 加页面并部署；链接在 `src/ui/settings/aboutLinks.ts:2`。
- 统筹说明（12-13 下午）：隐私政策页还没建，点开打不开属正常，修建之前不用重复报。

**L-51 · P1 · 添加第二台电脑（扫码页、粘贴配对码）· 归 .10（丙组）**
- 复现：先配好一台；第二台假电脑出配对码后暂停它的进程（`kill -STOP`，当作电脑没回应）→「添加电脑」→「改用粘贴配对码」→ 粘贴，转圈时点弹层「取消」，再点左上「取消」→ 恢复进程。
- 现在：两个页面都关了，第二台照样配上（首页「2/2 台在线」，电脑端「已配对 1」）。
- 应该：点了取消就停止配对。
- 改：`app/scan.tsx`，弹层关闭和左上「取消」在配对中时调 `connection.cancelPairing()`（现在只有未配对首页的「取消」会调）。摄像头扫码走同一条路（看代码，没实测）。截图 `review-cancel-still-paired`。

**L-56 · P1 · 会话页 · 归 .10（甲组）**
- 复现：`ctl scenario errors`，进一个运行中、这次还没打开过的会话（`s-need`）。
- 现在：整页空白，只有「正在生成回复」，没有出错说明，也没有重试，等多久都一样。
- 原因：读失败时消息记成空列表（`src/ui/session/useTranscript.ts`），只要会话在运行，`src/ui/session/sessionControl.ts:109` 就判成「就绪」，出错卡出不来。`c7a1ae19c` 没动这两处。
- 应该：一条消息都没有且读失败时，照样给出错卡和重试。截图 `review-s-errors-working`。

### P2

**L-17 · P2 · 会话页 · 归 .10（甲组）**〔已修，复核通过 `8ec5e7076`〕点停止成功后没有任何反馈。应该显示「已发停止」直到状态变化。改 `app/session.tsx:129-137`、`src/ui/session/Composer.tsx`。

**L-18 · P2 · 会话页 · 归 .10（甲组）**〔已修，复核通过 `8ec5e7076`：发送后紧接着的第二下没打断代理，过一会儿再点能停〕发送后发送键原地变成停止键，手快连点两下可能打断代理（按界面位置推断，没实测连点）。应该：刚切换后停止键短时间不可点。改 `src/ui/session/Composer.tsx`、`primaryAction.ts`。

**L-19 · P2 · 会话页离线 · 归 .10（甲组）**〔已修，复核通过 `8ec5e7076`：离线时停止键置灰，消息照样排队〕电脑离线时停止键仍是红色可点。应该置灰。改 `src/ui/session/Composer.tsx`。截图 `session-offline`。

**L-20 · P2 · 首页 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`；断线后的标签另见 L-47〕提问类审批写「等你批准」「1 个待批」，其实要回答问题。复现 `ctl approve question`（`b7d126a60` 上仍在）。改 `src/ui/home/SessionRow.tsx`、`sessionMeta.ts`。截图 `verify-home-question`。

**L-21 · P2 · 会话页 · 归 .10（甲组）**〔已修，复核通过 `504ddf5de`：加载更早不冒蓝点，末尾真来新消息才冒〕翻「加载更早的消息」后「↓」按钮冒出新消息蓝点。应该只算末尾新增的。改 `app/session.tsx:72-79`。截图 `session-long-earlier`。

**L-22 · P2 · 首页 200 个会话 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`〕`ctl scenario many`：标题和剪贴板卡常占约 35% 屏高，没有搜索。应该随列表滚走，会话多时给搜索。改 `src/ui/home/PairedHome.tsx`、`SessionList.tsx`。截图 `home-many`。

**L-23 · P2 · 首页多台全离线 · 归 .6**〔已修，复核通过 `b385cd89c`；有缓存列表时另见 L-49〕只有「0/3 台在线」「还没拿到会话列表」，没说下一步。改 `src/ui/home/ComputerSections.tsx`。截图 `home-offline-multi`。

**L-24 · P2 · 首页空会话 · 归 .6**〔已修，复核通过 `b385cd89c`〕「电脑上还没有 AI 会话。」之后没有指引（在电脑上开一个 Claude Code / Codex 就会出现）。改 `src/ui/home/SessionList.tsx`、`src/i18n/zh.ts` 的 `sessionsNone`。截图 `home-empty`。

**L-25 · P2 · 电脑页、审批 · 归 .6**〔已修，复核通过 `b385cd89c`〕没权限时格子只写「在电脑上打开」，审批写「这条只能在电脑上处理。」，都不说为什么、怎么开。复现 `ctl scenario no-permission`。改 `src/ui/computer/Tile.tsx`、`src/ui/approvals/ApprovalCard.tsx`、i18n。截图 `computer-no-permission`、`approvals-no-permission`。

**L-26 · P2 · 黑话 · 归 .10（首页归乙组，其余丙组）**〔已修，复核通过：首页 `b385cd89c`，其余 `3a335618c`〕「E2EE · LAN」（`src/ui/home/PairedHome.tsx:26`、`EmptyHome.tsx:92`）、「L2 亮屏操控」（`src/i18n/desktopZh.ts:4`）、「mobile-relay，Docker Compose」（`src/i18n/zh.ts:214`）、诊断页「WebCrypto / URL / TextDecoder」（`app/diagnostics.tsx`）。换成人话，技术细节收进诊断页的折叠区。

**L-27 · P2 · 桌面视图 · 归 .10（丙组）**〔已修，复核通过 `3a335618c`〕急停后同时出现两条内容重复的横幅（倒计时条和「已急停」提示）。留一条。改 `app/desktop.tsx`、`src/ui/desktop/TierBanner.tsx`。截图 `desktop-view-stopped`。

**L-28 · P2 · 桌面视图 · 归 .11**截图上的编号框在读屏里合成一个元素「7, 8, 结果」。每个框单独可点可读。改 `src/ui/desktop/ShotView.tsx`。

**L-29 · P2 · 读屏名字 · 归 .11**授权页每个插件的档位按钮都只叫「只读」「可写」；我的电脑里每个垃圾桶都叫「取消配对」。名字里带上插件名、电脑名。改 `app/grants.tsx:63`、`app/computers.tsx:46`。

**L-30 · P2 · 电脑页计时器 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`〕垃圾桶不确认就删。改 `src/ui/computer/TimersTile.tsx:48`。

**L-31 · P2 · 设置 · 归 .10（丙组）**〔已修，复核通过 `3a335618c`〕「官方托管 · 即将推出」的占位项上架版不该出现（审核常拒）。.9 做完就启用，做不完先藏。改 `src/ui/settings/LinkModeCard.tsx`。

**L-32 · P2 · 待办 · 归 .10（丙组）**〔已修，复核通过 `3a335618c`〕期限显示原样「2026-12-15」；删除只能长按。按系统语言格式化日期，加左滑删除。改 `app/(tabs)/todos.tsx:116-121`。

**L-33 · P2 · 诊断 · 归 .10（丙组）**〔已修，复核通过 `3a335618c`〕没有记录时的说明文字靠右缩进，像排版坏了。改 `app/diagnostics.tsx`。截图 `diagnostics`。

**L-34 · P2 · 文件 · 归 .6 · 看代码**〔已修，复核通过 `3a335618c`〕下拉刷新的转圈固定为 `false`；读取出错显示成空架子。改 `app/files.tsx:97`。

**L-35 · P2 · 首页 · 归 .6**〔已修，复核通过 `b385cd89c`〕正式界面里还留着演示假数据：打开 `fuyu:///?demo=found` 出现假的「MacBook Air」。做演示模式时换掉。改 `app/(tabs)/index.tsx:14`、`:46` 起。截图 `home-demo-link`。

**L-36 · P2 · 减弱动态效果 · 归 .11 · 看代码**弹层的滑入和淡入没跟随（水母、配对舞台、流式气泡已跟随）。改 `src/ui/InputSheet.tsx`、`desktop/ElementList.tsx`、`session/ChangesCard.tsx`、`session/RunOptions.tsx`、`home/PairStepsSheet.tsx`。

**L-37 · P2 · 安卓扫码页 · 归 .10（丙组）**〔复核没过 `3a335618c`：iPhone 浅色模式下扫码页的时间和电量仍是黑字黑底，深色模式才看得见。页面里加的 `<StatusBar style="light" />` 在全屏弹出页上没生效，改成给 `app/_layout.tsx` 的 `scan` 路由设浅色状态栏再验。安卓没复看。截图 `review-scan-statusbar-light`〕黑底上状态栏是深色字，时间和电量看不见。应该这一页用浅色状态栏。改 `app/scan.tsx`。在模拟器里 12-11 装的安卓发布版上看到（那台模拟器当时别的会话也在用，可能受干扰，安卓待重测）；按现在的代码，这一页确实没设状态栏样式。截图 `android-scan`。

**L-38 · P2 · 会话页标题 · 归 .10（甲组）**〔已修，复核通过 `8ec5e7076`〕只写代理名，不写项目文件夹（设计稿有），多个会话分不清。改 `app/session.tsx` 顶栏。

**L-39 · P2 · 首页连接中 · 归 .10（乙组）**〔已修，复核通过 `b385cd89c`〕状态写「正在连接…」，下面的卡片却写「电脑可能睡着了…」且没有按钮。连接中换一句话。改 `src/ui/home/PairedHome.tsx:39`。安卓上看到，可能受干扰、待重测；按代码，连接中确实走这条文案。截图 `android-after-reload`。

**L-40 · P2 · 添加第二台电脑 · 归 .10（丙组）· 看代码**〔复核没过 `8b21d750e`：函数改了，但已配对时没有按钮会调到它，见 L-51〕已经配过一台时 `cancelPairing` 直接返回，配对中取消不掉。改 `src/core/connection.ts:181-182`。

**L-43 · P2 · 会话页 · 归 .10（甲组）**本轮有改动时，临时气泡在「改了 N 个文件」卡下面，写完后正式消息落到卡上面，文字跳一下。气泡和正式消息放在同一个位置。改 `app/session.tsx:193-218`。

**L-44 · P2 · 会话页工具卡 · 归 .10（甲组）**还在跑的命令写「运行了」。没有结果的调用用进行时（「正在运行」）。复现 `ctl tool s-run 45`。改 `src/ui/session/ToolCard.tsx:65`、`toolLabel.ts`。截图 `session-working-status`。

**L-45 · P2 · 会话页「正在做什么」 · 归 .10（甲组）**「正在运行 pnpm test:changed · 已用 6 分 03 秒」里的时间是整轮的，这条命令刚开始几秒。写成「这一轮已用」。改 `src/i18n/sessionZh.ts:92` 和英文。截图 `session-working-status`。

**L-47 · P2 · 首页断线 · 归 .10（乙组）**提问类会话在连着时写「等你回答」，断线后写「断开前：等你批准」（英文 `Needs approval`）。断线时分不出类型就写「等你处理」。改 `src/ui/home/SessionRow.tsx`。截图 `review-home-revoked`。

**L-48 · P2 · 首页，电脑端移除了这台手机 · 归 .10（乙组）**卡片正文写对了「电脑已经取消了这台手机的配对，请重新配对」，标题却是「电脑没连上」，唯一的按钮是「现在重连」，点了没用。标题改成配对已取消，按钮改「重新配对」。两台以上时连这段正文都没有，只有「0/2 台在线」。复现 `ctl revoke`。改 `src/ui/home/PairedHome.tsx:48`、`ComputerSections.tsx`。截图 `review-home-revoked`。

**L-49 · P2 · 首页多台全离线但有缓存列表 · 归 .10（乙组）**只有灰掉的列表和「上次在线」，没有「现在重连」，也没说下一步（没缓存时的统一提示是好的）。改 `src/ui/home/ComputerSections.tsx`。截图 `review-home-offline-multi`。

**L-50 · P2 · 未配对首页、配对步骤，最大字号 · 归 .10（乙组）、引导**「配对码在哪」里的示意图跟着放大，单词一个字母一行，步骤序号被切掉；首页「首次配对怎么开始？」卡片正文被「看步骤」挤成一行一个词。示意图限制放大倍数，「看步骤」换到下一行。改 `src/ui/home/PairStepsSheet.tsx`、`EmptyHome.tsx`。截图 `review-steps-ax5`、`review-home-unpaired-ax5-bottom`。

**L-52 · P2 · 取消配对，电脑回得慢 · 归 .10（丙组）**点确认后没有任何进行中的提示，那台电脑还留在列表里，过一阵弹「电脑现在不在线」，其实在线、只是回得慢。复现 `ctl slow 12000`。点完就显示正在移除，超时写「电脑没及时回应」。改 `src/ui/settings/confirmUnpair.ts`。

**L-53 · P2 · 开源许可 · 归 .10（丙组）**清单只有名字、版本、协议类型和项目链接，而且只列 30 个直接依赖，没有版权声明和协议全文（MIT 这类协议要求随分发附上）。改 `scripts/mobile/gen-licenses.mjs`（带上各包的许可正文和间接依赖）、`src/ui/settings/LicensesModal.tsx`。

**L-54 · P2 · 自托管服务器 · 归 .10（丙组），说明页归官网**页面写「按官网或文档里的说明架一台…」，没有链接，官网源码里也没有这篇（现有说明只在仓库 `packages/mobile-relay/README.md`）。发一篇能打开的说明并在这页给链接。改 `app/self-host.tsx`、`src/website/`。截图 `review-selfhost`。

**L-57 · P2 · 会话页语音，最大字号 · 归 .11**拒绝权限后的卡片占满整屏，对话和输入框都看不见，「知道了」下半截在屏幕外（还能点到，点了就恢复）。卡片里的文字限制放大倍数，或让卡片能滚动。改会话页的语音卡片。截图 `review-voice-denied-en-dark-ax5`。

**L-58 · P2 · 会话页，老版电脑 · 归 .10（甲组）· 看代码**电脑端没有 `transcript.before` 时，「加载更早」点一次后按钮直接消失，没说只能看最近 200 条。在顶部写一句。改 `app/session.tsx`、`src/i18n/`。

## 修复复核（`b385cd89c`，14:00 左右）

- 用当时最新 `main` 的 JS，iPhone 17（iOS 27.0），场景和命令照 E113.19.6 的报告。
- 过了：L-03、05、06、12、14、20、22、23、24、25、30、35（看代码）、39，L-07 的电脑页部分，L-26 的首页部分。审批「看全才能批」没被带坏；200 个会话里搜索时输入框不掉焦点、能接着打字。
- 看过中文浅色、英文深色、最大字号（未配对首页和配对步骤）。文案里写的电脑端菜单路径、按钮名和版本号和源码对得上。
- 没测：窄屏（本机只有 iPhone 17）、大屏、已配对页面的大字号、审批页的 8 秒超时、连接超过 8 秒的提示（连接先超时转成离线）、「减弱动态效果」、真的开 VoiceOver 走焦点顺序（只看了无障碍树）。

## 第二批复核（`8b21d750e`、`3a335618c`，14:10 到 14:35）

- 固定快照的 Metro（`57511fa0b` 时启动），iPhone 17，场景和命令照 E113.19.10 的报告。
- 过了 11 条：L-04、09、11、16、27、31、32、33、34，L-07 的桌面视图部分，L-26 的其余部分。
- 没过 2 条：L-37（扫码页状态栏）、L-40（见 L-51）。
- 另看到的新问题：L-52、L-53、L-54，大字号归进 L-13。
- 看过中文浅色、英文深色、最大字号。授权、操作记录、插件卡、剪贴板、文件、桌面视图的出错态都有原因和重试。
- 没测：安卓（含 L-37 的安卓部分、待办左滑）、窄屏、大屏、摄像头扫码（模拟器没有相机）、支持链接点进浏览器。

## 第三批复核（会话页、往前翻历史、语音，14:35 到 15:00）

- 固定快照的 Metro（`976d1f7c7` 时启动，不含 `c7a1ae19c`），iPhone 17，场景和命令照 `.10` 甲组的报告；假电脑补了 `transcript.tail` 的 `before` 和 `desktop.about` 的 `features`。
- 过了 7 条：L-10、17、18、19、21、38、41。没过 1 条：L-08（见 L-56）。L-42 到 L-45 这轮没看。
- 新问题：L-55 到 L-58。
- 2000 条的会话从末尾翻到第 1 条，加载 10 次，每次停在原来那一条上；点「↓」能回到最新。翻的过程没看出卡顿，没量帧率。
- 语音（`a56692166`）：装着的开发包带语音模块。系统权限弹窗里的说明是清楚的中文；点「不允许」后卡片写明原因，有「去设置」「再试一次」「知道了」；看过中文浅色和英文深色最大字号。「去设置」在模拟器停在设置首页，要真机看。没测：云端识别的同意弹窗和真录音（要先给权限，会用到这台电脑的麦克风，留给真机）、没有语音模块的老开发包（看代码，话筒会隐藏）、安卓。
- 锁屏提醒（`062c97f0c`、`2c9cd854b`）：设置里的入口行和副标题正常；页面和首页说明卡因为 L-55 在手机上出不来，说明卡只读了文案（能看懂、有「打开提醒」「以后再说」）。

## 怎么分给 .10、.6、.11

E113.19.10 走查期间已经开工（`cadcad703`）；统筹另外并给它两条（批完一条后下一条原地顶上的连点误批、零宽和双向控制符藏命令），这里不重复列。.10 的条目按文件分三组，组与组不碰同一个文件：

| 组 | 条目 | 独占文件 |
|---|---|---|
| 甲 会话页 | L-42 到 L-45、L-56、L-58（L-17 L-18 L-19 L-21 L-38 L-41 已修） | `app/session.tsx`、`src/ui/session/{Composer.tsx,primaryAction.ts,useTranscript.ts,ToolCard.tsx,toolLabel.ts}`、`src/core/transcriptSync.ts`、`src/i18n/session{Zh,En}.ts` |
| 乙 首页和电脑页 | L-47 到 L-50（L-12 L-14 L-20 L-22 L-30 L-39、L-26 首页部分已修） | `src/ui/home/{EmptyHome,PairedHome,SessionRow,SessionList,ComputerSections,PairStepsSheet}.tsx`、`sessionMeta.ts`、`src/ui/computer/{Tile,TimersTile}.tsx` |
| 丙 配对、设置和其余页 | L-51 L-37 L-52 L-53 L-54（L-04 L-16 L-27 L-31 L-32 L-33、L-26 其余部分已修） | `app/{scan,self-host,_layout}.tsx`、`src/ui/settings/{confirmUnpair.ts,LicensesModal.tsx}`、`scripts/mobile/gen-licenses.mjs` |

- L-55 归 E113.19.7，L-57 归 .11。
- `src/i18n/zh.ts`、`en.ts` 是三组共用的：各组只加自己那几行，用 `pnpm mq:commit-part` 提交。
- **.6**（L-03 L-05 L-06 L-07 L-08 L-09 L-10 L-11 L-23 L-24 L-25 L-34 L-35）和 .10 会碰到同样的页面（会话页、首页、电脑页、待办、扫码、桌面视图）。先做 .6 再做 .10，或者把同一个页面的两边交给同一路。
- **.11**（L-13 L-15 L-28 L-29 L-36）放在 .10 之后，免得和改版面的人撞文件。

## 每屏看过什么

✓ 看过没问题；编号 = 走查时发现过问题（修没修看条目上的标记）；— 没测。

| 页面（路由） | 加载 | 空 | 出错 | 离线 | 没权限 | 版本旧 |
|---|---|---|---|---|---|---|
| 首页 `/` | ✓ | L-24 | L-06 | ✓（多台 L-23） | — | — |
| 审批 `/approvals` | — | ✓ | L-03 | L-03 | L-25 | — |
| 待办 `/todos` | — | ✓ | L-09 | ✓ | — | — |
| 设置 `/settings` | — | — | — | ✓ | — | — |
| 会话 `/session` | ✓ | — | L-08、L-56 | L-19 | — | L-10、L-58 |
| 锁屏提醒 `/notifications` | L-55 | — | — | — | — | — |
| 电脑页 `/computer` | ✓ | — | L-07 | — | L-25 | L-07 |
| 我的电脑 `/computers` | — | — | — | ✓ | — | — |
| 剪贴板 `/clipboard` | — | ✓ | — | — | — | — |
| 文件 `/files` | — | ✓ | L-34 | — | — | — |
| 桌面视图 `/desktop` | — | — | L-07 | — | — | — |
| 授权 `/grants` | — | — | — | — | — | — |
| 操作记录 `/audit` | — | — | — | — | — | — |
| 插件卡 `/plugin-card` | — | — | — | — | — | — |
| 自建中继 `/self-host` | — | — | — | — | — | — |
| 诊断 `/diagnostics` | — | ✓ | — | — | — | — |
| 扫码 `/scan` | — | — | — | — | L-11 | — |

授权、操作记录、插件卡、自建中继只看了正常状态。

- **配对流程**：未配对、找到电脑、等电脑确认（核对码）、被拒绝、超时、粘贴配对码都走过。除 L-05 外提示清楚。
- **读屏名字**：用 `inspect` 抽查，不是每个按钮都过了一遍。
- **中英文、深浅色**：主要页面都看过，没发现截断或看不清。
- **窄屏**：iPhone SE 只看了未配对「找到电脑」首页（那台模拟器没拿到点按授权）。其余页面的窄屏**没测**。
- **最宽（Pro Max）**、**iPad**：没测。`app.config.ts` 声明支持平板，竖屏锁定；上架前要么测过要么去掉。
- **键盘**：会话回复框、剪贴板发送框不被挡。其他输入框没测。
- **安卓**：首页（离线）、设置、我的电脑、自建中继、扫码、粘贴弹层看过；应用内返回手势正常；浅色页状态栏正常。**会话、审批等有数据的页面没测**（模拟器里没配上假电脑），软键盘没测。中途发现别的会话在用同一台模拟器，说不清来由的现象都没算进来。
- **性能**：2000 条消息的会话能一直翻到头（第三批复核），手动滑没看出卡顿；没量帧率；冷启动、切回前台耗时、耗电没测。
- **换网络、稳定性、安全**：不在这次范围，没测。锁屏提醒因 L-55 没法测。

- **看完整输出**（`5bf2f8432`）：250 KB 打开不到 1 秒，快速滑动正常（没量帧率）；「复制全部」拿到完整的 256032 字节，有打勾提示；电脑报错和超过 15 秒没回应时各有红字和「重试」。找不到、被截到上限、离线三种没在界面上看。
- **边写边显示、正在做什么**（`84f781cc7`）：中途停掉气泡收掉；断线时气泡清掉、出现横幅和排队提示，重连后带着累计全文接上；往上翻着读时整段推流不挪位置。问题见 L-42 到 L-45。
- **本会话都允许**（`f5c18be32`）：没测，假电脑还没有这类样例。

做得好、改的时候别弄坏的：批准和发送都有进行中状态、连点只提交一次；加载更早的消息不跳位置；删待办和取消配对有确认；离线发的消息排队、有提示。
