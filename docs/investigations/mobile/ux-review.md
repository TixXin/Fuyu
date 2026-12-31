# 手机 App 上线前独立用户体验复审（E113.19.14）

复审日期：2026-12-17 · 基线提交：`ee732729d` · 前一轮走查：[launch-audit.md](launch-audit.md)（L-xx） · 第二阶段问题单：[phase2-issues.md](phase2-issues.md)（Q-xx） · 安全部分：[security-review-followup.md](security-review-followup.md) · 总纲：[mobile-app-launch-plan.md](../../architecture/history/mobile-app-launch-plan.md) · 总议题：#2058

按第一次用浮屿的普通用户的视角，从代码走读 `src/mobile/app/` 下各个页面和 `src/mobile/src/ui/`：首次打开和配对、首页、会话页（回复、附件、语音、审批、插话、本次编辑）、待办、电脑页、通知设置、设置和诊断，以及断网、锁屏、电脑版本旧、演示模式这些异常情况。

**下面每一条都是读代码推断的，没在界面上看过。**在 L-xx、Q-xx 里已经记过的不重复列。读代码分两路并行做，P0 和 P1 每条都回到代码核对过行号。

---

## 结论

- **P0 1 条**：连着批审批时，上一条批完、列表一挪位，下一下可能点到另一条的「批准」。防连点只按时间算，不看卡片位置有没有变。
- **P1 5 条**：读屏用户听不到消息正文；安卓读屏被每秒更新的计时和流式正文刷屏；停止失败和待发失败露出英文原文或错误码；会话不能从手机回复时，输入框还能排进一条注定发不出去的消息，轮次结束时草稿被清空；插件卡片标成「危险」的按钮点了就执行，不确认。（首页和审批页的「处理中」状态不互通，定为 P2，理由见 P2-03。）
- **P2 40 多条**：文案、读屏标签、少数页面出错时没反应、英文里混中文标点等。

**上线前建议必须修**：P0-01，P1-01 到 P1-05。剩下的 P2 可以带着上线，进下一轮。

已经确认做得好的（详见第四节）：看全才能批、面容 ID、「本会话都允许」二次确认、各页的空、加载、出错、离线、版本旧状态基本齐全，中英文 key 一一对应，深色模式取主题色，点按区基本都在 44pt 以上，最大字号下按钮不用固定高度。

---

## 一、P0

### P0-01 · 审批页、首页行内审批：列表一挪位，可能批到没看过的那条

- **流程**：审批 tab、首页「需要你」分组里的行内审批。
- **现象**：从上往下连着批。第 1 条批完被移走，后面的卡片整体往上挪。用户照着第 2 条原来的位置去点「批准」，实际点到的是挪上来的第 3 条。两张卡一样高时（比如两条短 Bash 命令），按钮正好落在同一个位置。首页也一样：「需要你」分组按更新时间倒序，新来的会话会插到最上面，已经批过的行会收起或换到别的分组。
- **位置**：
  - `src/mobile/src/ui/approvals/useTapGuard.ts:18-40`
  - `src/mobile/src/ui/approvals/approvalGate.ts:52-59`（`followKey` / `tapWait`）
  - `src/mobile/src/ui/approvals/taggedApprovals.ts:15`
  - `src/mobile/src/ui/home/sessionGroups.ts:26`
- **依据**：`followKey` 只在这张卡自己的 key 变了才重新计时：`previous && previous.key === key ? previous : { key, since: now }`。列表按审批 id 区分组件，卡片换了位置还是同一个组件，计时不会重置。全局 800ms 冷却只从上一次点击算起。批完到列表刷新，在局域网下通常不到 800ms，所以下一次点击时，挪上来的那张卡已经可以批了。
- **拿不准**：时间窗口取决于网络往返和列表刷新的先后，要在真机上复现。
- **建议**：卡片的 `onLayout` 记下纵向位置，位置一变就重新等 800ms；或者列表数据一变，所有批准按钮统一冻结 800ms。

---

## 二、P1

### P1-01 · 会话页读屏：听不到消息正文

