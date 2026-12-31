---
status: accepted
last_reviewed: 2026-12-23
---

# 媒体、消息、设备、桌面怎么拆

> 状态：2026-12-23 已点头。是 [PRD](../prd.md) 的细节，总表见 [features.md](../features.md)。
>
> 只读代码得出，没有编译，也没有跑过，对着 `main` 的 `1493e86c2` 核过。写「估」的没有实测。

**怎么数的**：用脚本数物理行。单独的测试文件不算，写在同一个文件里的测试没扣。Rust 只算内核和外壳，两边共用的 `fuyu-platform` 没算。这一组合计约 10.4 万行：Rust 3.7 万、后台 JS 1.6 万、界面 5.1 万。并给别的插件的两小块（快捷启动、收起条时钟）没算在里面。

**路径简写**：内核 = `src/desktop/tauri/crates/fuyu-kernel/src/`；外壳 = `src/desktop/tauri/src/`；平台 = `src/desktop/tauri/crates/fuyu-platform/src/`；界面 = `src/desktop/ui/`；官方 = `plugins/v3/official/`。

**几个词**：**活数据**是一直在变的数（进度、声音大小），绑在界面上由主程序自己画，不叫醒插件。**编号**是图片、长文这类大块数据的号，东西留在主程序，插件只拿号。**还原单**记着「动过别人的什么、怎么改回去」。

## 1. 一页结论

21 块内置功能、8 个官方插件，拆完是：

- **14 个插件**：8 个是合并或拆开的，见下表；6 个一对一重写。
- **3 样归主程序**：桌面组件画布、主题、字体。
- **2 小块并给别的插件**：快捷启动并进应用启动台，收起条上的时钟并进世界时钟，都在[效率这份](productivity.md)。
- **1 个不做**：设置窗口的聚焦布局。

| 新插件 | 由谁合成 | 为什么是一回事 |
|---|---|---|
| `music` | 音乐、官方 `now-playing` | 换歌提示自己又轮询一遍，还自带 17 个播放器名字；内核里已有 78 个 |
| `messages` | QQ、微信的「有新消息」、8 款聊天软件、应用通知 | 听的是同一批系统事件 |
| `wechat-content` | 从微信提醒里拆出来 | 要改微信的内存，风险和别的不一样 |
| `mail` | 从消息里拆出来 | 协议、附件、写信都是自己的，和消息只共用提醒和未读 |
| `devices` | 插拔提示、外设电量、笔记本电池 | 前两个本来就共用一个后台（`内核/device_events/mod.rs:494`、510） |
| `system-indicators` | 音量和亮度、大写锁定、摄像头和麦克风标记 | 都是「系统变了，岛上亮一下」 |
| `system-monitor` | 官方 `system-monitor`、内置的 CPU、内存、网速组件 | 同样的读数，两套代码 |
| `center-pattern` | 中心图案、宠物 | 宠物只是图案的一种 |

合并或改名以后，旧 id 都留作别名，对照表一直带着。

另外 6 个一对一重写：`lyrics`、`daily-widgets`、`weather`、`stock`、`external-storage`、`github-issues`。

能合就合也为了省内存：[小样](../../../investigations/plugins/rust-plugin-kernel-spike.md)里 30 个插件占 19 MB，一个约 0.6 MB。

**先后和大小：**

| 批 | 做什么 |
|---|---|
| 1 试点 | `system-indicators`（M）、`github-issues`（S） |
| 2 天天用的 | `music`（L）、`lyrics`（L，在音乐之后）、`messages`（L） |
| 3 常用 | `mail`（L，在消息之后）、`devices`（M）、`system-monitor`（M）、`daily-widgets`（M）、`weather`（L）；主程序的桌面组件画布（L）、主题（S）、字体（S） |
| 4 其余 | `wechat-content`（M，默认不装）、`center-pattern`（S）、`stock`（M）、`external-storage`（M） |

## 2. 五个共用的难题

### 2.1 一直在变的数，怎么不叫醒插件

现在的频率：

| 数据 | 多久一次 | 出处 |
|---|---|---|
| 声音大小 | 问后台 500 毫秒，画波形 30 毫秒 | `界面/features/media/useAudioLevel.ts:89`、`MediaWaveform.tsx:50` |
| 播放进度 | 500 毫秒 | `界面/features/media/MusicProgress.tsx:9` |
| 歌词当前句 | 200 毫秒 | `界面/features/media/lyrics/LyricsView.tsx:11` |
| 拖音量滑块 | 60 毫秒 | `界面/features/system-levels/plugin/levelsWidget.tsx:11` |

照搬过去，插件会一直被叫醒。[插件方案](../../plugins/v4-rust-plugins.md)定的线是：连续 5 分钟每秒被叫醒 10 次以上，就放慢。

**做法：主程序养几路活数据，界面树只写绑哪一路。**

| 活数据 | 怎么来 | 哪个组件画 |
|---|---|---|
| 播放进度 | 系统只在换歌、暂停、拖动时报一次，中间按时钟推算 | `progress`、`slider`、`timed-text` |
| 声音大小 | 主程序采样 | `waveform` |
| 音量、静音 | 系统变了会说，两个系统都一样；订阅不上才每 100 毫秒读一次（`内核/system_levels/mod.rs:122`） | `slider`、`progress` |
| 亮度 | 每 400 毫秒读一次，20 秒没变就改成 1 秒 | `slider`、`progress` |
| 现在时间、倒计时 | 主程序的时钟 | `time-text` |
| CPU、内存、网速、电量 | 主程序定时读 | `progress` |

三条规矩：

