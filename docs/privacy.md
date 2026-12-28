# 浮屿 Fuyu 隐私政策 / Privacy Policy

生效日期：2026-12-23

## 中文

浮屿（Fuyu）是在你的电脑上运行的桌面工具。我们不运营收集用户数据的服务器，应用里没有统计、遥测或广告。

**只在本机处理的数据**：待办、笔记、设置、剪贴板历史、截图和录屏、系统通知（QQ、微信、即时通讯消息提醒）、媒体播放信息、AI 代理（如 Claude Code、Codex）的会话状态。这些数据保存在你电脑上的 `%USERPROFILE%\.fuyu` 和应用数据目录里，不会上传给我们。

**你开启或填写后才会联网的功能**：下面的功能只有在你开启、填写账号或主动使用时才会连接对应的服务（「WorkBuddy 可用积分」默认开，单独写明）。传输的只是该功能需要的内容，适用对方服务的隐私政策：

- 邮箱提醒：用你填写的账号连接你的邮箱服务器（IMAP）。
- 日历：连接你填写的 CalDAV 服务或日历订阅链接。
- 快捷翻译、AI 改写：把你选中的文字发给你选择的翻译或 AI 服务（如 DeepSeek、OpenAI、Kimi、智谱等），使用你自己填写的密钥。
- 截图问 AI（默认关，在截图设置里打开）：只有你在截图工具栏点「问 AI」并发问时才发送，发往你在「设置 › AI 服务」里选的服务。那个模型没标「能看图」时只发本机识别出的文字；标了时发选区截图（连同你的标注，缩到最长边 1600 像素），第一次发到某个云端服务前会单独问你。本机模型（如 Ollama、LM Studio）不出你的电脑。
- 截图和贴图的原位翻译：只有你点了工具栏或贴图标注栏的「原位翻译」才发送。先在本机识别选区或贴图里的文字，只把识别出的文字发给快捷翻译里选的服务，不发图片；译文在本机画回原来的位置。
- 歌词：在你开启在线歌词后，用歌名、歌手查询 LRCLIB 等歌词服务。
- 跨设备同步：把加密后的数据写到你指定的文件夹或 WebDAV 服务，加密密码只保存在你的设备上。
- 手机推送：通过你填写的 Bark 设备地址发送提醒。
- AI 用量：在你开启后，用本机已有的凭据向 Anthropic、智谱、Kimi 查询你的用量。
- WorkBuddy 可用积分（默认开，从 0.4.2-beta.2 起；只对用过 WorkBuddy 国内版的电脑有效）：
  - 读什么：可用积分、已用积分、总量、按来源分的几个小计和套餐名；查不到个人积分时，会再查一次企业用量。浮屿把查询交给本机正在运行的 WorkBuddy，由它用自己的登录去查，再把结果交回来。为了和它建立连接，浮屿会读取 WorkBuddy 留在本机的连接密钥，只用来查积分，不保存、不外传；不读取你的 WorkBuddy 登录令牌。账号、订单编号这些一起返回的内容直接丢掉。
  - 什么时候读：只在你打开 Agent 页，或鼠标停在收起条的用量环上、卡片正要显示这一项时，后台不查；岛自己弹出的提醒卡和审批卡不算打开 Agent 页，也不查。自动查询 5 分钟内不重复；点用量环手动刷新，至少隔 1 分钟；WorkBuddy 没开、没连上或没登录时，Agent 页开着就每分钟再看一次；没连上时会看一眼 WorkBuddy 的程序在不在运行。电脑上没有 WorkBuddy 国内版会话记录时，完全不连接。
  - 存不存：上次读到的可用积分、已用积分、总量、是否不限额和读到的时间，会在电脑上存一份（浮屿数据目录的 `workbuddy-credits.json`，2026-12-27 之后的版本起），重启后先显示它，再去刷新；按来源分的小计和套餐名不存，只留在内存里。超过 24 小时不再使用，浮屿下次读到它时删掉；WorkBuddy 退出登录、没能确认对方是你自己的 WorkBuddy，或关掉开关时也会删。都不发给我们。你配对过手机的话，这个数会和其他用量一起发到手机，手机会加密存一份，断开时也能看到。读取的状态变了时，电脑上会记一行日志（`workbuddy-credits.log`）：时间、版本、状态、停在哪一步和错误码，不含积分数、账号和连接密钥，也不发给我们。
  - 谁还看得到：你装的插件里，能读用量的也看得到剩余积分。插件不能直接叫浮屿去查，但可以替你打开 Agent 页；页面开着时，浮屿照常会查。
  - 怎么关：设置 → AI Agent → 用量与会话环，关掉「显示 WorkBuddy 可用积分」。关掉后立刻不再连接，电脑上的结果（内存里的和存的那份）也清掉；手机上那份要等手机下次连上电脑才会更新。
  - 风险：这不是 WorkBuddy 公开的接口，它更新后可能失效；也可能不符合它的用户协议，最重可能封号甚至注销账号，目前没查到有人因为只查积分被处理。
- 插件和主题市场：从 GitHub 下载插件、主题和列表。

**账号和密钥**：你填写的密码、授权码和 API 密钥保存在 Windows 凭据管理器里，只用于连接对应的服务。

**更新**：从 Microsoft Store 安装的版本由 Microsoft Store 负责更新，应用自己不检查更新。

**删除数据**：卸载应用，并删除 `%USERPROFILE%\.fuyu` 文件夹，即可清除本机数据。凭据可以在设置里移除，或在 Windows 凭据管理器里删除。