- **现象**：VoiceOver 或 TalkBack 聚焦任何一条用户气泡，或者不带宽表格和代码块的 AI 气泡，只念「复制消息，按钮」，正文念不出来。气泡里的「显示更多」和链接也点不到。
- **位置**：`src/mobile/src/ui/session/MessageView.tsx:153-162`
- **依据**：气泡外面包了一层 `<Pressable accessibilityRole="button" accessibilityLabel={t("sessionCopyMessage")} onLongPress={copy}>`。Pressable 默认 `accessible=true`，设了 label 就盖掉里面所有文字。
- **建议**：长按复制改成 `accessibilityActions` 里的自定义操作「复制」，外层不设 label；或者 label 直接用消息的纯文本。

### P1-02 · 会话页读屏（安卓）：TalkBack 被每秒的播报淹没

- **现象**：代理干活时，「这一轮已用 x 分 xx 秒」每秒变一次，整块重念一遍；流式回复每 32ms 加几个字，也会触发重念；语音识别的中间结果同样一直在播。读屏用户基本没法操作别的东西。
- **位置**：
  - `src/mobile/src/ui/session/WorkingStatusRow.tsx:64`（`accessibilityLiveRegion="polite"` 包着每秒更新的 `elapsedText`）
  - `src/mobile/src/ui/session/StreamingBubble.tsx:46`（整个气泡是 live region）
  - `src/mobile/src/ui/session/VoiceBar.tsx:137`
- **建议**：live region 里只放「开始干活」「换了工具」「写完了」这类状态句，计时和正文移出去；写完时调一次 `announcePolite`。

### P1-03 · 停止、待发：失败时露出英文原文和错误码

- **现象**：
  - 停止失败时，输入框上方的红字可能是电脑端的英文原文，例如 `only the phone remote, or a plugin granted computer control, may prompt or stop AI sessions`。
  - 待发条目失败时显示「没发出去 · ADAPTER_ERROR」「· TOO_LARGE」，或者适配器的英文报错。
  - 读屏同样会播「发送失败：ADAPTER_ERROR」。
- **位置**：
  - `src/mobile/app/session.tsx:236`（`answer?.stopped ? null : answer?.message || t("composerStopFailed")`）
  - `src/mobile/src/ui/session/OutboxList.tsx:22-33`、`:53`、`:57`：`TOO_LARGE`、`FAILED` 被特意排除在映射外，于是退回显示原始的 `entry.problem`。
  - `src/mobile/src/core/outbox.ts:257`、`:265`
  - `src/mobile/src/ui/useStatusAnnouncements.ts:56`
- **补充**：电脑端 `controlHost.mjs` 会返回 `EFFORT_SWITCH_FAILED`、`ADAPTER_REJECTED`、`ADAPTER_ERROR`，带的都是英文说明，手机端的错误码映射里没有这几个。附件大小上限是按选附件时的连接方式判断的：在局域网里选了 15MB 的文件，发送时换成走中继，就会撞上原样显示的 `TOO_LARGE`。
- **建议**：
  - 停止按 `errorCode` 映射成文案。
  - 待发失败时，不认识的错误码一律显示「没发出去，请重试或到电脑上看看」，原文收进可展开的详情。
  - `TOO_LARGE` 用附件名补上参数后再显示。

### P1-04 · 回复：能排进一条注定发不出去的消息，轮次结束时草稿还被清空

- **现象**：会话不能从手机发消息（`canSendPrompt:false`，比如原因是 `UNSUPPORTED`、`NO_ACCESSIBILITY`，或者是 IDE 插件里的会话），但代理正在跑、可以打断时，输入框完整可用。用户打了字、点「这一轮结束后发」，消息进了待发队列，轮次一结束就以「没发出去」失败。同时能力重新拉取后变成阻止卡片，输入框被卸载，输入框里还没发出的字直接丢了。
- **位置**：
  - `src/mobile/src/ui/session/replyState.ts:97`、`:114`、`:135-137`（`if (input.working && caps.canInterrupt) return { canCompose: true, … }`）
  - `src/mobile/src/ui/session/SessionReplyBar.tsx:101-103`（有阻止原因就直接换成 `ReplyBlockedCard`）
  - `src/mobile/src/ui/session/Composer.tsx:74`（草稿只存在组件 state 里）
- **建议**：这种状态下只给停止键，不给输入和排队，并在卡片上写明原因；或者把草稿提到 `SessionReplyBar` 这一层保存。