1. 插件只在「事情变了」时被叫醒：换歌、暂停、越过某个值（例如电量低于 20%）。
2. 没有一个看得见的组件绑着它，主程序就停采。
3. 滑块两头都通：拖的时候主程序直接改音量，松手才告诉插件一次。

`metric` 能直接绑活数据，系统监控的大数字不用叫醒插件。`chart` 不能，曲线由插件在页面开着时每 1–2 秒收一份新数，离上面那条线还远。

### 2.2 微信、QQ 的消息靠什么听到

| 谁 | Windows | Mac |
|---|---|---|
| QQ、应用通知 | 系统通知，每 1 秒问一次（`外壳/toast_notifications/mod.rs:36`、`poller.rs:34`） | QQ 看程序坞图标上的未读数，每 3 秒读一次（`外壳/macos/dock_badges.rs:26`、209），要「辅助功能」授权；应用通知在 Mac 上没有 |
| 8 款聊天软件 | 系统通知，加任务栏闪动（`外壳/im_sources/windows.rs:90`） | 同 QQ；TIM 没装也没开就不显示 |
| 微信 | 不发系统通知，只靠任务栏闪动（`外壳/wechat_reminders/source.rs:18`、272、379） | 同 QQ |

Windows 有「来了就通知我」的接口，但只给 MSIX 打包的程序用，所以只能每秒问（[调研](../../../research/features/im-message-sources.md)）。

**这些进主程序**，名字里都没有业务词：

- 别的程序发了系统通知（`notify`）：只问一路，分给所有要听的插件。向 Windows 要「读通知」许可的那一下必须在主线程（`外壳/toast_notifications/access.rs:13`）。
- 任务栏按钮闪了（`windows`）、哪个程序切到最前了（`apps`）、程序坞角标变了（`notify`）。
- 点一下某个程序的托盘图标（`apps`，要新加）。现在打开 QQ 是挨个试 2–256 号图标，再发一次双击（`外壳/qq_notifications/launcher.rs:134`、144）。

**这些进插件**：QQ 的程序编号、8 款软件各叫什么（`内核/im_sources/specs.rs:79`，本来就是一张纯数据表）、验证码怎么认、看过就清的规则。

