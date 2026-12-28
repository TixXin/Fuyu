# 浮屿 Fuyu 隐私政策 / Privacy Policy

生效日期：2026-12-28

## 中文

浮屿（Fuyu）是在你的电脑上运行的桌面工具。我们不运营收集用户数据的服务器，应用里没有统计、遥测或广告。

**只在本机处理的数据**：待办、笔记、设置、剪贴板历史、截图和录屏、系统通知（QQ、微信、即时通讯消息提醒）、媒体播放信息、AI 代理（如 Claude Code、Codex）的会话状态。这些数据保存在你电脑上的 `%USERPROFILE%\.fuyu` 和应用数据目录里，不会上传给我们。

**你开启或填写后才会联网的功能**：下面的功能只有在你开启、填写账号或主动使用时才会连接对应的服务（「WorkBuddy 可用积分」默认开，单独写明；其他默认就会联网的见下一节）。传输的只是该功能需要的内容，适用对方服务的隐私政策：

- 邮箱提醒：用你填写的账号连接你的邮箱服务器（IMAP）。
- 日历：连接你填写的 CalDAV 服务或日历订阅链接。
- 快捷翻译、AI 改写：把你选中的文字发给你选择的翻译或 AI 服务（如 DeepSeek、OpenAI、Kimi、智谱等），使用你自己填写的密钥。
- 截图问 AI（默认关，在截图设置里打开）：只有你在截图工具栏点「问 AI」并发问时才发送，发往你在「设置 › AI 服务」里选的服务。那个模型没标「能看图」时只发本机识别出的文字；标了时发选区截图（连同你的标注，缩到最长边 1600 像素），第一次发到某个云端服务前会单独问你。本机模型（如 Ollama、LM Studio）不出你的电脑。
- 截图和贴图的原位翻译：只有你点了工具栏或贴图标注栏的「原位翻译」才发送。先在本机识别选区或贴图里的文字，只把识别出的文字发给快捷翻译里选的服务，不发图片；译文在本机画回原来的位置。
- 跨设备同步：把加密后的数据写到你指定的文件夹或 WebDAV 服务，加密密码只保存在你的设备上。
- 手机推送：通过你填写的 Bark 设备地址发送提醒。
- AI 用量：你填写智谱、Kimi、OpenRouter 等服务的密钥，或打开 Claude 的直接查询、Codex 的官方额度读取后，向对应的服务查询你的用量。默认就会查的见下一节的「AI 额度」。
- WorkBuddy 可用积分（默认开，从 0.4.2-beta.2 起；只对用过 WorkBuddy 国内版的电脑有效）：
  - 读什么：可用积分、已用积分、总量、按来源分的几个小计和套餐名；查不到个人积分时，会再查一次企业用量。浮屿把查询交给本机正在运行的 WorkBuddy，由它用自己的登录去查，再把结果交回来。为了和它建立连接，浮屿会读取 WorkBuddy 留在本机的连接密钥，只用来查积分，不保存、不外传；不读取你的 WorkBuddy 登录令牌。账号、订单编号这些一起返回的内容直接丢掉。
  - 什么时候读：只在你打开 Agent 页，或鼠标停在收起条的用量环上、卡片正要显示这一项时，后台不查；岛自己弹出的提醒卡和审批卡不算打开 Agent 页，也不查。自动查询 5 分钟内不重复；点用量环手动刷新，至少隔 1 分钟；WorkBuddy 没开、没连上或没登录时，Agent 页开着就每分钟再看一次；没连上时会看一眼 WorkBuddy 的程序在不在运行。电脑上没有 WorkBuddy 国内版会话记录时，完全不连接。
  - 存不存：上次读到的可用积分、已用积分、总量、是否不限额和读到的时间，会在电脑上存一份（浮屿数据目录的 `workbuddy-credits.json`，2026-12-27 之后的版本起），重启后先显示它，再去刷新；按来源分的小计和套餐名不存，只留在内存里。超过 24 小时不再使用，浮屿下次读到它时删掉；WorkBuddy 退出登录、没能确认对方是你自己的 WorkBuddy，或关掉开关时也会删。都不发给我们。你配对过手机的话，这个数会和其他用量一起发到手机，手机会加密存一份，断开时也能看到。读取的状态变了时，电脑上会记一行日志（`workbuddy-credits.log`）：时间、版本、状态、停在哪一步和错误码，不含积分数、账号和连接密钥，也不发给我们。
  - 谁还看得到：你装的插件里，能读用量的也看得到剩余积分。插件不能直接叫浮屿去查，但可以替你打开 Agent 页；页面开着时，浮屿照常会查。
  - 怎么关：设置 → AI Agent → 用量与会话环，关掉「显示 WorkBuddy 可用积分」。关掉后立刻不再连接，电脑上的结果（内存里的和存的那份）也清掉；手机上那份要等手机下次连上电脑才会更新。
  - 风险：这不是 WorkBuddy 公开的接口，它更新后可能失效；也可能不符合它的用户协议，最重可能封号甚至注销账号，目前没查到有人因为只查积分被处理。