### P1-05 · 电脑页插件卡片、插件详情：插件标了「危险」的按钮点一下就执行

- **现象**：插件声明了 `destructive: true` 的动作，手机上和普通按钮一样，一点就执行，不确认。成功后也没有任何反馈。
- **位置**：
  - `src/mobile/src/core/viewProtocol.ts:19`、`:148`（读进了 `destructive`）
  - `src/mobile/src/ui/computer/PluginCard.tsx:32-47`（`runAction` 直接调 `surfaceCall`）
  - `src/mobile/src/ui/computer/PluginCardList.tsx:58-65`
- **依据**：整个 `src/mobile` 里用到 `destructive` 的只有系统确认框的按钮样式，没有任何地方读插件动作上的这个字段。
- **拿不准**：电脑端对这个标记有什么约定，没核对。
- **建议**：`destructive` 为真时先用 `confirmAction` 确认；执行成功后给一个短提示。

---

## 三、P2

### 审批与提问

- **P2-01** 普通批准失败时，提示的却是「本会话都允许」的文案。电脑撤掉审批权限后点「批准」，会弹「还没在电脑上开启按会话放行…」；审批已经在电脑上处理掉（`NOT_FOUND`）时，提示「待审内容已经变化，请刷新」，卡片还留着。位置：`src/mobile/src/ui/approvals/sessionAllow.ts:141-142`、`useApprovals.ts:53-56`。建议：按批准、拒绝、本会话都允许分别给文案，失败后自动刷新列表。
- **P2-02** 审批和待办里不认识的错误一律写「连接失败，再试一次」，电脑回了「参数不对」「已处理」这类错误也是这样。位置：`src/mobile/src/core/useConnection.ts:16`。建议：加一个不提连接的兜底，比如「电脑没执行成功」。
- **P2-03** 首页和审批页的「处理中」状态互不相通。在首页点了批准，切到审批页，同一张卡没有转圈，还能再点一次「拒绝」，结果弹「已经在别处处理过」。另外三处各订阅一份 `approvals.list`，一个事件刷新三次。位置：`src/mobile/src/ui/approvals/useApprovals.ts:31`、`src/mobile/src/ui/home/SessionList.tsx:54`、`app/(tabs)/approvals.tsx:22`。定 P2 的理由：电脑端会拒掉重复的决定，不会真的批错。
- **P2-04** 首页行内审批：同一会话有多条待批时只写「还有 2 个 · 点行进会话看」，不写当前这条是什么工具。位置：`src/mobile/src/ui/home/RowApproval.tsx:85`。
- **P2-05** 审批卡的红色「⚠ … · 会放宽限制」误报多：参数里只要有 `timeout`、`cwd`、`workdir`、`env` 就会标红，首页还不让直接批，常见命令天天报警，真正的危险提示反而被冲淡。位置：`src/mobile/src/ui/approvals/approvalDetail.ts:31`。拿不准 Codex 的审批实际会带哪些字段。
- **P2-06** 审批卡「拒绝并附一句话 › 发送」没走 `guard.tap`：不防连点，也没有触感反馈，和其他按钮不一致。位置：`src/mobile/src/ui/approvals/ApprovalCard.tsx:303-307`。
- **P2-07** 会话页的待处理托盘把提问也叫「待批」（「1 个待批」）。首页已经按 L-20、L-47 改成了「个提问」「项待处理」。位置：`src/mobile/src/ui/session/PinnedApprovalsTray.tsx:83`。

### 回复、插话、待发队列