**横幅不归消息插件。** 有 12 个官方插件用 `messages/v1`：闹钟、书签、倒数日、外部存储、GitHub 问题、健康提醒、手机桥、换歌提示、番茄钟、待办摘要、天气、窗口贴靠。它们都只用它弹横幅、收按钮的点击。可是现在关掉消息插件，插件通知就全停（[行为清单](../agents-and-messages.md)「消息：消息页、横幅与未读」）。新版的横幅归岛的框架：插件往接入点 `island.banner/v2` 放一条，改字、撤掉、按钮的点击都从这里走，见[外壳第四节](../shell-framework.md#四接入点插件的界面能放到哪)。

**聊天消息不会弹几条就停。** 用户打开了提醒的来源（聊天、邮件），和用户自己动手引起的提示（调音量、插拔设备、按大写锁定），都不占打断的次数，连着被关照样降级。规则只有一份，见[外壳框架「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁)。

### 2.3 邮件的 HTML 正文，没有网页引擎怎么画

**现在本来就不认 CSS。** 消毒时只留 30 种标签、8 种属性，没有 `style`，也没有 `class`（`界面/features/messages/mail/MailPanel.tsx:48`–50）。所以一个组件就能做到现在的样子。

组件是 `rich-html`：

1. 主程序解析 HTML，只认这 30 种标签，变成段落、标题、列表、引用、代码、表格、图片、链接几种块。脚本和样式直接丢掉。
2. 照现在的规则，只有第一行全是表头、每行至少两格的表才画格线，其余的表当排版用（同文件的 `markDataTables`）。
3. 图片只认编号。远程图默认不下载，写明拦了几张，用户点了才由主程序下。
4. 正文不进插件。插件只拿到编号、摘要和附件名单，把编号交给组件。
5. 花哨的营销邮件排不出原样，现在也排不出。留一个「用浏览器打开」按钮。

组件库自带简单的 HTML 渲染，[调研](../../../research/platform/gpui-desktop.md)推断它到不了现在的水平。先拿 20 封真实邮件试，不够再自己写。

### 2.4 桌面组件：哪边归谁

| 归主程序（画布） | 归插件（卡片） |
|---|---|
| 开窗、压在桌面那一层、空白处点击落到桌面图标 | 卡片里的内容，就是一棵界面树 |
| 16 px 网格、吸附、不重叠、拔掉屏幕后去哪、撤销 | 支持哪几种大小 |
| 被窗口盖住 92% 以上就停刷新（`外壳/desktop_widgets/geometry.rs:5`） | 有哪些设置项，主程序照着画表单 |
| 卡片底色、玻璃、图片背景、工具条、菜单 | 点了之后做什么 |
| 布局存盘，记着每张卡是谁放的；插件没加载时显示它的名字 | 自己的数据 |

- **一张卡片到处能放。** 现在桌面和岛是两个插槽（`界面/windows/desktop-widgets/desktopWidgetSlot.ts`）。新版合成一个「组件」接入点，由卡片写明能放哪、几种大小。
- **一张卡片一个小窗，不再每块屏铺一张透明画布。** 4K 一张画布就是 33 MB，小窗一个约 4 MB，见[外壳框架](../shell-framework.md)。卡片外面没有窗口，点击自然落到桌面，不用再盯鼠标；现在是每 24、52 或 120 毫秒看一次（`外壳/desktop_widgets/runtime.rs:33`–35）。
- **小窗带来的新活**：工具条、菜单、弹层会伸出卡片，窗口要临时变大或另开一个；拖动、吸附要跨窗口算。没做过小样。
- **玻璃底**：GPUI 不能模糊窗口里的内容（[GPUI 版方案](../../history/gpui-shell-plan.md)）。壁纸是静态图，主程序先模糊好，再当图片贴。

### 2.5 主题、字体、音效、宠物算不算插件

算**数据包**：没有代码的包。和插件走同一个市场、同样的签名、同样更新和停用，只是不启动、不占插件进程。

- 现在的清单已经支持。主题、宠物、音效三类都写着「不需要代码」（`packages/plugin-manifest/src/schema.mjs:190`、206、223）。
- 但读包的代码抄了三份（`内核/theme_market.rs:119`、`内核/pets/mod.rs:255`、`内核/agent_status/sound_packs.rs:182`）。新版由 `app/market` 统一扫一次。

| 数据包 | 里面是什么 | 上限（沿用现在的） | 谁来用 |
|---|---|---|---|
| 主题 | JSON | 一个 256 KB，一包 16 个 | 主程序的外观 |
| 字体 | ttf、otf | 一个 32 MB | 主程序的 `app/kit` |
| 音效 | 音频文件加一张对照表 | 一个文件 4 MB，一包 8 套 | AI 会话这类插件挑哪一声，主程序放 |
| 宠物 | 一张图加一份说明 | 一张图 4 MB，一包 8 只 | `center-pattern` 插件 |

- 用户自己导入的主题、字体、宠物，放进「本地数据包」文件夹，和装来的走同一条读法。
- 带代码的插件也能顺带几个数据包，现在就是这样。
- 归 `app/market`，不进系统能力：它不是系统接口。插件要能问「装了哪些宠物包，变了告诉我」。

## 3. 主程序要新做的能力

全部能力见[系统能力](../system-capabilities.md)，全部组件见[界面组件](../view-components.md)。这里只列这一组逼出来的。

| 能力 | 归哪个名字 | 谁要用 |
|---|---|---|
| 活数据（见 2.1） | `media-session`、`audio`、`screen`、`sysinfo`、`timer` | 音乐、歌词、系统提示、系统监控、日常组件 |
| 别的程序的通知、程序坞角标做成事件 | `notify` | 消息 |
| 任务栏闪动 | `windows` | 消息 |
| 装了哪些程序、在不在跑、谁在最前、切过去、点托盘图标 | `apps` | 音乐、消息 |
| 焦点是不是密码框；读别的程序的界面 | `accessibility` | 系统提示、微信内容 |
| 走系统代理的加密长连接 | `net` | 邮件 |
| 收到的数据边收边解码，直接变成文件或编号 | `net`、`blob` | 邮件附件和内嵌图 |
| 耳机、蓝牙、外设电量、大写锁定、麦克风和摄像头占用变了的事件 | `device` | 设备、系统提示 |
| 往 HID 设备发一段、等一段 | `device` | 设备（罗技接收器），第三方键鼠插件 |
| 插上、拔下电源的事件 | `power` | 设备、防睡眠 |
| 显示器睡着、醒来的事件 | `power` | 系统监控 |
| 磁盘插拔和推出 | `device` | 外部存储 |
| 大文件的复制、移动，报进度、能取消 | `fs` | 外部存储、文件中转 |
| 显卡、温度、磁盘读写、按程序合并的前几名 | `sysinfo` | 系统监控 |
| 藏系统自带的音量条；用浏览器打开链接 | `shell-integration` | 系统提示；GitHub 问题 |
| 按时区算当地时间（`timer.zone`） | `timer` | 天气、自选股、日常组件 |
| 取封面主色 | `image` | 音乐、歌词 |
| 选文件、选文件夹的系统窗口 | `dialog` | 歌词、邮件附件、桌面组件的图片背景、导入主题和字体 |

- **按时区换算为什么放主程序**：现在靠浏览器自带的时区表（`官方/stock/src/market.ts:35`、`官方/weather/src/macosWidget.ts:44`、`界面/features/daily-widgets/sun.ts:20`）。没有网页以后，每个插件自带一份太浪费。
- **还原单归主程序**：藏系统音量条、藏别人的任务栏按钮、改微信的开关，都是动了别人的东西。插件停用、崩溃、主程序重启后都要自动改回去。现在两套各写各的状态文件：`native-osd-state.json`（`内核/system_levels/native_osd_state.rs:17`）和 `gate-on.json`（`外壳/wechat_reminders/gate.rs:149`）。新版登记一次，统一还原。
- **`system-control/v1` 不要了**：它有 18 个方法（`packages/plugin-services/src/services/systemControl.mjs`），音量、亮度、防睡眠、开程序混在一起。拆回各自的系统能力。

这一组离不开的界面组件，和对它们的要求：

- `timed-text`：跟着播放进度走的字，逐句、逐字高亮。没有它，歌词每秒要叫醒插件好几次。前奏没有词时要能报「现在没有词」，岛的框架好让位给待办或歌名，等于现在的 `lyricsIntro`。
- `sprite`：逐帧小图，宠物用。只按显示大小解开，看不见就停。
- `rich-html`：见 2.3。
- `form` 的颜色行：歌词高亮色、卡片背景要用。

## 4. 每个功能

### music 音乐：L，第 2 批

- **现在（Windows）**：用系统媒体会话，一条专用线程，一次最多等 3 秒（`内核/media_control/session.rs:35`）。进度最多 5 秒发一次，跳了 1.2 秒以上马上发（`cache.rs:11`、12）。
- **现在（Mac）**：没有公开接口。随包带一个 Objective-C 小框架，由系统自带的 perl 加载（`平台/macos/mediaremote.rs:8`；构建见 `scripts/macos/mediaremote-adapter.mjs`）。连坏 3 次改用 AppleScript（`内核/media_control/adapter_macos.rs:21`）。新版照带，见 [PRD「你定的」](../prd.md#你定的)。
- **进插件**：78 个播放器的名字表（`players.rs:39`）、从窗口标题拆歌名（`players.rs:519`）、选哪个播放器、拖动后 2 秒内不回跳、换歌提示。
- **留主程序**：读系统会话、发控制、采声音大小、封面。封面最大 4 MB（`session.rs:31`），只给编号；取主色也在主程序做。
- **悬停卡**：封面、歌名、当前这句歌词或歌手，加「播放/暂停」「下一首」两个按钮（`界面/features/media/plugin/runners.tsx:91`）。
- **难点**：进度和声音大小一直在变，都不能经过插件，见 2.1。

### lyrics 歌词：L，第 2 批，在 music 之后

- **现在**：本地 `.lrc`、`.ttml`，酷狗的缓存文件夹，加六个网站。缓存最多 2000 份，没找到的记 24 小时（`内核/lyrics/mod.rs:36`、38）。解密、认编码、匹配全是纯计算，几乎能原样搬进插件。
- **给法**：一首歌只交一次整份歌词，带每句、每个字的开始时间。之后全归 `timed-text`。
- **难点**：QQ 音乐的解密是自己写的按位运算（`qrc.rs`）。照代码数，每 8 字节约 5 万条指令（估）。20 KB 的歌词约 1.3 亿条、0.09 秒，没问题。80 KB 会撞上小样里的 5 亿条，160 KB 会撞上插件方案定的约 10 亿条。现在的输入上限约 1 MB（`qrc.rs:8`，2 MB 的十六进制字），降到 64 KB 就行。
- **繁转简**：现在用 Windows 的接口，Mac 没有（`lyrics/platform.rs:12`、17）。新版用 `text` 能力，两边都有。
- **来源可以再加**：接入点叫 `lyrics.source/v1`，别的插件往里登记。现在就有这个缝，叫 `lyrics.sources`（`docs/plugins/services-and-slots.md:162`）。
- **当前这句歌词**：放收起条，也能放岛下浮条。
- **任务栏歌词**：找空位的代码归 `app/shell`（`外壳/taskbar_host/`，1,013 行，每 500 毫秒看一次，`dock.rs:22`），岛贴任务栏也用它。插件只给内容。

### messages 消息：L，第 2 批

- **现在**：QQ、微信、8 款聊天软件、应用通知各有一套状态机，靠「谁认领」避免重复（`内核/toast_notifications/router.rs:155`）。每个来源留 20 条，只在内存里（`内核/qq_notifications/history.rs:5`）。
- **拆法**：一个插件、一张来源表、一套状态机。应用通知就是「表里没有、用户勾选的程序」，不再需要认领。
- **难点一**：监听要常驻的隐藏窗口和固定线程，插件里做不了，全在主程序，见 2.2。
- **悬停卡**：几条未读、最近一条是什么，邮件也算在里面（`界面/features/messages/plugin/islandMessages.ts`）。
- **难点二**：浮屿启动、来源刚打开时已经在的通知只当基准，不能当新消息弹。插件更新、崩溃重来也要守住这条，所以「看到哪一条了」要存下来。
- **修 QQ 通道**：缺发送者登记时跑一段 PowerShell，最多 30 秒（`外壳/qq_notifications/listener.rs:28`、208）。规则留在插件里，用 `process` 跑。
- **锁屏**：锁着时按设置藏内容（`内核/messages/background.rs:227`），`power` 给锁屏事件，`notify` 说系统让不让显示内容。
- **排法**：现在六种（`界面/features/messages/feed/messageLayout.ts:1`），先做「三栏」（现在的默认）和「统一收件箱」。

### wechat-content 微信联系人和内容：M，第 4 批，默认不装

- **现在**：微信默认不公开界面内容。打开这个开关后，浮屿在约 200 MB 的 `Weixin.dll` 里找一个字节，把运行中微信的它从 0 改成 1，再读会话列表（`docs/features/wechat-reminders.md`「微信公开界面时显示联系人和摘要」；`外壳/wechat_reminders/gate.rs:265`、292；`平台/win32/uia_list.rs:119`）。文档写明腾讯可能视为异常。现在默认关，只有 Windows 有。
- **为什么单独拆**：要不要冒这个险由用户自己选，不该让整个消息插件一起背。做不做见 [PRD「你定的」](../prd.md#你定的)。
- **难点**：200 MB 的文件装不进 64 MB 的插件内存，找字节要在主程序里做。改了别人的内存，插件崩了也要能改回来，靠还原单。
- **有三样能力到第 4 批再加**：读写别的进程的内存、在大文件里找一串字节、藏别的程序的任务栏按钮。名字没有业务词，也必须是原生代码，但目前只有它一家用，过不了「别的插件也用得上」这一问，所以不预先放进系统能力。读会话列表用现成的 `accessibility`。
- **没有它的时候**：微信只提示「有新消息」，和现在的默认一样。

### mail 邮件：L，第 3 批，在 messages 之后

- **现在**：最多 5 个邮箱（`内核/messages/engine.rs:24`），一个邮箱一条线程，用堵着等的 `imap` 库。支持推送时每 60 秒核对一次，不支持就 5 秒看一次（`内核/mail/service.rs:20`、22）。发信走代理时另写了一套连接（`mail/smtp_proxy.rs:16`）。
- **难点一**：插件从不等待，堵着等的库用不了。主程序给加密长连接，插件自己写 IMAP 和 SMTP 的对话；现在用的解析库 `imap-proto` 是纯计算，可以接着用。收信和发信共用一套连接，顺便去掉那份重复。
- **难点二**：正文最大 512 KB，内嵌图合计 1.5 MB（`mail/content.rs:14`、22），附件最大 25 MB（`mail/attachments.rs:18`）。都由主程序边收边解码，直接变成编号或文件，不经过插件。
- **正文**：见 2.3。
- **和消息的关系**：邮件有自己的页，同时把新邮件和验证码交给 `messages/v1`，消息页里照样合成一条线。没装消息插件也能用；排在它后面，只因为要先定好两边怎么交接。

### devices 设备和电量：M，第 3 批

- **现在**：一个后台，四种节奏：输出设备 1 秒，电源 2 秒，外设 15 秒，电量 60 秒，省电时放慢（`内核/device_events/mod.rs:40`–43）。蓝牙读电量每步最多 3 秒、一轮 10 秒（`平台/win32/ble_battery.rs:17`、18）。Mac 靠跑 `system_profiler`（`平台/macos/bluetooth.rs:75`）。
- **难点**：罗技接收器有 11 种，每问一句最多等 250 毫秒（`平台/logitech/mod.rs:18`、20）。主程序只给通用的「往 HID 设备发一段、等一段」，问答规则进插件。Mac 上要在主线程初始化，由主程序管。
- **进插件**：低电量只提醒一次、回升一点再重新算（`界面/features/peripheral-battery/lowBatteryMonitor.ts`），电量列表，笔记本电池页和曲线。
- **不归它**：防睡眠是单独的插件 `keep-awake`，自己订 `power` 的事件。

### system-indicators 系统提示：M，第 1 批试点

- **为什么放第一批**：小，又正好用上「事件、活数据、横幅、收起条」四样，能早早试出 2.1 的办法行不行。
- **现在**：音量和亮度见 2.1；大写锁定 150 毫秒看一次（`内核/caps_lock/mod.rs:10`）；摄像头和麦克风在 Windows 上盯注册表、60 秒复查（`外壳/device_use/mod.rs:15`、43），在 Mac 上 2 秒看一次（`macos.rs:31`）。
- **留主程序**：上面这些监听；藏系统音量条（`平台/win32/native_osd.rs:13`、253）；问焦点是不是密码框（`外壳/caps_lock/mod.rs:49`，只有 Windows）。
- **进插件**：弹多久、哪几种情况不弹、角标怎么画、密码框里开着大写时提醒。
- **设置**：M1、M2 还没有设置窗口，外壳在岛上画一页「插件设置」，每个开着的插件一节，见[外壳框架](../shell-framework.md#五设置窗口)。用的是同一份声明，M3 搬进设置窗口后插件不用改。
- **难点**：系统音量条要在它弹出来的那一刻藏掉，得在主程序里做；关开关、关插件、退出、崩溃后都要恢复，用还原单。

### system-monitor 系统监控：M，第 3 批

- **现在**：官方插件在 Windows 上起一个 PowerShell 助手和 nvidia-smi（`官方/system-monitor/src/host/win/helper.ts:5`、`source.ts:26`）。页面 1 秒一次，显卡 2 秒，程序表 3 秒一份、只要前 10（`protocol.ts:142`–152）。内置组件另有一套，2 秒一次（`界面/features/system-widgets/statsStore.ts:15`）。
- **留主程序**：全部读数，一个外部程序都不起。
- **难点**：几百个进程的表每 3 秒一份，整份送进插件再排序太浪费。按程序合并、排序在主程序做，只交前几名。
- **进插件**：曲线、单位、几路显卡读数挑哪个、收起条放哪几项、页面开着才取数（主程序会说哪一块看得见、看不见）。
- **屏幕黑了就停**：电脑没睡、只是显示器睡着，也不取数（[行为清单](../capture-ai-media.md)「十一、系统状态」，`8931c18ce`）。靠 `power` 的事件。

### daily-widgets 日常组件：M，第 3 批

- **现在**：11 张卡，全是界面代码，2,521 行。数据只在网页存储 `fuyu-daily-widgets` 里，按天的记录留 70 天（`界面/features/daily-widgets/storage.ts:4`、5）。
- **拆法**：重复的 4 张并走，剩 7 张留在这里。行数都算在这里，没有重复算。

| 卡 | 去哪 |
|---|---|
| 番茄钟、专注统计（连规则 256 行） | `timer` |
| 倒数日（449 行） | `countdown` |
| 世界时钟（183 行） | `world-clock` |
| 今天、喝水、习惯、连续打卡、便签、日出日落、今年过了多少 | 留在 `daily-widgets` |

- **相近的先不并**：喝水和健康提醒、日出日落和世界时钟各记各的，等这几个插件都有了再看。
- **难点**：「今天」每秒刷新一次（`TodayWidget.tsx:18`），改用 `time-text`，主程序自己走。
- **搬家的坑**：[数据清单](../data-and-contracts.md)把它列为「只有这里有、删了就丢」的内容。旧版的文件一个字不改，由主程序的 `app/migrate` 去读旧版的网页存储，再把番茄钟、倒数日、城市这几样分给上面三个插件。

### center-pattern 中心图案和宠物：S，第 4 批

- **现在**：心情按先后挑一个：等你 100、在跑 90、压缩 85、失败 82、可能停了 78、完成 75、计时 60、音乐 45，别的插件最高 40（`界面/features/center-pattern/moodBus.ts:20`–32）。这套规则原样进插件。
- **难点**：宠物图宽可到 3072，9 行或 11 行（`内核/pets/sheet.rs:2`、6），整张解开约 46 MB，显示却只有 16–30 像素高。`sprite` 按显示大小解，换帧由主程序做，看不见就停。
- **拆法**：眼睛、小鸟、光球、小猫、水母五个图案都改成随包的精灵图，和宠物同一条路，放大会糊（[PRD「变差或没有的」](../prd.md#变差或没有的)）。水母是浮屿的标志，AI 会话、引导页也用，图放主程序的 `app/assets`。
- `~/.codex/pets/` 里的宠物继续认。

### weather 天气：L，第 3 批

- **现在**：5 个来源、9 个域名（来源见 `官方/weather/src/config.ts:5`）。默认 30 分钟刷新，能调；开了下雨或极端天气提醒就最多隔 30 分钟（`host.ts:110`）。沙箱里没有难点。
- **要主程序帮忙的**：当地时间换算（`macosWidget.ts:44`、`providerMetNo.ts:69`）。
- **先不接的**：手机卡片走 `mobile/v1`，等手机插件有了再接。

### stock 自选股：M，第 4 批

- **现在**：东方财富和腾讯两家，4 个域名。最快 15 秒一次，最多 20 只（`官方/stock/src/model.ts:62`、65）。走势压到 64 个点（`sources.ts:9`）。休市自动睡。沙箱里没有难点。
- **要主程序帮忙的**：按交易所时区判断开市休市（`market.ts:35`）；每行一条走势小图用 `chart` 画。
- **排法**：现在五种（`官方/stock/src/model.ts:4`），先做「左图右表」（现在的默认）和「终端表格」。
- **服务照留**：自选和报价两个方法别的插件能读，不改。

### external-storage 外部存储：M，第 4 批

- **现在**：Windows 上常驻一个 PowerShell，只为听磁盘插拔（`官方/external-storage/src/watcher.ts:67`），实测占 65–70 MB（提交内存，见 `docs/tasks/0-archive/E/E113.11.15.md`）。列盘、推出也起 PowerShell 或 `diskutil`（`drives.ts:20`、266、272）。
- **难点**：一次可能复制几十 GB，字节不能经过插件。现在是整个文件夹递归复制（`ops.ts:166`）。新版插件只交任务、收进度，能取消。
- **留主程序**：插拔事件、推出、复制和移动。
- **进插件**：哪些盘算外部存储、浏览文件、重名怎么办、出错时怎么说。
- **必须保住（1.0.6 起）**：
  - 「在不在这块盘里」按真实位置判断：上级文件夹解开链接后要在盘的根目录里，并且是同一个卷。盘上的链接指到盘外时，不能经过它重命名、剪切、粘贴、删除。链接本身可以改名、移动、删除，删的只是链接；删文件夹时碰到里面挂着别的卷就不删。
  - 跨盘剪切：复制前先列出清单，复制完逐个核对大小、写进磁盘，原文件的大小和修改时间也没变，才删原文件。清单外的、变过的、没核对上的都留在原处，提示写明还剩几项；原盘中途被拔掉也不能算完成。复制过去的文件保留修改日期。
  - 换盘：剪切、复制和「确认删除」都记着是哪块盘（序列号或卷 UUID，不是盘符）。换了盘就作废；重命名、删除、粘贴动手前再核对一次，不是同一块就什么都不动，说明原因并重新读盘。

### github-issues GitHub 问题：S，第 1 批试点

- **为什么放第一批**：只要联网、列表、设置三样，最适合检验「写一个普通插件要多久」。
- **现在**：匿名访问，每小时最多 50 次（`官方/github-issues/src/host.ts:32`），没变就不重取（`github.ts:137`），最多 20 个仓库。原样搬，沙箱里没有难点。
- **打开页面时刷新**（默认开）：靠主程序告诉插件「这一块看得见了」。
- **设置**：和系统提示一样，先画在岛上那页「插件设置」里。
- **还没有行为清单**，它是第一批试点，M0 里最先补。

### 桌面组件画布：归 `app/shell`，L，第 3 批

- 分界见 2.4。它包含三块旧东西：窗口、玻璃和卡片边框；一张布局表（哪张卡在哪、多大、锁没锁、是谁放的，1,196 行）；壁纸。
- 默认是关的（`界面/features/desktop-widgets/model.ts:104`），所以排在第 3 批。
- 官方插件 `base-desktop-widgets`（2,695 行）是内置那套的第二份拷贝，不再要。「换一种布局」改成画布自己的选项。
- 壁纸只服务玻璃底：缩到最长 960 px（`内核/wallpaper/thumbnail.rs:12`），换壁纸后等 500 毫秒再读（`平台/win32/wallpaper.rs:77`）。Mac 现在读不到壁纸，玻璃退成普通底色，照旧。
- 插件卸了，它的卡片留一块占位，装回来还在原处。

### 主题：归 `app/market`，S，第 3 批

- **现在**：单独一份 `themes.json`，最大 512 KB、500 个，三个地址轮着试（`内核/theme_market.rs:13`–20）。和插件市场是两套下载、两套缓存。
- **拆法**：主题改成数据包，放进同一个市场的「主题」一栏。导入导出单个主题文件归外观设置，格式照旧，别人分享的旧文件还能用。
- **手机换水母样子**：手机要跟着电脑换，现在读的是主题市场给的 `appearance/v1`（`界面/features/theme-market/host/appearance.mjs`）。新版由主程序的外观开只读服务 `app-look/v1`。

### 字体：导入和名单归 `app/market`，加载归 `app/kit`，S，第 3 批

- **现在**：认 ttf、otf、woff、woff2，最大 32 MB（`内核/custom_fonts/mod.rs:16`、17）；另列出系统字体（`system.rs:61`）。
- **拆法**：字体文件是数据包。`app/market` 管导入、列出装了哪些；`app/kit` 只管从文件加载。woff 和 woff2 是网页用的压缩格式，GPUI 能不能直接吃没核实；不能就在导入时转成 ttf。

### 并给别的插件的

- **快捷启动 → `launcher`**：一张卡片，默认四个（终端、文件、计算器、设置），最多 16 个（`界面/features/system-widgets/launcherItems.ts:1`、2）。它要的「列程序、取图标、打开」正是 `apps`；官方启动器现在自己又扫一遍开始菜单（`官方/launcher/src/scanner.ts:41`），并过来只扫一次。名单只在网页存储 `fuyu-quick-launch` 里，和日常组件是同一个坑。
- **收起条时钟 → `world-clock`**：265 行，只管 12 或 24 小时、显不显示秒和日期、点了去哪。世界时钟已经能往收起条放东西（`官方/world-clock/src/island.tsx:150`），多一种「本地时间」就够。显示秒时用 `time-text`，插件只给格式。

### 聚焦布局：不做

- **现在**：官方 `settings-spotlight`，1,610 行全是界面，靠一个实验插槽重排整个设置窗口，没上架。
- **为什么不做**：插件只能画自己那一块，界面树重排不了整个窗口。真有人要，就做成设置窗口自带的第二种排法，不开放给插件。

## 5. 不带过去的旧行为

| 功能 | 不带什么 | 换成什么、为什么 |
|---|---|---|
| 音乐 | 500 毫秒问一次声音大小 | 活数据 |
| 音乐 | 封面转成一长串文字再传 | 编号 |
| 音乐 | `now-playing` 自己的轮询和名字表（`官方/now-playing/src/model.ts:48`、158） | 和内核重复 |
| 歌词 | 一键装 InfLink：往网易云的第三方插件文件夹里放最大 32 MB 的包（`外壳/lyrics/inflink.rs:20`、55） | 一段说明加链接 |
| 消息 | 微信那条每 50 毫秒醒一次的线程（`外壳/wechat_reminders/monitor.rs:258`） | 等事件 |
| 消息 | 两份验证码规则（`内核/messages/otp.rs` 719 行，`界面/features/messages/otp.ts` 153 行） | 留一份 |
| 消息 | 六种排法里的四种 | 先做「三栏」和「统一收件箱」，看有没有人要别的 |
| 自选股 | 五种排法里的三种 | 先做「左图右表」和「终端表格」 |
| 设备 | 后台自己发的 `batteryLow` 事件 | 界面从来不理它（`界面/features/device-events/useDeviceAlert.ts:15`） |
| 设备 | 后台顺手告诉防睡眠「现在用电池」（`内核/device_events/mod.rs:357`） | 防睡眠自己订 `power` |
| 系统监控 | 「释放内存」（`平台/win32/memory_trim.rs:14`） | 只是把内存从那个程序名下挪走，一用又得读回来 |
| 系统监控、外部存储 | 所有 PowerShell、nvidia-smi、`diskutil` | 主程序直接问系统 |
| 中心图案 | 眼睛每 16 毫秒盯一次鼠标（`PatternEyes.tsx:9`） | 要跟鼠标，由 `sprite` 自己错位，不叫醒插件 |
| 天气 | Mac 系统小组件 | 原型，整个不做 |
| 桌面组件 | 图片授权用的名单和密钥文件（`外壳/desktop_widgets/media.rs:21`、22） | 不设权限 |
| 桌面组件 | 盖住 30 秒让网页休眠（`runtime.rs:38`） | 没有网页了 |
| 主题 | 岛窗口把当前外观报给后台（`界面/features/theme-market/host/appearance.mjs:100`） | 新版外观本来就在主程序 |
| 字体 | 导入时把整个文件变成一串数字传给后台（`界面/windows/settings/sections/FontSettingsSection.tsx:106`） | 只传文件路径 |

**行为清单里要划掉或改写的**，验收时照这里算：

| 哪一条 | 怎么办 |
|---|---|
| [媒体清单](../capture-ai-media.md)「十二、桌面组件」第 26 条：插件替用户加卡片要先问（7ba672418、921f5aafe） | 划掉，不设权限。「只管自己的卡、一个插件最多 8 张」留着 |
| 同一节第 1、2 条说的是画布 | 改写成小窗：点卡片外面落到桌面；Mac 上小窗要高过访达的图标层 |
| [消息清单](../agents-and-messages.md)「应用通知」：「打开」只能打开最近发过通知或已勾选的应用（b3b1501cc） | 划掉。谁都能用 `apps` 打开程序 |
| 同一份「消息：消息页、横幅与未读」：关掉消息，插件通知都停；岛上的插件活动跟「消息」开关走（e4abca6ae、26aed7b1a） | 改写成：跟岛自己的设置走，和装没装消息插件无关 |

**还没有行为清单的**：GitHub 问题、天气、自选股、外部存储。开工前先照旧插件的 README 和代码各补一份，GitHub 问题在 M0 里最先补。

## 6. 没核实的

- 歌词解密的指令数是照代码估的，没在沙箱里跑。
- 整份时区表有多大、GPUI 吃不吃 woff、组件库的 HTML 够不够用，都没试。
- 新版能不能直接读出旧版的网页存储（Windows 是 LevelDB，Mac 是 SQLite），[M0 要试](../../history/rust-rewrite-m0-spikes.md)。这决定习惯、便签、倒数日、快捷启动名单搬不搬得过来。
- 桌面组件一张卡一个小窗，压在桌面层以后占多少内存、Win+D 之后还在不在，没做过小样。
- 罗技接收器的电量没有拿真设备测过，开发机上没有接收器（`docs/tasks/0-archive/C/C88.md:26`）。
- 微信那个字节在更新后会不会找不到，只能到时再看。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| 音乐<br>`music` | 2 | capture-ai-media.md「九、音乐和歌词」 | `media-session`、`audio`、`apps`、`windows`、`image`、`timer` | `media/v1` | `lyrics/v1` | `island.page`、`trail`、`island.hover`、`widget`、`settings`、`command`、`banner`、`tray` | `text`、`image`、`icon`、`button`、`slider`、`progress`、`waveform`、`list`、`popover`、`toggle`、`select`、`form` |
| 歌词<br>`lyrics` | 2 | capture-ai-media.md「九、音乐和歌词」 | `net`、`fs`、`secrets`、`media-session`、`text`、`image`、`dialog`、`timer` | `lyrics/v1`、`lyrics.source/v1` | `media/v1` | `trail`、`island.line`、`widget`、`settings`、`window` | `timed-text`、`text`、`image`、`icon`、`button`、`list`、`input`、`slider`、`toggle`、`select`、`form` |
| 消息<br>`messages` | 2 | agents-and-messages.md「消息：消息页、横幅与未读」「消息来源：QQ、微信、其他聊天软件」「应用通知」 | `notify`、`windows`、`apps`、`clipboard`、`timer`、`power`、`process` | `messages/v1` | — | `island.page`、`island.header`、`trail`、`island.hover`、`widget`、`settings`、`banner` | `list`、`text`、`image`、`icon`、`button`、`tabs`、`context-menu`、`select`、`toggle`、`form` |
| 微信联系人和内容<br>`wechat-content` | 4 | agents-and-messages.md「消息来源：QQ、微信、其他聊天软件」 | `accessibility`、`windows`、`process`、`scan`、`timer` | — | `messages/v1` | `settings` | `toggle`、`input`、`list`、`text`、`form` |
| 邮件<br>`mail` | 3 | agents-and-messages.md「邮件」 | `net`、`blob`、`secrets`、`fs`、`timer`、`clipboard`、`shell-integration`、`dialog` | `mail/v1` | `messages/v1` | `island.page`、`settings`、`banner`、`onboarding.step` | `list`、`rich-html`、`text`、`image`、`button`、`form`、`input`、`textarea`、`tabs`、`progress`、`toggle` |
| 设备和电量<br>`devices` | 3 | capture-ai-media.md「十、设备和电量」；笔记本电池在 capture-ai-media.md「十一、系统状态」 | `device`、`audio`、`power`、`sysinfo`、`timer` | — | — | `trail`、`widget`、`settings`、`banner` | `list`、`metric`、`progress`、`chart`、`icon`、`text`、`toggle`、`slider`、`form` |
| 系统提示<br>`system-indicators` | 1 | capture-ai-media.md「十一、系统状态」；摄像头和麦克风在 capture-ai-media.md「十、设备和电量」 | `audio`、`screen`、`device`、`accessibility`、`shell-integration`、`timer` | — | — | `trail`、`widget`、`settings`、`banner` | `stack`、`text`、`icon`、`badge`、`button`、`toggle`、`select`、`slider`、`progress`、`form` |
| 系统监控<br>`system-monitor` | 3 | capture-ai-media.md「十一、系统状态」 | `sysinfo`、`power`、`image`、`timer` | `system-monitor/v1` | — | `island.page`、`trail`、`widget`、`settings` | `metric`、`chart`、`table`、`progress`、`text`、`icon`、`button`、`toggle`、`select`、`form` |
| 日常组件<br>`daily-widgets` | 3 | capture-ai-media.md「十二、桌面组件」 | `timer` | — | — | `widget` | `time-text`、`text`、`button`、`list`、`form`、`input`、`textarea`、`progress`、`chart`、`canvas` |
| 中心图案和宠物<br>`center-pattern` | 4 | capture-ai-media.md「十三、宠物」 | `image`、`timer` | `mood/v1` | `agents/v1`、`timers/v1`、`media/v1` | `island.center`、`settings` | `sprite`、`grid`、`slider`、`select`、`form` |
| 天气<br>`weather` | 3 | — | `net`、`timer` | `weather/v1` | `mobile/v1` | `island.page`、`trail`、`widget`、`settings`、`banner`、`command` | `text`、`icon`、`metric`、`chart`、`list`、`input`、`button`、`select`、`toggle`、`form` |
| 自选股<br>`stock` | 4 | — | `net`、`timer` | `stock/v1` | — | `island.page`、`trail`、`widget`、`settings`、`command` | `list`、`chart`、`metric`、`text`、`input`、`button`、`select`、`toggle`、`stack`、`table`、`form` |
| 外部存储<br>`external-storage` | 4 | — | `device`、`fs`、`shell-integration`、`timer` | — | `file-shelf/v1` | `island.page`、`trail`、`settings`、`banner`、`command` | `list`、`icon`、`text`、`progress`、`button`、`input`、`context-menu`、`toggle`、`form` |
| GitHub 问题<br>`github-issues` | 1 | — | `net`、`shell-integration`、`timer` | — | — | `island.page`、`trail`、`settings`、`banner`、`command` | `stack`、`list`、`text`、`time-text`、`icon`、`badge`、`input`、`button`、`toggle`、`choice`、`select`、`form`、`empty` |
| 桌面组件画布<br>`desktop-widgets` | 3 | capture-ai-media.md「十二、桌面组件」 | `image`、`appearance`、`screen`、`windows`、`dialog` | `widgets/v1` | — | `widget`、`settings` | `grid`、`context-menu`、`popover`、`slider`、`select`、`form` |
| 主题<br>`theme-market` | 3 | shell.md「3. 外观主题」 | `appearance`、`dialog` | — | — | `settings` | `grid`、`image`、`text`、`button`、`input`、`tabs`、`form` |
| 字体<br>`custom-fonts` | 3 | shell.md「3. 外观主题」 | `appearance`、`dialog` | — | — | `settings` | `list`、`button`、`slider`、`select`、`form` |
