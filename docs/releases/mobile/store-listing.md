# 浮屿手机 App 商店文案与审核备注（中英文）

> 适用版本：v0.1.0（首次上架，免费、无内购、无订阅、无账号注册，配套桌面端浮屿 Fuyu 使用）。
> 核对范围：仅描述仓库当前已实现且在真机/演示模式中可验证的功能；不提及官方托管中继收费或未上线的会员功能；不把第三方 AI 工具商标用于误导性归属或合作暗示。

---

## 一、用户协议（EULA / Terms of Use）是否需要另写一页？

**结论：不需要另写独立用户协议页面，直接使用 Apple 标准最终用户许可协议（Standard EULA）。**

**依据**：

1. **Apple App Store Connect 规则**：所有上架 App Store 的应用默认自动适用 Apple 的 [Standard Licensed Application End User License Agreement (Standard EULA)](https://www.apple.com/legal/internet-services/itunes/dev/stdeula/)，开发者无需另行撰写自定义协议。
2. **App Store Review Guidelines 3.1.2(c)**：仅当应用提供**自动续期订阅（Auto-renewable Subscriptions）**时，苹果才要求在应用描述或元数据中放一个可点击的使用条款（EULA）链接（且即便有订阅，未自定义时也可直接链接到 Apple Standard EULA）。
3. **本版本实际情况**：依据 [mobile-app-launch-plan.md](../../architecture/history/mobile-app-launch-plan.md)「已定的做法」，首次上线完全免费、无内购、无订阅、无账号注册。隐私政策页（`https://fuyu.tix.xin/privacy`）已注明 iOS 版适用 Apple Standard EULA、源码遵循 AGPL-3.0 开源协议，因此无需多写一页自定义用户协议。

---

## 二、中文商店文案（简体中文 / `zh-Hans`）

### 1. 字段总览与字数核对

| 字段 | 苹果上限 | 谷歌上限 | 当前字数 | 内容 |
|---|---|---|---|---|
| 名称（Name） | 30 字符 | 30 字符 | 13 字符 | `浮屿 - 电脑 AI 远控` |
| 副标题（Subtitle） | 30 字符 | — | 15 字符 | `随手查看会话、审批与电脑小工具` |
| 简短说明（Google Play） | — | 80 字符 | 36 字符 | `端到端加密连接你的电脑：远程看 AI 会话、处理审批、同步待办与剪贴板。` |
| 关键词（Keywords） | 100 字符 | — | 49 字符 | `远程控制,AI代理,审批,待办,剪贴板,文件中转,开发工具,效率,端到端加密,局域网,自托管,开源` |
| 宣传文本（Promotional Text） | 170 字符 | — | 71 字符 | `离开工位也能随时跟进电脑上的 AI 会话与操作审批。局域网直连或自建中继全程端到端加密，内置离线演示模式，无需连接电脑即可先体验全部主要界面。` |
| 支持网址（Support URL） | 必填 | 选填 | — | `https://github.com/TixXin/fuyu/issues` |
| 营销网址（Marketing URL） | 选填 | — | — | `https://fuyu.tix.xin` |
| 隐私政策网址（Privacy Policy URL） | 必填 | 必填 | — | `https://fuyu.tix.xin/privacy` |
| 建议分类 | — | — | — | 主分类：效率（Productivity）；副分类：开发者工具（Developer Tools） |
| 建议年龄分级 | — | — | — | 4+（无受限内容） |

### 2. 中文完整描述（App Store / Google Play 上限 4000 字符，当前 1087 字符）

```text
浮屿（Fuyu）是开源桌面效率工具「浮屿」的官方配套手机 App，让你离开工位时也能安全查看并操作自己电脑上的工作流。

【核心功能】
• AI 会话与实时进度：随时查看电脑上正在运行的本地编程助手会话，支持 Markdown、代码块、工具调用记录、查看完整输出、翻看更早消息、语音或文字续发消息，以及一键停止当前任务。
• 清晰可控的操作审批：当电脑上的工具请求执行命令或修改文件时，手机上完整展示命令全文与代码改动差异，长命令需展开全文后才能批准，支持单次允许、可以按会话放行一部分操作（装好电脑端插件后，在弹出的「允许」框里勾选「手机可以批准 AI 代理的操作」并点允许，之后可在电脑上收回）或附言拒绝。
• 电脑工具箱与双向剪贴板：与电脑同步待办事项；双向收发剪贴板文字与图片（敏感密码条目自动过滤不传）；在手机与电脑文件架之间互传照片和文件；远程控制媒体播放、音量、亮度、防休眠、计时器、快捷动作与插件卡片；支持按需查看电脑窗口快照（受保护应用自动屏蔽）。
• 多电脑管理：可同时配对多台电脑，在线状态与待处理事项一目了然。

【端到端加密与隐私优先】
• 无需注册账号，不投放广告，不含任何第三方统计 SDK。
• 手机与电脑之间的所有业务数据均采用端到端加密（ECDH P-256 + AES-256-GCM），优先通过同一 Wi‑Fi 局域网直连，也支持通过自托管开源中继跨网连接。
• 隐私权限只能在电脑端授予，手机端只能随时撤销，所有写操作均留本地审计记录。装好电脑端插件后，上面这些远控功能默认开启；审批、桌面操控（替你点击、输入）、不休眠、调音量、调亮度这五项授权在电脑上的「允许」框里默认勾选，可逐项取消，点允许才生效，之后随时可以在电脑上关闭。下面这些不需要点允许、默认就能用，都可以在电脑上关：查看电脑窗口和截图（桌面视图开着就能看）、粘到电脑光标处（可以带回车）、运行电脑上登记的动作、往电脑文件架放文件、控制音乐和计时器。读窗口和截图会在电脑上留记录并提示。
• 新装的手机 App（包括从没存过提醒设置的老用户）默认开启提醒和安卓的「保持连接」：提醒要等你点说明卡里的「打开提醒」才会登记，系统通知权限仍由你在系统弹窗里决定；「保持连接」在配对电脑、App 在前台时就会在通知栏常驻一条通知。两者都可以在设置里关闭。

【先体验再配对】
首次打开即可在首页点击「先看看演示」，在完全离线的内置演示模式中浏览全部主要功能。正式连接需配合 Windows 10/11 或 macOS 15+ 电脑上的免费开源桌面端浮屿及「手机远控」插件使用。
```

### 3. 中文更新说明（What's New，App Store 上限 4000 字符 / Google Play 上限 500 字符，当前 161 字符）

```text
浮屿手机 App 首个正式版本发布：
• 支持与桌面端浮屿扫码或局域网配对，端到端加密同步多台电脑。
• 查看 AI 会话、流式回复、完整工具输出，并随时发送消息或停止运行。
• 处理权限审批，完整预览长命令与代码差异。
• 同步待办、双向剪贴板、文件中转、桌面视图与电脑控制。
• 内置离线演示模式，无需配对即可先体验。
```

---

## 三、英文商店文案（English / `en-US`）

### 1. 字段总览与字数核对

| Field | Apple Limit | Google Play Limit | Count | Content |
|---|---|---|---|---|
| Name | 30 chars | 30 chars | 23 chars | `Fuyu - Remote AI & Desk` |
| Subtitle | 30 chars | — | 26 chars | `Sessions, approvals & desk` |
| Short Description (Google Play) | — | 80 chars | 79 chars | `End-to-end encrypted companion for Fuyu desktop: AI sessions, approvals & tools` |
| Keywords | 100 chars | — | 97 chars | `remote,companion,coding,agent,approval,todo,clipboard,file transfer,lan,self-hosted,encrypted,oss` |
| Promotional Text | 170 chars | — | 163 chars | `Follow your computer's AI sessions and handle approvals from anywhere. End-to-end encrypted over local Wi-Fi or your own relay, with an offline demo mode built in.` |
| Support URL | Required | Optional | — | `https://github.com/TixXin/fuyu/issues` |
| Marketing URL | Optional | — | — | `https://fuyu.tix.xin` |
| Privacy Policy URL | Required | Required | — | `https://fuyu.tix.xin/privacy` |
| Suggested Categories | — | — | — | Primary: Productivity; Secondary: Developer Tools |
| Suggested Age Rating | — | — | — | 4+ |

### 2. English Description (Apple / Google Play Limit 4,000 chars, Current 3,386 chars)

```text
Fuyu is the open-source mobile companion for the Fuyu desktop app, letting you stay on top of your computer's AI coding sessions, approvals, and daily utilities when you step away from your desk.

KEY FEATURES
• Live AI Sessions: Browse active sessions running on your computer with Markdown, syntax-styled code blocks, collapsible tool cards, full tool output viewing, paged history loading, text or voice follow-ups, and one-tap stop.
• Safe Approvals: Review full shell commands and color-coded file diffs before approving. Long commands require expanding the full text before unlocking approval. Approve once, optionally allow part of a session's actions (after you install the computer plugin, tick "The phone can approve AI agent actions" in the allow prompt and tap Allow; you can revoke it on your computer), or deny with a note.
• Computer Controls & Clipboard: Sync todos with your desktop island; copy and send text or images via bidirectional clipboard (sensitive entries like passwords are never sent); move photos and files to and from your computer's File shelf; control media playback, volume, brightness, keep-awake, timers, actions, and plugin cards; inspect on-demand Desktop view snapshots (protected apps are automatically restricted).
• Multi-Computer Support: Pair multiple computers and monitor online status and waiting approvals in one place.

END-TO-END ENCRYPTED & PRIVATE BY DESIGN
• No account required, no ads, and zero third-party analytics SDKs.
• Every session, approval, clipboard item, file transfer, and screen snapshot is end-to-end encrypted (ECDH P-256 + AES-256-GCM) directly between your phone and your own computer over local Wi-Fi or your self-hosted open-source relay.
• Permissions can only be granted on your computer; the phone can revoke access anytime, and write actions keep a local audit trail. After you install the computer plugin, these remote features are on by default, with five permissions (approving actions, desktop control to click and type for you, keeping the computer awake, volume, brightness) pre-ticked on your computer's allow prompt, each can be unticked, and nothing takes effect until you tap Allow; you can switch them off on your computer at any time. These work without tapping Allow and can each be turned off on your computer: looking at the computer's windows and screenshots (whenever Desktop view is on), pasting at the computer's cursor (it can include Enter), running the actions registered on the computer, putting files on the file shelf, and controlling music and timers. Reading windows and screenshots is logged and announced on the computer.
• On a new install (including an existing user who never saved alert settings) the app's alerts and, on Android, Keep connected are on by default: alerts register only after you tap Turn on alerts on the explanation card (the system notification permission is still your choice in the system prompt), and Keep connected keeps one notification in the status bar once a computer is paired and the app is in front. Both can be turned off in settings.

TRY IT OFFLINE FIRST
Tap “Try interactive demo” on the welcome screen to explore every main feature offline with built-in sample data—no computer setup required. Pairing with a real computer requires the free, open-source Fuyu desktop app (Windows 10/11 or macOS 15+) with the Phone remote plugin installed.
```

### 3. English What's New (Apple Limit 4,000 chars / Google Play Limit 500 chars, Current 422 chars)

```text
Initial release of the Fuyu mobile companion:
• Pair with one or more computers over local Wi-Fi or a self-hosted relay with end-to-end encryption.
• Follow AI sessions, streaming replies, and full tool output, or stop active runs.
• Review approvals with full commands and diffs.
• Sync todos, clipboard, files, desktop view, and computer controls.
• Includes an offline demo mode to explore every screen without pairing.
```

---

## 四、商标与合规自查清单

| 检查项 | 核查结果 |
|---|---|
| 不夸大、不写未完成功能 | 未提及官方托管中继收费、未提及会员订阅、未宣传尚未接通 UI 的 Face ID 审批锁 |
| 不出现误导性第三方商标用法 | 名称、副标题、关键词与描述中均未将 Claude、ChatGPT、Cursor、Codex、Apple、Google 等第三方商标用作本应用名称或暗示官方合作；仅泛称「本地编程助手 / AI coding sessions」 |
| 不含外部付费引导文案 | 零收费、零外链付费引导，符合 App Store 审核指南 3.1.1 |
| 无占位符或「即将推出」文案 | 已核实无「Coming soon / 即将推出」表述（与走查 L-31 对齐） |
| 支持与隐私链接均不暴露个人邮箱/姓名 | 统一使用 `https://fuyu.tix.xin/privacy`、`https://fuyu.tix.xin`、`https://github.com/TixXin/fuyu/issues` |
| 首版设备支持与商店截图 | 首版 iOS 仅支持 iPhone（`src/mobile/app.config.ts` 中 `ios.supportsTablet: false`，竖屏，iPad 上以 iPhone 兼容方式运行），只需准备 iPhone 商店截图，**无需准备或上传 iPad 截图** |

---

## 五、App Store 审核备注（Review Notes，中英文）

> 2026-12-17 在 iPhone 17 模拟器上按现在的 App 重走并改过一遍（标签页已变成 会话 / 审批 / 剪贴板 / 电脑 / 设置）；英文里「Todos」卡片名和 Desktop view 的英文界面只对过源码，出商店包后再实看一次。
>
> 以下路线取自演示模式交付报告并已逐项对照 `src/mobile/src/core/demo/fixtures{Zh,En}.ts` 与 `src/mobile/src/i18n/{demo,launch,approval,approvals,session,files,desktop}{Zh,En}.ts` 源码中的真实按钮文案核实修正（例如英文按钮实际为 `"See all to approve"`、`"View full output"`）。
>
> App Store Connect 的「Sign-in required」选项应取消勾选（本应用无账号体系）；若平台仍需填写说明，请粘贴下方英文版（面向中文审核团队可附中文版）。

### 中文版（供审核备注 / TestFlight 内测说明，App Store 上限 4000 字符，当前 1255 字符）

```text
本应用无需注册账号，审核时也不需要安装电脑端软件或连接任何真实电脑。请使用内置的完全离线「演示模式」体验全部主要功能：

1. 进入演示模式：
   打开 App 后，在未配对首页底部点击「先看看演示」（也可进入「设置 › 工具 › 进入演示模式」）。
   进入后页面顶部会常驻「这是演示，不是你的电脑」横幅及「退出」按钮。演示模式完全在手机本地内存运行，不联网、不请求相机或通知权限。（真实使用时，提醒和安卓「保持连接」新装默认开启（包括从没存过提醒设置的老用户），但提醒要在配对电脑并第一次看到待批审批后，通过说明卡点「打开提醒」才会登记并弹系统框（安卓 12 及以下没有系统框，也是点了才登记）；「保持连接」在配对电脑、App 在前台时会在通知栏常驻一条通知；演示模式里这些都不会出现。）

2. 浏览会话列表：
   底部「会话」标签页有 5 种状态的示例会话（等你批准、等你回答、运行中、已完成、出错了）。

3. 体验会话详情、历史加载与完整输出：
   - 点开第一条「修复竖屏副屏侧栏截断」，查看 Markdown 标题/表格/引用、代码块、折叠工具卡与文件改动卡。
   - 向上滚动至顶部点击「加载更早的消息」，验证历史消息分页加载。
   - 点「用了 5 个工具 · 改了 2 个文件」展开，再点其中的测试命令一行，点「看完整输出」查看完整日志并可复制。
   - 在底部输入框发送任意文字，可看到示例回复。
   - 返回后点开「重构搜索框与快捷键提示」（运行中会话），点输入框旁的红色停止按钮可中断当前任务。

4. 体验审批安全门禁与裁决：
   切换到底部「审批」标签页（或点击会话内审批卡）：
   - 命令审批（Bash）和改文件审批（Edit）默认按钮都是「看全文再批准」，展开完整命令或红绿代码差异后才出现批准按钮。
   - 改文件审批展开后可「拒绝」「允许一次」，或经二次确认选「本会话都允许」（真实使用时这一项要先在电脑端装完插件后的「允许」框里勾选并点允许，之后可在电脑上收回；演示里直接可见）。
   - 「有问题要你回答」卡：示例提问，可直接作答。
   批准或拒绝后，审批列表、底栏角标与会话状态会即时更新。

5. 体验电脑页与待办：
   切换到底部「电脑」标签页（示例电脑），可测试音乐切歌/暂停、音量/亮度/静音/防休眠、计时器、快捷动作与天气插件卡片。
   点「待办」卡片进入待办页，用「前一天 / 后一天」箭头切换日期，可新建待办、勾选完成、左滑删除。

6. 体验剪贴板、文件中转与桌面视图：
   - 底部「剪贴板」标签页：按 全部 / 文字 / 链接 / 图片 筛选，并可发送新文本到示例剪贴板。
   - 在「电脑」页点开「文件中转」浏览示例文件架；点开「桌面视图」查看窗口列表、静态预览图、高亮元素框与「元素列表」。演示模式下桌面视图只读；页面上的红色「急停」按钮用于真实使用时立即停止手机对电脑的一切操作。

7. 切换语言与退出演示：
   在「设置 › 语言」可在中英文间实时切换；点击顶部横幅的「退出」（或「设置 › 工具 › 退出演示模式」）即可返回未配对首页。
```

### English Version (Paste into App Store Connect Review Notes, Limit 4,000 chars, Current 3,557 chars)

```text
No user account, desktop installation, or external server is required to review this app. Please use the built-in offline Demo Mode to test all core features with bundled sample data:

1. Enter Demo Mode:
   Launch the app and tap “Try interactive demo” at the bottom of the welcome screen (also available under Settings › Tools › Try demo mode).
   A persistent top banner (“Demo mode · not your computer” with an “Exit” button) remains visible throughout. Demo mode runs 100% locally in memory with no network traffic and does not trigger camera or notification permission prompts. (In real use, alerts and Android Keep connected are on by default on a new install, but the system notification permission is requested only through an explanation card after a computer is paired and the first pending approval is seen, and the system prompt appears only when you tap “Turn on alerts” (on Android 12 and below there is no system prompt; alerts register only after that tap); Keep connected shows one persistent status bar notification once a computer is paired and the app is in front; this includes existing users who never saved alert settings; none of it appears in demo mode.)

2. Explore the Sessions List:
   The Sessions tab shows five sample sessions covering every state (Needs approval, Needs answer, Running, Done, Failed).

3. Explore Session Details, Paged History & Full Output:
   - Open “Fix portrait sidebar clipping” to inspect Markdown headings/tables/quotes, code blocks, collapsible tool cards, and the file changes card.
   - Scroll to the top and tap “Load earlier messages” to verify paged history loading.
   - Tap the collapsed tools summary row to expand it, tap the test-run command row, then tap “View full output” to open the full log viewer with a copy action.
   - Send any message in the composer to see a sample reply.
   - Go back and open “Refactor search bar and shortcut hints” (a running session); tap the red stop button next to the composer to interrupt the task.

4. Test Approvals & Safety Gates:
   Open the Approvals tab (or use inline cards inside a session):
   - Both the shell command (Bash) and the file edit (Edit) approvals start locked behind “See all to approve”; the approve buttons appear only after the full command or the color-coded diff is expanded.
   - After expanding the file edit you can deny, tap “Allow once”, or, after a confirmation prompt, allow the rest of the session (“Allow for this session?”). In real use this last option needs you to tick it and tap Allow on the prompt shown on the computer after installing the plugin, and you can revoke it there later; the demo shows it directly.
   - “A question for you” card: a sample question that can be answered in place.
   Approving or denying immediately updates the list, tab badge, and session status.

5. Test Computer Controls & Todos:
   Open the Computer tab (“Sample Mac”) to test media controls, volume/brightness/mute/keep-awake, timers, sample actions, and the Weather plugin card.
   Tap the Todos card to open the to-do page; use the “Previous day” / “Next day” arrows, add a to-do, toggle completion, and swipe left to delete.

6. Test Clipboard, File Shelf & Desktop View:
   - Clipboard tab: filter by all/text/links/images and send new text to the sample clipboard.
   - On the Computer tab open “File shelf” to browse sample files, and “Desktop view” to see windows, static window previews, element outlines, and “Elements”. Desktop view is read-only in demo mode; the red emergency stop button is what a real user taps to immediately halt all phone-driven actions on the computer.

7. Switch Language & Exit:
   Under Settings › Language, switch between English and Chinese. Tap “Exit” in the top banner (or Settings › Tools › Exit demo mode) to return to the welcome screen.
```