- **P2-08** 「停下并发送」点的是第二条，先发出去的却是第一条：队列按顺序先发第 1 条，代理又开始干活，第 2 条继续等，20 秒后显示「没能停下这一轮」，其实已经停过了。位置：`src/mobile/src/core/sendQueue.ts:186-197`（只标记了目标这一条），`src/mobile/src/core/outbox.ts:213-216`。建议仿照 `steer`，把目标条目和它前面的一起处理；或者只在第一条排队消息上给这个按钮。
- **P2-09** 「停下并发送」一点就打断代理，没有确认，样式和「现在插话」一样。位置：`src/mobile/src/ui/session/OutboxList.tsx:62`、`:77`。建议用危险色并弹 `confirmAction`。
- **P2-10** 删除排队中的消息没有确认，也不能撤销，附件一起删掉。位置：`src/mobile/src/ui/session/OutboxList.tsx:91`。
- **P2-11** 长按快捷回复会把已经选好的附件一起发出去。位置：`src/mobile/src/ui/session/Composer.tsx:112-119`、`SessionReplyBar.tsx:92-96`。
- **P2-12** 带附件发送时，`submit` 要等整个队列送完才返回，这期间新打的字会在成功后被 `setValue("")` 一起清掉。位置：`src/mobile/src/ui/session/Composer.tsx:191`、`:203`。
- **P2-13** 离开会话页，草稿和已选附件就没了。位置：`Composer.tsx:74`、`useSessionAttachments.ts:32`、`:44-50`。
- **P2-14** 待发列表不限高度，离线时排五六条就会把对话区挤没。位置：`src/mobile/src/ui/session/OutboxList.tsx:42`。
- **P2-15** 停止失败时，读屏播的是「发送失败」。位置：`src/mobile/src/ui/session/Composer.tsx:193-196`。
- **P2-16** 读取会话能力时超时或被拒（不是电脑版本旧），停止键消失，也没有原因和重试。位置：`src/mobile/app/session.tsx:380`、`useReplyCapabilities.ts:34-37`。拿不准。

### 会话正文

- **P2-17** 会话里的报错块：会话因为额度停住时，历史里所有报错块（包括昨天的网络错误）都显示成「额度用完」；会话恢复后，所有报错块又露出 `API Error: 429 {...}` 这种原文。Q-96 只修了首页的会话行。位置：`src/mobile/app/session.tsx:308`、`ErrorBlockView.tsx:19-21`、`WorkGroupCard.tsx:53-54`。
- **P2-18** 「改了 N 个文件」卡片在对话里把文件全部列出来，上限 200 个。位置：`src/mobile/src/ui/session/ChangesCard.tsx:120`。建议只列前 5 个，后面写「还有 N 个」。
- **P2-19** 工具卡只用颜色和图标表示「失败」「还在跑」，读屏听不出来。位置：`src/mobile/src/ui/session/ToolCard.tsx:108-109`。
- **P2-20** iOS 上回复写完时，VoiceOver 不提示（`accessibilityLiveRegion` 只在安卓生效）。位置：`StreamingBubble.tsx:46`。
- **P2-21** 正文里的链接一点就打开浏览器，看不到真实地址（安全那份报告里的 N-07）。位置：`src/mobile/src/ui/session/markdown/InlineText.tsx:44`。
- **P2-22** 附件「系统预览」打不开时没有任何反应。位置：`src/mobile/src/ui/session/AttachmentStrip.tsx:144`。
- **P2-23** 「本次编辑」的范围切换声明成 `tablist`，里面的子项却是 `button`。位置：`src/mobile/app/session-edits.tsx:47`、`:142`。

### 首次打开与配对

- **P2-24** 关掉「粘贴配对码」弹层并不会取消配对，首页主按钮一直停在「正在连接…」，要等十几秒超时；电脑这时候回应了，还是会配上。扫码页离开时是会取消的。位置：`app/(tabs)/index.tsx:74`、`src/mobile/src/ui/home/EmptyHome.tsx:78`、`:216`。
- **P2-25** 首次配对后、还没点「开始使用」时，电脑取消了配对：标题写「配对已取消」，按钮却还是「开始使用」。位置：`EmptyHome.tsx:43`、`:207-208`。
- **P2-26** 配对引导里几处写的电脑菜单路径对不上：「电脑上浮屿 › 插件 › 装手机远控」「设置 › 插件 › 插件市场」「浮屿的设置 → 插件 → …」，箭头也不统一。位置：`src/mobile/src/i18n/launchZh.ts:14`、`:18`、`:20`，`computerCoreZh.ts:16-17`（英文同样）。
- **P2-27** 未配对首页的装饰字「z」没有对读屏隐藏，会被念三遍。位置：`src/mobile/src/ui/home/PairStage.tsx:41`、`:48-50`。

### 首页、电脑页、待办