- 插件和主题市场：从 GitHub 下载插件、主题和列表，可能经过第三方镜像（见下一节）。

**不用你开启也会联网的情况**：下面这些默认就会联网。「AI 额度」会用到你的登录信息或密钥，「在线歌词」会发送歌曲信息；其他几项只是下载公开的文件，不带你的账号和内容。对方都能看到你的 IP 地址。

- 检查和下载更新（从 Microsoft Store 安装的版本没有这一项）：启动后不久检查一次，之后默认每小时一次，连接官网 `fuyu.tix.xin` 和 GitHub。发现新版本后默认自动下载安装包，可能经过第三方镜像；按流量计费的网络和便携版不自动下载。在「设置 › 关于」关掉「自动检查更新」就不再自动检查；把「自动更新」改成「只提醒」就不自动下载。
- 下载 Node 运行环境：插件功能靠 Node 运行。电脑上没有 22.15 或更新的 Node 时，浮屿启动后自己下载一份，来源是 `cdn.npmmirror.com`、`mirrors.cloud.tencent.com` 和 `nodejs.org`，下载后会校验。电脑上先装好 Node 就不会下载。
- 在线歌词（新安装时默认开）：放歌时，如果本机没有这首歌的歌词，会把歌名、歌手、专辑和时长发给歌词库 LRCLIB（`lrclib.net`）。系统语言是中文时，默认还会把歌名、歌手和时长发给酷狗、QQ 音乐和网易云音乐；向网易云查时，还会用歌曲编号从 GitHub 上的开源歌词库 AMLL 取逐字歌词。找到的歌词存在本机。在设置的「歌词来源」页关掉「在线查找歌词」就全部不查；只关掉「也查酷狗、QQ 音乐和网易云」，就只查 LRCLIB。
- AI 额度：「AI Agent」功能默认开着，会显示你的 AI 额度。浮屿用你电脑上已有的登录信息或密钥，向各自的服务查询，不发给我们：
  - 登录过 Antigravity、Cursor 或 DeepSeek Harness 时，查询这几家的额度。
  - Claude Code 里配了智谱或 Kimi 的地址和密钥时，查询智谱或 Kimi 的额度。
  - Claude 的额度平时只读本机记录，记录过旧时才补查：先让本机的 Claude Code 去查，找不到它或没查成时，再用它保存的登录令牌向 Anthropic 查。要单独停掉，关掉「Claude Code：额度旧了时补查一次」。
  - 怎么关：关掉「AI Agent」功能。你另外打开了「Claude 用量」（收起的岛上的用量环）的，也要一起关掉。
- AI 价格表：为了估算 AI 代理的花费，显示用量时会从 GitHub 上的第三方项目 LiteLLM（`raw.githubusercontent.com`）更新价格，最多一天一次；没取成的，至少隔 1 小时再试。关掉「AI Agent」功能后不再自动更新。
- 首次引导：第一次使用时的引导页会从 GitHub 取插件市场的清单（用来推荐插件）和社区群列表。清单可能经过第三方镜像；社区群列表在 GitHub 连不上时改从 `fuyu.tix.xin` 取。
- 桌面组件的市场包：浮屿有的内置功能正在搬到插件市场，目前是「桌面组件」。取到市场清单时（首次引导，或你打开插件市场），浮屿会顺带下载并装上它的市场包。你卸载过它，就不会再自动装。
- 市场插件的更新：装有市场插件（包括上面这个市场包）或市场动作时，启动约 30 秒后检查一次，之后每 6 小时一次：下载市场清单、撤销名单、图标和截图，有新版本时可能自动更新。都从 GitHub 或第三方镜像下载。关掉「自动检查更新」不会停掉这一项，卸载全部市场插件和市场动作后才会停。

上面说的第三方镜像是 `gh-proxy.org`、`gh-proxy.com`、`hk.gh-proxy.org` 和 `ghproxy.net`，用来在直连 GitHub 慢或连不上时下载。不想经过它们，在设置的「网络」页关掉「启用 GitHub 加速」。

**账号和密钥**：你填写的密码、授权码和 API 密钥保存在 Windows 凭据管理器里，只用于连接对应的服务。

**更新**：从 Microsoft Store 安装的版本由 Microsoft Store 负责更新，应用自己不检查更新。

**删除数据**：卸载应用，并删除 `%USERPROFILE%\.fuyu` 文件夹，即可清除本机数据。凭据可以在设置里移除，或在 Windows 凭据管理器里删除。