**儿童**：浮屿不面向儿童收集任何信息。

**变更和联系**：本政策更新时会修改这个页面和生效日期。有问题请在 https://github.com/TixXin/fuyu/issues 提出。

## English

Fuyu is a desktop tool that runs on your computer. We do not run servers that collect user data, and the app contains no analytics, telemetry or ads.

**Data processed only on your device**: todos, notes, settings, clipboard history, screenshots and recordings, system notifications (QQ, WeChat and messenger alerts), media playback information, and the session status of AI agents such as Claude Code and Codex. This data is stored on your computer in `%USERPROFILE%\.fuyu` and the app data folder and is never uploaded to us.

**Features that go online only when you turn them on or fill them in**: each of the following connects to its service only after you enable it, enter an account, or use it ("WorkBuddy credits left" is on by default and explained separately). Only the content the feature needs is sent, and that service's own privacy policy applies:

- Mail alerts: connect to your mail server (IMAP) with the account you enter.
- Calendar: connect to the CalDAV service or calendar subscription link you enter.
- Quick translation and AI rewrite: send the text you select to the translation or AI service you choose (such as DeepSeek, OpenAI, Kimi or Zhipu), using your own API key.
- Screenshot ask AI (off by default, turned on in screenshot settings): sends only when you click Ask AI on the screenshot toolbar and ask, to the service chosen in Settings > AI services. If that model is not marked as able to see pictures, only the text read on your computer is sent; if it is, the selected area is sent (with your marks, scaled to at most 1600 pixels on the longest side), and you are asked first the first time it would go to each cloud service. Local models (such as Ollama or LM Studio) keep it on your computer.
- Lyrics: after you turn on online lyrics, look up the song title and artist on lyrics services such as LRCLIB.
- Cross-device sync: write encrypted data to the folder or WebDAV service you choose; the encryption password stays on your devices.
- Phone push: send alerts through the Bark device address you enter.
- AI usage: after you turn it on, query your usage from Anthropic, Zhipu or Kimi with credentials already on your computer.
- WorkBuddy credits left (on by default, from 0.4.2-beta.2; only on computers where the China edition of WorkBuddy has been used):
  - What is read: the credits left, the credits used, the total, the subtotals by source, and the plan name; if there are no personal credits, the usage of your company plan is looked up once more. Fuyu hands the query to the WorkBuddy running on your computer, which looks it up with its own sign-in and passes the result back. To connect, Fuyu reads the connection key WorkBuddy keeps on your computer; it is used only to look up the credits and is never saved or sent elsewhere. Fuyu does not read your WorkBuddy sign-in token. Anything else in the answer, such as account or order numbers, is dropped.
  - When: only while the Agent page is open, or when you hover the usage ring on the collapsed island and the card is about to show it, and never in the background; alert and approval cards that pop up by themselves do not count as opening the Agent page and trigger no lookup. Automatic lookups are at least 5 minutes apart; clicking the usage ring refreshes at most once a minute; while WorkBuddy is closed, cannot be reached or is signed out and the Agent page is open, Fuyu tries again once a minute; when it cannot connect, it checks whether the WorkBuddy program is running. If the computer has no session records from the China edition of WorkBuddy, Fuyu never connects.
  - Whether it is stored: the last credits left, credits used, total, whether they are unlimited, and the time they were read are kept on your computer (`workbuddy-credits.json` in Fuyu's data folder, in versions after 2026-12-27) and shown first after a restart, before a new lookup; the subtotals by source and the plan name are not kept and stay in memory. The copy is not used once it is 24 hours old and is deleted the next time Fuyu reads it; it is also deleted when WorkBuddy is signed out, when Fuyu cannot confirm it is your own WorkBuddy, or when you turn the switch off. None of it is sent to us. If you paired a phone, the number is sent there with your other usage, and the phone keeps an encrypted copy so you can see it while disconnected. When the result of a lookup changes, one line is added to a log on your computer (`workbuddy-credits.log`): the time, the version, the state, the step it stopped at and an error code. It holds no credits, account or connection key and is not sent to us.
  - Who else can see it: plugins you installed that can read your usage also see the credits left. A plugin cannot ask Fuyu to look them up directly, but it can open the Agent page for you, and Fuyu looks them up as usual while that page is open.
  - How to turn it off: Settings > AI Agent > Usage and session rings, switch off "Show WorkBuddy credits left". Fuyu stops connecting at once and clears the result on the computer, both in memory and the kept copy; the copy on your phone is updated the next time it connects.
  - Risks: this is not a public WorkBuddy interface, so an update may break it. It may also not comply with WorkBuddy's terms, and in the worst case the account could be banned or even deleted; we have found no case of anyone being penalized just for checking credits.
- Plugin and theme market: download plugins, themes and lists from GitHub.

**Accounts and keys**: passwords, authorization codes and API keys you enter are kept in Windows Credential Manager and used only to connect to the matching service.

**Updates**: the version installed from Microsoft Store is updated by Microsoft Store; the app does not check for updates itself.

**Deleting your data**: uninstall the app and delete the `%USERPROFILE%\.fuyu` folder to remove the data on your device. Credentials can be removed in Settings or in Windows Credential Manager.

**Children**: Fuyu does not collect any information from children.

**Changes and contact**: when this policy changes, this page and its effective date are updated. Questions are welcome at https://github.com/TixXin/fuyu/issues.