- **P2-28** 首页会话行的读屏标签里没有最后回复和失败原因，「额度用完」只有看得见的人能知道。位置：`src/mobile/src/ui/home/SessionRow.tsx:93`。
- **P2-29** 电脑切换胶囊的读屏只念电脑名，不说在不在线。位置：`src/mobile/src/ui/computer/ComputerSwitcher.tsx:25`。
- **P2-30** 「声音与屏幕」磁贴：读屏用「音量」盖掉了「50%」；静音和防休眠是开关，却用 `selected` 表示状态。位置：`src/mobile/src/ui/computer/SystemTile.tsx:41`、`Tile.tsx:87`。
- **P2-31** 首页（只有一台电脑时）和电脑页加载中，骨架整块对读屏隐藏，旁边又没有「正在读取」，读屏要等 8 秒超时才有提示。位置：`src/mobile/src/ui/SkeletonCards.tsx:27`、`SessionList.tsx:289`、`app/(tabs)/computer.tsx:99-101`。
- **P2-32** 电脑离线时，磁贴只是变灰加 `pointerEvents="none"`，读屏还能聚焦到里面的按钮。位置：`app/(tabs)/computer.tsx:181`、`:197`。拿不准读屏双击会不会穿透。
- **P2-33** 电脑页「动作」失败时直接显示插件的原始报错。位置：`src/mobile/src/ui/computer/ActionsTile.tsx:28`。
- **P2-34** 插件详情页加载时标题是空字符串。位置：`app/plugin-card.tsx:29`、`:48`。
- **P2-35** 通用页面判断「电脑版本太旧」时比别处少认两个错误码（`METHOD_NOT_FOUND`、`NOT_DECLARED`）：授权、操作记录、桌面视图、待办页遇到这两个码会显示「出错 + 重试」，而不是「版本太旧」。位置：`src/mobile/src/ui/settings/screenState.ts:20`。拿不准电脑端会不会回这两个码。

### 通知、推送、设置

- **P2-36** 演示模式下点开真推送，会一声不吭落到演示首页，没有提示「退出演示后才能处理」。位置：`app/push.tsx:50`、`app/(tabs)/settings.tsx:64-67`。
- **P2-37** 从推送进来时，电脑在线、只是读列表失败，8 秒后却提示「连上以后审批会显示」。位置：`app/push.tsx:54-56`、`:62`。拿不准。
- **P2-38** 锁屏提醒页的有效期日期跟着系统语言走，不跟 App 里选的语言。位置：`src/mobile/src/ui/notifications/ComputerPushCard.tsx:40`。
- **P2-39** 快捷回复：删除不确认也不能撤销；保存失败时什么也不提示。位置：`app/quick-replies.tsx:143-149`、`src/mobile/src/core/quickReplies.ts:224-228`。
- **P2-40** 自建服务器「保存」要等所有电脑重连完才返回，没有 `try/finally`，出错时一直转圈。位置：`app/self-host.tsx:24-33`、`src/mobile/src/core/connection.ts:255-262`。
- **P2-41** 给手机改名会让所有电脑断开重连，首页闪一下「正在连接」；改名失败也不提示。位置：`src/mobile/src/core/connection.ts:247-253`。
- **P2-42** 清空缓存失败时什么都不说（只写了 `.then` 和 `.finally`）。位置：`src/mobile/src/ui/settings/ClearCacheRow.tsx:57-64`。

### 中英文

- **P2-43** 英文界面里混进中文标点：待发条目显示 `a.png、b.png`，读屏标签里拼了全角「：」「，」。位置：
  - `src/mobile/src/ui/session/OutboxList.tsx:48`、`:77`、`:86`、`:91`
  - `AttachmentStrip.tsx:41`、`ToolCard.tsx:143`、`:167`、`ChangesCard.tsx:132`
  - `src/mobile/src/ui/home/EmptyHome.tsx:188`、`SessionRow.tsx:93`、`HomeTopbar.tsx:62`
  - `src/mobile/src/ui/settings/SettingsRow.tsx:91`
  - `src/mobile/src/ui/computer/Tile.tsx:53`、`PluginCardList.tsx:55`
  - `src/mobile/src/ui/notifications/ComputerPushCard.tsx:50`、`:60`
  - `src/mobile/src/ui/approvals/QuestionForm.tsx:198`

  建议：分隔符放进 i18n。