**儿童**：浮屿不面向儿童收集任何信息。

**变更和联系**：本政策更新时会修改这个页面和生效日期。有问题请在 https://github.com/TixXin/fuyu/issues 提出。

## English

Fuyu is a desktop tool that runs on your computer. We do not run servers that collect user data, and the app contains no analytics, telemetry or ads.

**Data processed only on your device**: todos, notes, settings, clipboard history, screenshots and recordings, system notifications (QQ, WeChat and messenger alerts), media playback information, and the session status of AI agents such as Claude Code and Codex. This data is stored on your computer in `%USERPROFILE%\.fuyu` and the app data folder and is never uploaded to us.

**Features that go online only when you turn them on or fill them in**: each of the following connects to its service only after you enable it, enter an account, or use it ("WorkBuddy credits left" is on by default and explained separately; everything else that goes online by default is in the next section). Only the content the feature needs is sent, and that service's own privacy policy applies:

- Mail alerts: connect to your mail server (IMAP) with the account you enter.
- Calendar: connect to the CalDAV service or calendar subscription link you enter.
- Quick translation and AI rewrite: send the text you select to the translation or AI service you choose (such as DeepSeek, OpenAI, Kimi or Zhipu), using your own API key.
- Screenshot ask AI (off by default, turned on in screenshot settings): sends only when you click Ask AI on the screenshot toolbar and ask, to the service chosen in Settings > AI services. If that model is not marked as able to see pictures, only the text read on your computer is sent; if it is, the selected area is sent (with your marks, scaled to at most 1600 pixels on the longest side), and you are asked first the first time it would go to each cloud service. Local models (such as Ollama or LM Studio) keep it on your computer.
- Translating a screenshot or a pinned picture in place: sends only when you click Translate in place on the toolbar or the pinned picture's markup bar. The text in the selected area or the pinned picture is first read on your computer, and only that text is sent to the service chosen in Quick translation, never the picture; the translation is drawn back in place on your computer.
- Cross-device sync: write encrypted data to the folder or WebDAV service you choose; the encryption password stays on your devices.
- Phone push: send alerts through the Bark device address you enter.
- AI usage: after you enter a key for a service such as Zhipu, Kimi or OpenRouter, or turn on asking Anthropic directly for Claude or reading the official usage for Codex, query your usage from that service. What is asked by default is under "AI limits" in the next section.
- WorkBuddy credits left (on by default, from 0.4.2-beta.2; only on computers where the China edition of WorkBuddy has been used):
  - What is read: the credits left, the credits used, the total, the subtotals by source, and the plan name; if there are no personal credits, the usage of your company plan is looked up once more. Fuyu hands the query to the WorkBuddy running on your computer, which looks it up with its own sign-in and passes the result back. To connect, Fuyu reads the connection key WorkBuddy keeps on your computer; it is used only to look up the credits and is never saved or sent elsewhere. Fuyu does not read your WorkBuddy sign-in token. Anything else in the answer, such as account or order numbers, is dropped.
  - When: only while the Agent page is open, or when you hover the usage ring on the collapsed island and the card is about to show it, and never in the background; alert and approval cards that pop up by themselves do not count as opening the Agent page and trigger no lookup. Automatic lookups are at least 5 minutes apart; clicking the usage ring refreshes at most once a minute; while WorkBuddy is closed, cannot be reached or is signed out and the Agent page is open, Fuyu tries again once a minute; when it cannot connect, it checks whether the WorkBuddy program is running. If the computer has no session records from the China edition of WorkBuddy, Fuyu never connects.
  - Whether it is stored: the last credits left, credits used, total, whether they are unlimited, and the time they were read are kept on your computer (`workbuddy-credits.json` in Fuyu's data folder, in versions after 2026-12-27) and shown first after a restart, before a new lookup; the subtotals by source and the plan name are not kept and stay in memory. The copy is not used once it is 24 hours old and is deleted the next time Fuyu reads it; it is also deleted when WorkBuddy is signed out, when Fuyu cannot confirm it is your own WorkBuddy, or when you turn the switch off. None of it is sent to us. If you paired a phone, the number is sent there with your other usage, and the phone keeps an encrypted copy so you can see it while disconnected. When the result of a lookup changes, one line is added to a log on your computer (`workbuddy-credits.log`): the time, the version, the state, the step it stopped at and an error code. It holds no credits, account or connection key and is not sent to us.
  - Who else can see it: plugins you installed that can read your usage also see the credits left. A plugin cannot ask Fuyu to look them up directly, but it can open the Agent page for you, and Fuyu looks them up as usual while that page is open.
  - How to turn it off: Settings > AI Agent > Usage and session rings, switch off "Show WorkBuddy credits left". Fuyu stops connecting at once and clears the result on the computer, both in memory and the kept copy; the copy on your phone is updated the next time it connects.
  - Risks: this is not a public WorkBuddy interface, so an update may break it. It may also not comply with WorkBuddy's terms, and in the worst case the account could be banned or even deleted; we have found no case of anyone being penalized just for checking credits.
- Plugin and theme market: download plugins, themes and lists from GitHub, possibly through third-party mirrors (see the next section).

**What goes online without you turning it on**: the following connect by default. "AI limits" uses your sign-ins or keys, and "Online lyrics" sends song details; the others only download public files and carry none of your accounts or content. Every service contacted can see your IP address.

- Checking for and downloading updates (not in the version installed from Microsoft Store): once shortly after Fuyu starts and then every hour by default, from the website `fuyu.tix.xin` and GitHub. When there is a new version, its installer is downloaded automatically by default, possibly through third-party mirrors; not on a metered connection and not in the portable version. In Settings > About, switch off "Check for updates automatically" to stop the checks, or set "Automatic updates" to "Remind only" to stop the downloads.
- Downloading the Node runtime: plugin features run on Node. If your computer has no Node 22.15 or newer, Fuyu downloads a copy after it starts, from `cdn.npmmirror.com`, `mirrors.cloud.tencent.com` or `nodejs.org`, and verifies it. With Node already installed on your computer nothing is downloaded.
- Online lyrics (on by default in a new installation): when a song plays and its lyrics are not on your computer, the title, artist, album and length are sent to the lyrics library LRCLIB (`lrclib.net`). If your system language is Chinese, the title, artist and length are by default also sent to Kugou, QQ Music and NetEase Cloud Music; when NetEase is asked, its song number is also used to fetch word-by-word lyrics from AMLL, an open lyrics library on GitHub. Lyrics that are found are kept on your computer. On the "Lyrics sources" page in Settings, switch off "Find lyrics online" to stop all of this, or only "Also ask Kugou, QQ Music and NetEase" to ask LRCLIB alone.
- AI limits: the AI Agent feature is on by default and shows your AI limits. Fuyu uses sign-ins or keys already on your computer to ask each service, and sends none of them to us:
  - If you are signed in to Antigravity, Cursor or DeepSeek Harness, Fuyu asks for your limits there.
  - If Claude Code is set up with the address and key of Zhipu or Kimi, Fuyu asks Zhipu or Kimi for your limits.
  - For Claude, Fuyu normally reads only the records on your computer and asks only when they are out of date: first through the Claude Code on your computer, and if that is not found or fails, from Anthropic with the login token Claude Code saved. To stop only this, switch off "Claude Code: check once when usage goes stale".
  - How to turn it off: switch off the AI Agent feature. If you also turned on "Claude usage" (the usage rings on the collapsed island), switch that off too.
- AI price table: to estimate what AI agents cost, Fuyu updates prices from LiteLLM, a third-party project on GitHub (`raw.githubusercontent.com`), when it shows usage: at most once a day, and at least 1 hour after a failed try. With the AI Agent feature off it is no longer updated automatically.
- First-run guide: the guide shown the first time you use Fuyu fetches the plugin market list (to recommend plugins) and the list of community groups from GitHub. The market list may come through third-party mirrors; the community list comes from `fuyu.tix.xin` when GitHub cannot be reached.
- The market package of Desktop widgets: some built-in features of Fuyu are moving to the plugin market, at present Desktop widgets. When Fuyu fetches the market list (in the first-run guide, or when you open the plugin market), it also downloads and installs this package. If you uninstall it, it is not installed automatically again.
- Updates of market plugins: while a market plugin (including the package above) or a market action is installed, Fuyu checks about 30 seconds after it starts and then every 6 hours: it downloads the market list, the revocation list, icons and screenshots, and may update plugins automatically. All of this comes from GitHub or third-party mirrors. Switching off "Check for updates automatically" does not stop this; it stops when no market plugin or market action is installed.

The third-party mirrors mentioned above are `gh-proxy.org`, `gh-proxy.com`, `hk.gh-proxy.org` and `ghproxy.net`, used to download when GitHub is slow or cannot be reached directly. To avoid them, switch off "Enable GitHub acceleration" on the "Network" page in Settings.

**Accounts and keys**: passwords, authorization codes and API keys you enter are kept in Windows Credential Manager and used only to connect to the matching service.

**Updates**: the version installed from Microsoft Store is updated by Microsoft Store; the app does not check for updates itself.

**Deleting your data**: uninstall the app and delete the `%USERPROFILE%\.fuyu` folder to remove the data on your device. Credentials can be removed in Settings or in Windows Credential Manager.

**Children**: Fuyu does not collect any information from children.

**Changes and contact**: when this policy changes, this page and its effective date are updated. Questions are welcome at https://github.com/TixXin/fuyu/issues.