- **P2-44** 中文里「Agent」和「代理」混着用。位置：`src/mobile/src/i18n/sessionZh.ts:70`（`composerQueueHint`）。

---

## 四、检查过没问题的

- **看全才能批**：桌面端截断过的参数只能回电脑上批；内容里有不可见字符或者没看全时，只给「看全文」；首页遇到放宽限制的参数强制进全文；测量完成前默认不让批。见 `approvalGate.ts:45-50`、`useApprovalView.ts:35-37`。
- **防连点**：全局 800ms 冷却，加上处理中锁；同一张卡展开后要重新等。仅限没有挪位的情况，挪位见 P0-01。
- **面容 ID**：批准和回答要验，拒绝不用；验完再核对这条审批还在；切到后台就作废；关掉面容 ID 也要先验。见 `biometricGate.ts`、`app/_layout.tsx:41`。
- **本会话都允许**：只在能直接批时出现，点了先弹确认框（`ApprovalCard.tsx:97`、`:114`）。
- **回车不会误发**：输入框是多行的，回车只换行（`Composer.tsx:297`）。快捷回复单击只填进输入框，长按才发，读屏提示写清楚了（`QuickReplyBar.tsx:41-48`）。
- **权限模式切换**要确认，手机上选不到「跳过权限」（`RunOptions.tsx:50-54`、`:81`）。安全上的缺口见 [security-review-followup.md](security-review-followup.md) 的 N-01。
- **各页异常状态**：
  - 审批页：离线、连接中、版本旧、出错、超时、部分电脑离线、空，都有。
  - 首页：单台和多台的加载、出错、超时、版本旧、空、全部离线、被移除、有缓存时的横幅，都有。
  - 电脑页、待办、会话主体（`SessionBodyNotice.tsx`）、「本次编辑」两页同样齐全。
- **危险操作确认**：取消配对（包括慢、离线时补删、电脑版本旧三种结果）、清缓存、删计时器、运行动作、删剪贴板条目（收藏有保护）、关授权、重置快捷回复、删待办，都会确认。
- **附件**：三种来源（拍照、相册、文件）都有出错提示；权限被拒时给「去设置」；超出个数或大小会提示并播报；电脑版本太旧时不显示附件入口。
- **语音**：权限、语言、没有识别服务三类错误都有对应按钮；读屏模式下改成点按切换；识别结果只插进输入框，不会自动发送。
- **中英文 key**：英文表的类型是 `Record<TextKey, string>`，有 `tests/unit/mobile/mobile-i18n.test.mjs` 守着，逐文件比对过各 `*Zh.ts` 和 `*En.ts` 也一一对应；界面里没找到写死的中英文文案（标点除外，见 P2-43）。
- **深色模式**：颜色基本都取自主题，写死的只有黑底的扫码页、红底上的白字、遮罩和阴影。
- **44pt**：抽查的按钮都至少 44pt，附件删除键是 44pt 的外框套一个 24pt 的圆点；另有 L-15 单测把关。
- **最大字号**：页面标题、胶囊、按钮设了 `maxFontSizeMultiplier`，按钮用最小高度、不用固定高度（`Screen.tsx`、`fontScale.ts`）；小屏和最大字号下个别地方折行，见 L-78。
- **崩溃兜底**：出错页有「回到首页」（`RootErrorBoundary.tsx`）；演示模式下进不去的页面会跳回首页。
- **长内容**：代码块超过 12 行折叠、可以横向滚动；表格可以横向滚动；工具输出 3000 字截断，可以「显示全部」；用户的长消息超过 10 行折叠。

## 五、仍开着、和上线体验相关的已知项（不新报，只汇总）

- **Q-58 / Q-79**：iOS 上待发队列和附件暂存还放在系统可以清理的缓存目录里，系统清缓存后，没发出去的消息会悄悄丢掉。等重编原生包（E113.19.29）。
- **Q-29 / Q-46**：大图和 HEIC 不缩不转；安卓通知还没分渠道。两条同样等 E113.19.29。
- **Q-44 / Q-98 / Q-115**：推送的四个开关、真推送实收、最窄机型、路径转义显示，都还没在真机或模拟器上验过。
- **L-78**：小屏和最大字号下的挤压，带着上线。
