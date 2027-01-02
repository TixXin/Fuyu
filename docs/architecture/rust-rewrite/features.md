---
status: accepted
last_reviewed: 2026-12-30
---

# 功能拆分表：旧版的每个功能去了哪

> 状态：2026-12-23 已点头，是 [PRD](prd.md) 的细节。对着 2026-12-23 的 `main` 逐个功能拆的，只读代码，没有编译。每个功能的依据、难点和「不带过去的旧行为」，点插件名看细稿。

## 一眼看懂

- **插件 77 个**：下面四批共 64 行，其中「其余 17 家代理和 Orca」一行拆成 14 个。
- **主程序**：60 块活，没有一块是具体功能。**不带过去**：11 样。
- 旧代码约 70 万行（不算测试和文案）。表里能数到具体条目上的有 65.2 万行，其余是共用的组件、系统接口和窗口框架，都归主程序。
- 查过有没有漏：33 个内置功能（另有内核和更新两项）、28 个官方插件、13 个窗口、62 个登记命令的模块、功能平台表的 132 行，都有去处。

「大小」是重写的工作量：小几百行，中一两千行，大三千到八千行，特大更多。「旧代码」是现在的行数，不等于新版要写的行数。

| 批 | 几个 | 什么时候 |
|---|---:|---|
| 1 试点 | 8 | [里程碑](prd.md#分几步你什么时候能用上) M1、M2 |
| 2 天天用的 | 16 | M3 |
| 3 常用的 | 21 | M4 |
| 4 其余的 | 32 | M4 |

## 做到哪了

2026-12-30 按 `src/fuyu/plugins/` 的文件夹数的，只看有没有代码，不代表行为清单都做完了。一共 63 个。2027-01-01 上架了 AI 会话一套 14 个，其余的见[上架计划](market-official-plugins.md)。

| 和下表不一样的 | 现在 |
|---|---|
| 剪贴板历史 `clipboard` | 文件夹叫 `clipboard-history` |
| 审批和提问 `agent-approval` | 不单独做，卡片归 AI 会话 `agents`，见 [AI 会话和子插件](agent-suite.md) |
| 其余 17 家代理和 Orca `agent-others` | 有 7 个：`agent-qoder`、`agent-opencode`、`agent-kimi`、`agent-grok`、`agent-copilot`、`agent-droid`、`agent-cursor` |
| 录屏 `recorder`、语音输入 `voice-input`、离线词典 `ecdict`、微信联系人和内容 `wechat-content`、远程电脑的会话 `agent-remote`、`cc-connect` | 还没有文件夹 |

其余的都有同名文件夹。各家代理适配、会话提醒和会话历史是 `agents` 的子插件（清单里的 `part_of`）。

## 第 1 批：试点

| 插件 | 做什么 | 旧代码 | 大小 | 难在哪 | 先要有 |
|---|---|---:|---|---|---|
| [Claude Code](features/agents.md)<br>`agent-claude` | 看 Claude Code 在忙还是等你，能接着聊 | 4,171 | 大 | 会话文件一直在长，不能每次重读末尾；改它的配置要能原样还回去 | — |
| [审批和提问](features/agents.md)<br>`agent-approval` | 代理要动手或提问时，在岛上点允许、拒绝或作答 | 10,523 | 大 | 代理会一直干等，插件崩了请求也不能丢，更不能变成放行 | Claude Code |
| [AI 会话](features/agents.md)<br>`agents` | 一张表看全所有 AI 会话，点一下就跳过去 | 32,789 | 特大 | 几十个会话同时变只能交变了的行；338 MB 的记录不能整份解析 | Claude Code |
| [会话提醒](features/agents.md)<br>`agent-notices` | 会话做完、失败、等你时弹卡片、出声 | 7,342 | 大 | 重启或换新后，不能把旧会话当成新的再提醒一遍 | AI 会话 |
| [计时](features/productivity.md)<br>`timer` | 倒计时、秒表、闹钟、番茄钟，到点一定响 | 11,386 | 大 | 插件没在也要准点响，所以提醒和铃声登记时就交给主程序 | — |
| [剪贴板历史](features/productivity.md)<br>`clipboard` | 找回复制过的东西，一按就贴回去 | 22,541 | 特大 | 一直要听、图片很大、弹窗按下就要出来，都得主程序做 | — |
| [系统提示](features/media-messages.md)<br>`system-indicators` | 调音量、按大写、用摄像头时，岛上亮一下 | 4,102 | 中 | 系统音量条要在弹出来那一刻藏掉，崩了也要能恢复 | — |
| [GitHub 问题](features/media-messages.md)<br>`github-issues` | 盯着几个仓库，有新问题就告诉你 | 2,142 | 小 | — | — |

大的几个先只做一截：

| 插件 | 第 1 批做 | 后面补 |
|---|---|---|
| 计时 | 倒计时、秒表 | 闹钟、番茄钟：第 3 批 |
| 剪贴板历史 | 历史、弹窗、贴回、收藏、岛上页 | 导入导出：第 2 批；粘贴队列、图片编辑、AI 改写：第 3 批 |
| Claude Code | 读会话、装卸钩子、翻译审批和提问的格式 | 续聊、新开会话、接管状态栏、往桌面版发消息：第 2 批 |
| 审批和提问 | 排队、出卡、提问和计划，没人答就交回 | 「到终端」、快捷键：第 2 批；代答、AI 分诊：第 3 批 |
| AI 会话 | 会话列表：排序、归档、看没看过 | 分组、第二种样子、连接页、发消息和打断：第 2 批；正文分页：第 3 批 |
| 会话提醒 | 做完、失败、等你三种提醒 | 声音包、预览、错过的补看：第 2 批 |

## 第 2 批：天天用的

| 插件 | 做什么 | 旧代码 | 大小 | 难在哪 | 先要有 |
|---|---|---:|---|---|---|
| [Codex](features/agents.md)<br>`agent-codex` | 看到 Codex 会话的状态，审批也能在岛上点 | 1,223 | 中 | 钩子命令变一个字，用户就要在 Codex 里重新信任一次 | AI 会话 |
| [终端和编辑器](features/agents.md)<br>`terminals` | 点会话就切到它那个终端标签，还能往里打字 | 5,127 | 大 | 粘贴或改标题做到一半不能停，否则字会打进别的窗口 | — |
| [AI 额度](features/agents.md)<br>`agent-usage` | 各家 AI 额度还剩多少、几点重置，快用完时提醒 | 17,768 | 特大 | Mac 上后台查额度绝不能弹钥匙串授权框 | — |
| [防睡眠](features/agents.md)<br>`keep-awake` | AI 在干活时电脑不自动睡，也能手动限时 | 1,341 | 小 | 代理、手动、手机三份要分开记，漏放一份电脑就一直不睡 | AI 会话 |
| [待办](features/productivity.md)<br>`todos` | 记要做的事，到时提醒，没做完挪到第二天 | 23,597 | 大 | 现在改一条就整份重写、整份发；要改成按条存、只传变化 | — |
| [每日笔记](features/productivity.md)<br>`notes` | 每天一篇笔记，也能另写几篇、置顶、贴图 | 2,060 | 中 | 边打字边存，不能每个字都过一遍插件 | — |
| [日历](features/productivity.md)<br>`calendar` | 看日程和农历，开会前提醒，一点就加入 | 11,117 | 大 | 一份日历最大 16 MB，要边收边拆，不能整份解析 | — |
| [搜索](features/productivity.md)<br>`search` | 一个框搜应用、文件、待办、剪贴板和命令 | 5,537 | 中 | 边打边搜几千条：拼音要先算好，来了新字马上取消 | — |
| [文件中转](features/productivity.md)<br>`file-shelf` | 文件先拖进来放着，要用时再拖出去 | 4,237 | 中 | 断线的网络盘一查就卡；Windows 上拖出去只能复制，要允许移动得自己补 | — |
| [AI 服务](features/capture-ai.md)<br>`ai-services` | 管用哪家 AI、密钥和模型，给别的功能用 | 5,312 | 大 | 带图提问一次最多 32 MB，只能给图片编号，发出去时再拼 | — |
| [快捷翻译](features/capture-ai.md)<br>`translation` | 打字翻、选中就翻、框一块屏幕也能翻 | 4,133 | 中 | 取选中文字要盯着剪贴板再原样放回，只能整段留在主程序 | AI 服务 |
| [截图](features/capture-ai.md)<br>`screenshot` | 截屏、画标注、长截图、认字、找旧截图 | 14,984 | 大 | 4K 一屏 33 MB，拖框和画标注又要跟手，全留在主程序 | — |
| [贴图](features/capture-ai.md)<br>`pins` | 把图钉在屏幕最上面，重启还在 | 2,041 | 中 | 缩放拖动一秒几十次；20 张 4K 原图要占 660 MB | 截图 |
| [音乐](features/media-messages.md)<br>`music` | 看正在放的歌，切歌、拖进度，换歌时提示 | 11,315 | 大 | 进度和声音大小一直在变，不能经过插件，要绑活数据 | — |
| [歌词](features/media-messages.md)<br>`lyrics` | 找歌词，跟着歌一句句、一字字亮起来 | 6,605 | 大 | 逐字高亮每帧都在变，要整个交给主程序的组件画 | 音乐 |
| [消息](features/media-messages.md)<br>`messages` | 把 QQ、微信等聊天软件的新消息放到岛上 | 22,433 | 大 | 监听要常驻窗口和固定线程，插件做不了，全归主程序 | — |

截图第 2 批做框选、标注、复制保存、识字、历史；长截图、图上原位翻译、贴图的旋转翻转第 3 批补。AI 额度的布局和没有会话时的画面先做默认的，其余 M4 补齐。

## 第 3 批：常用的

| 插件 | 做什么 | 旧代码 | 大小 | 难在哪 | 先要有 |
|---|---|---:|---|---|---|
| [Antigravity](features/agents.md)<br>`agent-antigravity` | 看 Antigravity 会话的状态，审批也能在岛上点 | 2,453 | 中 | 旧的审批钩子靠自带的 Node，没了会悄悄不拦，要先换掉 | AI 会话、审批和提问 |
| [SSH 主机和隧道](features/agents.md)<br>`ssh-hosts` | 一份远程电脑名单，还能把本机代理借给它们用 | 1,796 | 中 | ssh 隧道一直开着，插件换新时不能断，主程序退出时要一起停 | — |
| [远程电脑的会话](features/agents.md)<br>`agent-remote` | 远程电脑上的 AI 会话也列进来，也能在岛上审批 | 1,980 | 中 | 远程电脑上没有 fuyu 命令，带签名的本机入口要一直留着 | SSH 主机和隧道、AI 会话、审批和提问 |
| [推送到手机](features/agents.md)<br>`push` | 人不在电脑前时，把提醒推到手机 | 1,005 | 小 | — | — |
| [花费和 Token 历史](features/agents.md)<br>`agent-cost` | AI 花了多少钱和 Token，按天、模型、项目看 | 3,036 | 中 | 一周日志就有 4 GB，要主程序先挑行、抽字段 | Claude Code、AI 额度 |
| [手机远控](features/agents.md)<br>`mobile-bridge` | 手机上看会话、点审批，也能遥控这台电脑 | 18,263 | 特大 | 插件换新时手机不能掉线，加密序号不能从头数 | AI 会话、审批和提问 |
| [常用短语和网址收藏](features/productivity.md)<br>`snippets` | 存常用的话和网址，要用时一点就贴、就打开 | 1,369 | 中 | — | 剪贴板历史 |
| [动作](features/productivity.md)<br>`actions` | 把几步操作串成一个，点一下或定时跑 | 10,854 | 大 | 用户写的正则会卡死；换了引擎，旧动作的结果又不能变 | — |
| [应用启动台](features/productivity.md)<br>`launcher` | 常用的应用摆在一起，一点就打开 | 3,120 | 中 | 已装应用的列表 Rust 里没有，要主程序新写 | — |
| [文件搜索](features/productivity.md)<br>`file-search` | 按名字找电脑里的文件，看最近用过的 | 3,019 | 中 | 查到一半要能取消；没装 Everything 时用什么还没定 | — |
| [跨设备同步](features/productivity.md)<br>`sync` | 几台电脑的待办、短语、设置保持一样 | 13,245 | 大 | 口令变钥匙一次要 64 MiB 内存，大文件也不能从插件过 | 待办 |
| [备份和配置包](features/productivity.md)<br>`backup` | 手动导出导入设置，按时自动存一份 | — | 中 | 恢复时插件自己也得停，所以恢复由主程序做 | — |
| [离线词典](features/capture-ai.md)<br>`ecdict` | 不联网查英文单词，也能用中文反查 | 478 | 小 | 1 MB 词表不能整份读进内存，改成按词查的数据库 | AI 服务 |
| [快问](features/capture-ai.md)<br>`ask` | 在岛上随口问 AI，也能带着截图问 | 2,122 | 中 | 回答逐字来，不能每次重发整个画面 | AI 服务 |
| [划词](features/capture-ai.md)<br>`text-actions` | 选中文字按一下，翻译、解释、改写随你挑 | 1,422 | 中 | 必须先取到字再让岛拿焦点，反了就取不到 | AI 服务 |
| [邮件](features/media-messages.md)<br>`mail` | 收信、看信、回信，新邮件和验证码会提醒 | 4,911 | 大 | 正文和附件很大，要由主程序边收边解码，不经过插件 | 消息 |
| [设备和电量](features/media-messages.md)<br>`devices` | 耳机、键鼠插拔时提示，看电量，快没电时提醒 | 3,734 | 中 | 罗技接收器和蓝牙都要等，等待得放在主程序那边 | — |
| [系统监控](features/media-messages.md)<br>`system-monitor` | 看处理器、内存、显卡、网速和谁最占 | 6,923 | 中 | 几百个进程的表要在主程序合并好，只给前几名 | — |
| [日常组件](features/media-messages.md)<br>`daily-widgets` | 喝水、习惯、打卡、便签这些每天用的小卡片 | 2,524 | 中 | 数据只在旧版的网页存储里，要新版自己去读出来 | — |
| [天气](features/media-messages.md)<br>`weather` | 看天气和后几天预报，要下雨了提前说 | 5,872 | 大 | — | — |
| [本机接口](features/platform.md)<br>`local-api` | 让脚本和 AI 工具读写待办、发提醒 | 3,935 | 中 | 最多 32 个请求同时等人点，沙箱没有线程，要改成记编号 | 待办、每日笔记、剪贴板历史、AI 会话、审批和提问 |

## 第 4 批：其余的

| 插件 | 做什么 | 旧代码 | 大小 | 难在哪 | 先要有 |
|---|---|---:|---|---|---|
| [其余 17 家代理和 Orca](features/agents.md)<br>`agent-others` | 另外 17 家 AI 代理和 Orca 的会话也能看到 | 9,252 | 特大 | opencode 等四家的钩子是它们自己跑的 JS，连浮屿那段要改 | AI 会话 |
| [cc-connect](features/agents.md)<br>`cc-connect` | 让飞书这类聊天软件里的机器人接上你的 AI 代理 | 5,470 | 大 | 外部程序要一直看管，插件换新时照常跑，退出时一起停 | SSH 主机和隧道、推送到手机 |
| [会话历史](features/agents.md)<br>`agent-history` | 按天回看见过的 AI 会话，能搜，点了跳回去 | 1,192 | 小 | — | AI 会话 |
| [健康和休息提醒](features/productivity.md)<br>`health-reminders` | 坐久了、该喝水、该歇眼时提醒你 | 3,311 | 中 | 只数用电脑的时间，离开和回来要由主程序告诉它 | — |
| [倒数日和纪念日](features/productivity.md)<br>`countdown` | 记下重要的日子，看还有几天、过了几天 | 3,141 | 中 | — | — |
| [下班倒计时](features/productivity.md)<br>`off-work-countdown` | 看几点下班、今天赚了多少、几号发薪 | 2,156 | 中 | — | 日历 |
| [浏览器书签](features/productivity.md)<br>`bookmarks` | 搜浏览器里收藏的网页，直接打开 | 350 | 小 | — | 搜索 |
| [计算器](features/productivity.md)<br>`calculator` | 算式、单位、汇率、房贷、个税都能算 | 4,620 | 大 | — | — |
| [世界时钟](features/productivity.md)<br>`world-clock` | 看各地现在几点，收起条上也能放时钟 | 2,447 | 中 | — | — |
| [录屏](features/capture-ai.md)<br>`recorder` | 框一块录成视频或动图，还能剪头尾 | 3,800 | 中 | 4K 60 帧一秒 2 GB 画面；插件崩了录像也要收好尾 | — |
| [语音输入](features/capture-ai.md)<br>`voice-input` | 按一下说话，在本机变成文字 | 2,526 | 中 | 识别库是 C++，模型约 230 MB，只能放助手进程 | 待办、每日笔记 |
| [截图图床](features/capture-ai.md)<br>`image-host` | 把截图传到自己的云存储，复制链接 | 1,276 | 小 | 整张图不能进插件，校验和上传都直接用文件 | 截图 |
| [提词器](features/capture-ai.md)<br>`teleprompter` | 讲稿自己往上滚，照着念 | 3,155 | 中 | 每一帧都要挪一点，得由主程序滚 | — |
| [窗口分屏](features/capture-ai.md)<br>`window-snap` | 一键把窗口摆到半屏、四角或另一块屏 | 283 | 小 | — | — |
| [微信联系人和内容](features/media-messages.md)<br>`wechat-content` | 微信提醒里显示是谁发的、说了什么 | 1,710 | 中 | 改了微信的内存，插件中途崩了也要能改回来 | 消息 |
| [中心图案和宠物](features/media-messages.md)<br>`center-pattern` | 岛中间放个会动的图案或宠物，跟着状态变 | 1,947 | 小 | 整张图解开约 46 MB，要按显示大小解，换帧归主程序 | — |
| [自选股](features/media-messages.md)<br>`stock` | 看自选股票的价格和走势 | 5,217 | 中 | — | — |
| [外部存储](features/media-messages.md)<br>`external-storage` | 插上 U 盘就提示，能浏览、复制、推出 | 3,388 | 中 | 一次可能复制几十 GB，字节不能经过插件 | — |
| [关于](features/platform.md)<br>`about` | 看贡献者名单，扫码进交流群 | 6,014 | 小 | — | — |

**2026-12-30 起代理相关的收成一个主插件。** 「AI 会话」`agents` 是主插件，会话提醒、会话历史和各家代理适配是它的子插件，设置和市场里只占一行；审批卡并进主插件，不再有单独的 `agent-approval`。设计见 [AI 会话和子插件](agent-suite.md)。

「其余 17 家代理和 Orca」拆成 14 个小插件：Qoder、CodeBuddy、Qwen Code `agent-qoder`；opencode、MiMo Code `agent-opencode`；TRAE、TRAE CN `agent-trae`；WorkBuddy `agent-workbuddy`；DeepSeek Harness `agent-dsh`；ZCode `agent-zcode`；Kimi Code `agent-kimi`；Grok CLI `agent-grok`；Copilot CLI `agent-copilot`；Droid `agent-droid`；pi `agent-pi`；Cursor `agent-cursor`；Hermes `agent-hermes`；Orca 会话 `agent-orca`。

## 主程序要做的

| 名字 | 归哪一块 | 管什么 | 旧代码 | 大小 | 批 | 难在哪 |
|---|---|---|---:|---|---|---|
| [插件内核](features/platform.md) | 内核 | 管插件的开关、互相调用、由谁来干 | 11,337 | 大 | 1 | 名单文件坏了要用上次记住的，不能当空，不然所有功能都没了 |
| [插件的设置和小存储](features/platform.md) | 内核 | 替插件存设置，并画出设置表单 | 3,055 | 中 | 1 | 文件坏了或读不出时不能当空，不然会盖掉用户的设置 |
| [主程序自己的设置](features/platform.md) | 内核 | 存岛、外观、更新、语言的设置 | 4,801 | 中 | 1 | 文件坏了或读不出时不能当空，不然会盖掉设置 |
| [命令、快捷键、命令视图、按类型找命令](features/platform.md) | 内核 | 快捷键、托盘、搜索都从这里叫插件干活 | 5,800 | 大 | 1 | 按下快捷键要先把岛弹开，不能等插件 |
| [家目录、换位置、锁、文件权限](features/platform.md) | 内核 | 定数据放在哪，能换地方 | 1,601 | 中 | 1 | 命令行和主程序找家目录的顺序不一样，要统一 |
| [日志、崩溃记录、插件动过什么、复制诊断信息](features/platform.md) | 内核 | 记日志和崩溃，方便你发给我们 | 2,973 | 中 | 1 | 复制出去之前要去掉用户名、路径和密钥 |
| [开发版身份、热重载、开发日志、岛屿实验台](features/platform.md) | 内核 | 开发版和正式版能同时开，插件改了就生效 | 4,119 | 中 | 1 | 两个版本同时开，不能抢快捷键，不能写同一份数据 |
| [插件进程](features/platform.md) | 插件进程 | 让插件在单独的进程里跑，出错不连累岛 | 1,463 | 大 | 1 | 引擎一崩，同一个进程里的插件一起消失，要能马上接回来 |
| [系统能力的入口](features/platform.md) | 系统能力 | 截图、键鼠、识字这些活，插件按名字叫 | 6,686 | 特大 | 1 | 截图太大、鼠标太频繁，只能给编号、只报进出 |
| [密钥](features/platform.md) | 系统能力 | 把密码和密钥存进系统钥匙串 | 401 | 小 | 1 | Windows 一条放不下长密钥，要分段，旧的两种写法都要认 |
| [联网](features/platform.md) | 系统能力 | 联网自动走你设的代理和证书 | 4,845 | 大 | 1 | 连接归主程序拿着，大文件直接落盘，正文不整个进插件 |
| [开机自启](features/platform.md) | 系统能力 | 开机自动打开浮屿 | 304 | 小 | 2 | 用户在任务管理器里关掉的，不能偷偷改回来 |
| [系统右键、打开方式、拖文件进岛](features/platform.md) | 系统能力 | 让系统右键和打开方式里有浮屿 | 1,865 | 中 | 3 | 系统一个文件起一个进程，要等一小会儿并成一批 |
| [指纹、面容验证](features/platform.md) | 系统能力 | 用指纹、面容确认是你本人 | 472 | 小 | 4 | 旧版只有 Mac 有，Windows 照旧没有 |
| [界面组件](layout.md) | 组件和外观 | 按钮、列表、输入框这些界面零件 | — | 特大 | 1 | 图上画标注和长列表最难 |
| [把界面树画出来](layout.md) | 界面渲染 | 把插件交来的界面画到岛上 | — | 大 | 1 | 从没试过，过不了就要改界面树的样子 |
| [岛面仲裁](features/platform.md) | 外壳 | 几个插件抢岛时，定谁上、放多久 | 11,520 | 大 | 1 | 进度和倒计时一直在变，要主程序自己画，不能每次叫醒插件 |
| [启动、单实例、深链、双击文件、命令行参数](features/platform.md) | 外壳 | 管启动、只开一份，接住链接和双击的文件 | 2,335 | 中 | 1 | 恢复备份要赶在任何人读数据之前 |
| [岛的窗口和穿透](shell-framework.md) | 外壳 | 屏幕边上那条小岛，旁边点得穿 | 10,524 | 大 | 1 | 不激活、按形状穿透 GPUI 都没有，要自己写 |
| [收起条](shell-framework.md) | 外壳 | 收起时那一条，放不下就收进「+N」 | 3,643 | 大 | 1 | 量宽度不能来回变，不然岛会崩；真刘海要分两翼 |
| [展开和分页](shell-framework.md) | 外壳 | 展开成面板，一页一页地翻 | 3,631 | 中 | 1 | 滚轮、触控板、快捷键切页的先后要一致 |
| [动画](shell-framework.md) | 外壳 | 开合、悬停、换页时怎么动 | 727 | 小 | 1 | GPUI 不能缩放内容，默认的放大改成淡入 |
| [贴边隐藏](shell-framework.md) | 外壳 | 缩到屏幕边上，碰一下再滑出来 | 2,298 | 中 | 1 | 两块屏上下叠着时，不能伸进另一块屏 |
| [多屏和位置](shell-framework.md) | 外壳 | 岛放在哪块屏、哪条边，都记得住 | 2,029 | 中 | 1 | 几块缩放不同的屏；测试机先用一块实体屏加虚拟屏试 |
| [全屏避让](shell-framework.md) | 外壳 | 看视频、打游戏时自己让开 | 1,339 | 中 | 1 | 全屏和最大化很像，认错就会挡住或消失 |
| [悬停、拖拽、拖边改大小](shell-framework.md) | 外壳 | 鼠标停上去展开，按住能拖走 | 5,038 | 大 | 1 | 进出、停留、拖动要分得清，不能乱弹 |
| [键盘焦点和输入法](shell-framework.md) | 外壳 | 不抢键盘，要打字时才拿，用完还 | 1,188 | 中 | 1 | Mac 上不激活就打中文，要人摸过才算数，记进 [Mac 清单](mac-queue.md) |
| [弹窗底座](shell-framework.md) | 外壳 | 按快捷键弹出的小窗，用完就关 | — | 中 | 1 | 搜索框要能打中文，又不能抢走焦点 |
| [选区窗](shell-framework.md) | 外壳 | 框住屏幕上的一块，截图识字都用 | — | 大 | 1 | 多块屏缩放不同，还要跟手、不闪 |
| [多语言](shell-framework.md) | 外壳 | 中文和英文，换了不用重启 | 398 | 小 | 1 | 错误的代号发布后不能改意思 |
| [首页组件面板](shell-framework.md) | 外壳 | 首页上摆小卡片，拖着排 | 3,669 | 大 | 2 | 拖着换位、改大小要跟手 |
| [任务栏停靠位](shell-framework.md) | 外壳 | 在任务栏空白处放一条歌词 | 1,703 | 中 | 2 | 要把所有者设成任务栏；副屏先拿虚拟屏试 |
| [托盘卡](shell-framework.md) | 外壳 | 点托盘图标弹出的小卡片 | 4,605 | 中 | 2 | GPUI 没有托盘；画不出来要有系统菜单 |
| [设置窗口](shell-framework.md) | 外壳 | 改所有设置，能搜、能跳到那一行 | 32,737 | 特大 | 2 | 拖着排的那几页声明不了，要手写 |
| [无障碍](shell-framework.md) | 外壳 | 只用键盘也能走完，字看得清 | — | 小 | 2 | 读屏软件念得对不对，要人听 |
| [桌面组件画布](features/media-messages.md) | 外壳 | 管桌面卡片摆在哪、多大、什么底色 | 16,634 | 大 | 3 | 工具条和菜单会伸出小窗，拖动吸附要跨窗口算 |
| [插件的独立窗口](features/platform.md) | 外壳 | 让插件开自己的小窗口 | 5,624 | 中 | 3 | 拖动、缩放、按形状穿透都要跟手，全归主程序 |
| [首次引导和「这版有什么新」](features/platform.md) | 外壳 | 第一次打开时带你选样子、装插件 | 10,992 | 大 | 3 | 现在是铺满整屏的透明窗口，费内存，只能开一张卡片大的 |
| [材质、描边和外观](shell-framework.md) | 外壳 | 换颜色、玻璃和描边，存成预设 | 5,738 | 中 | 3 | GPUI 只有整窗毛玻璃，窗里某一块糊不了 |
| [侧边翼](shell-framework.md) | 外壳 | 屏幕左右的把手，拉开是一页 | 4,052 | 大 | 3 | 和岛一样不抢焦点；岛在同一侧时要让开 |
| [安全模式、出错停用、二分排查](features/platform.md) | 市场和更新 | 连着出错就停掉惹事的插件，再帮你找出来 | 2,207 | 中 | 1 | 收得太紧就什么都没了，每一级都要能一键退回 |
| [装、换新、卸插件](features/platform.md) | 市场和更新 | 从本机的文件装插件，换新版，卸掉 | 3,088 | 中 | 1 | 换到一半断电也不能坏；换之前先拷一份数据 |
| [第一次启动时把插件下齐](features/platform.md) | 市场和更新 | 新用户装好默认那套，老用户把原来开着的都装回来 | — | 中 | 3 | 安装包不带插件，全靠下载；下不全要写明差几个，能重试、能退回旧版 |
| [插件页](features/platform.md) | 市场和更新 | 看每个插件的开关、用量，换谁来干 | 5,959 | 大 | 2 | — |
| [升级前的备份、恢复、退回旧版](features/platform.md) | 市场和更新 | 升级前存一份，坏了能退回去 | 2,266 | 大 | 2 | 库可能很大；恢复要赶在任何插件读数据之前 |
| [主题](features/media-messages.md) | 市场和更新 | 换主题、下载别人的主题、导入导出 | 1,494 | 小 | 3 | — |
| [字体](features/media-messages.md) | 市场和更新 | 导入自己的字体，换岛上的字 | 948 | 小 | 3 | woff 是网页格式，画界面的库能不能直接用没试过 |
| [逛市场和自动更新插件](features/platform.md) | 市场和更新 | 逛市场，自动更新插件和动作 | 8,916 | 大 | 3 | 下载和验签最晚 M4 末要能用，M5 预览版靠它；旧索引也要接着天天签，断签 7 天旧版的市场就空了 |
| [主程序自己的更新](features/platform.md) | 市场和更新 | 检查、下载、安装浮屿的新版本 | 5,270 | 大 | 3 | 要先下好配套的插件再换主程序；没有 Tauri 代劳，拉起安装器、换 Mac 应用包都要自己写 |
| [卸载清理](features/platform.md) | 市场和更新 | 卸载时把改过的东西都还原 | 408 | 中 | 3 | 旧版装的钩子没有还原单，搬家时要补记，不然会漏 |
| [市场流水线](layout.md) | 市场和更新 | 从源码编、审、签名、上架 | 2,338 | 大 | 3 | 编译会执行别人的代码，签名要放到另一台 |
| [配置包 .fuyu-profile](features/platform.md) | 市场和更新 | 把一套插件和设置打包带走 | 1,501 | 中 | 4 | 旧包里是旧的设置名，要过一遍对照表 |
| [从旧版搬数据](features/platform.md) | 搬旧数据 | 把旧版的数据搬过来，也能带回去 | — | 大 | 2 | 328 个字段、43 个键一个不能漏；网页存储读不读得出还没试 |
| [契约底座](layout.md) | 开发包 | 主程序和插件说话用的那份约定 | 1,348 | 中 | 1 | 它一改，用到的插件都要跟着改 |
| [开发包本体](layout.md) | 开发包 | 写插件只要引这一个包 | — | 大 | 1 | 标准库的时间、文件能不能直接用，M0 才知道 |
| [fuyu plugin 命令](layout.md) | 开发包 | 新建、编译、调试、打包插件 | 10,526 | 大 | 1 | Windows 作者可能要另装几个 G 的编译工具 |
| [fuyu relay](layout.md) | 开发包 | 把 AI 工具的钩子送进浮屿 | — | 小 | 1 | 它被删掉或被隔离，AI 工具也要照常干活 |
| [模板和两个测试插件](layout.md) | 开发包 | 照着改的样板，加两个专门找茬的插件 | 1,363 | 小 | 1 | — |
| [整机测试和量性能的命令](layout.md) | 开发包 | 整个程序一起测，顺便量快慢和内存 | — | 中 | 1 | 量的时候机器上不能有别的在编译 |
| [命令行里给 AI 用的部分](features/platform.md) | 开发包 | 让 AI 工具和脚本用命令叫浮屿 | 1,701 | 小 | 3 | AI 工具会一直开着旧的命令行，新版必须认得它 |

系统能力逐个看[系统能力](system-capabilities.md)，界面组件看[界面组件](view-components.md)。界面组件、界面渲染这几行没写旧代码，是因为旧代码散在各处，没单独数。

## 不带过去的

| 名字 | 是什么 | 旧代码 |
|---|---|---:|
| MCP 客户端 | 接外面的 AI 工具，第一版不带 | 2,524 |
| 设置窗口的聚焦布局 | 设置窗口的另一种排法，不做了 | 1,610 |
| Node 宿主 | 以前跑插件用的 Node，新版不要了 | 10,707 |
| WebView 相关 | 以前画界面用的网页，新版不要了 | 7,429 |
| 权限声明、授权文件、授权弹窗、访问记录 | 插件的授权弹窗和记录，新版不设权限 | 4,205 |
| 更早版本的搬家 | 给 0.3.x 和更早版本搬数据，不带了 | 4,953 |
| 替插件做网页登录 | 替插件做网页登录，没有插件在用 | 516 |
| Mac 原生小组件 | Mac 系统小组件，还是原型，不带 | 2,078 |
| 市场里先试再装 | 市场里先试再装，直接装就行 | 502 |
| 团队自己的市场 | 团队自己的插件市场，第一版不做 | 846 |
| 插件报错上报 | 插件报错自动上报，没有服务器在收 | 254 |

为什么不带，见 PRD [「不带过去的功能」](prd.md#不带过去的功能)和[平台那份](features/platform.md)。Node、网页和授权那几条，新版没有这些东西，自然用不上。另有几样是大功能里的一小块，也不带：豆包会话、一键装 Everything 和 InfLink、「释放内存」。

## 旧名字去哪找

名字和内容都没变、一个对一个的：日历、文件中转、翻译、语音输入、cc-connect、中心图案、搜索、快问、划词动作条、动作、同步、会话历史、书签、计算器、倒数日、离线词典、外部存储、文件搜索、GitHub 问题、健康提醒、截图图床、应用启动台、手机远控、下班倒计时、自选股、系统监控、提词器、天气、窗口分屏、世界时钟。其余：

| 旧的 | 原来是 | 新的 |
|---|---|---|
| 待办 `todos` | 内置 | 计时 `timer`、待办 `todos`、每日笔记 `notes` |
| 音乐 `music` | 内置 | 音乐 `music`、歌词 `lyrics` |
| 剪贴板 `clipboard` | 内置 | 剪贴板历史 `clipboard`、常用短语和网址收藏 `snippets` |
| 截图 `screenshot` | 内置 | 截图 `screenshot`、贴图 `pins`、快问 `ask`、录屏 `recorder` |
| AI 服务 `ai-services` | 内置 | AI 服务 `ai-services`、不带：MCP 客户端 |
| 计时 `timer` | 内置 | 计时 `timer`、健康和休息提醒 `health-reminders` |
| AI 会话 `agents` | 内置 | Claude Code `agent-claude`、审批和提问 `agent-approval`、AI 会话 `agents`、会话提醒 `agent-notices`、Codex `agent-codex`、终端和编辑器 `terminals`、AI 额度 `agent-usage`、防睡眠 `keep-awake`、Antigravity `agent-antigravity`、SSH 主机和隧道 `ssh-hosts`、远程电脑的会话 `agent-remote`、推送到手机 `push`、花费和 Token 历史 `agent-cost`、手机远控 `mobile-bridge`、其余 17 家代理和 Orca `agent-others` |
| 会话环 `session-ring` | 内置 | AI 会话 `agents` |
| 用量环 `claude-usage` | 内置 | AI 额度 `agent-usage` |
| SSH 隧道 `ssh-tunnel` | 内置 | SSH 主机和隧道 `ssh-hosts` |
| 本机接口 `local-api` | 内置 | 审批和提问 `agent-approval`、本机接口 `local-api` |
| 消息 `messages` | 内置 | 消息 `messages`、邮件 `mail`、微信联系人和内容 `wechat-content` |
| 应用通知 `app-notices` | 内置 | 消息 `messages` |
| 设备插拔 `device-events` | 内置 | 设备和电量 `devices` |
| 音量和亮度 `system-levels` | 内置 | 系统提示 `system-indicators` |
| 大写锁定提示 `caps-lock` | 内置 | 系统提示 `system-indicators` |
| 摄像头和麦克风提示 `device-use` | 内置 | 系统提示 `system-indicators` |
| 主题市场 `theme-market` | 内置 | 主程序：主题 |
| 桌面组件 `desktop-widgets` | 内置 | 主程序：桌面组件画布 |
| 日常组件 `daily-widgets` | 内置 | 计时 `timer`、倒数日和纪念日 `countdown`、世界时钟 `world-clock`、日常组件 `daily-widgets` |
| 系统组件 `system-widgets` | 内置 | 应用启动台 `launcher`、世界时钟 `world-clock`、设备和电量 `devices`、系统监控 `system-monitor` |
| 外设电量 `peripheral-battery` | 内置 | 设备和电量 `devices` |
| 闹钟 `alarm` | 官方插件 | 计时 `timer` |
| Antigravity 审批 `antigravity-approval` | 官方插件 | 审批和提问 `agent-approval`、Antigravity `agent-antigravity` |
| 基础桌面组件 `base-desktop-widgets` | 官方插件 | 主程序：桌面组件画布 |
| 换歌提示 `now-playing` | 官方插件 | 音乐 `music` |
| 番茄钟 `pomodoro` | 官方插件 | 计时 `timer` |
| 选中文字问 AI `selection-ask` | 官方插件 | 划词 `text-actions` |
| 设置的聚焦布局 `settings-spotlight` | 官方插件 | 不带：设置窗口的聚焦布局 |
| 待办摘要 `todo-digest` | 官方插件 | 待办 `todos` |
| 待办进度环 `todo-ring` | 官方插件 | 待办 `todos` |

不管改名还是合并，旧的插件 id 都留作别名，数据、快捷键和深链照样认得。

## 行为清单

重写以这五份为准，做完一条勾一条：[外壳](shell.md)、[效率](productivity.md)、[AI 会话和消息](agents-and-messages.md)、[截图、AI 和媒体](capture-ai-media.md)、[数据和契约](data-and-contracts.md)。开工建插件文件夹时，把对应条目抄进它自己的 `CHECKLIST.md`，每个插件对着哪几节，看细稿最后的接口表。

- **外壳的侧边翼**：[侧边翼](checklists/side-wing.md)。
- **按插件单独写的 17 份**，在 `checklists/`：[GitHub 问题](checklists/github-issues.md)、[闹钟和番茄钟](checklists/alarm-pomodoro.md)、[天气](checklists/weather.md)、[文件搜索](checklists/file-search.md)、[会话历史](checklists/agent-history.md)、[截图图床](checklists/image-host.md)、[提词器](checklists/teleprompter.md)、[窗口分屏](checklists/window-snap.md)、[自选股](checklists/stock.md)、[外部存储](checklists/external-storage.md)、[倒数日](checklists/countdown.md)、[下班倒计时](checklists/off-work-countdown.md)、[浏览器书签](checklists/bookmarks.md)、[全能计算器](checklists/calculator.md)、[世界时钟](checklists/world-clock.md)、[手机远控](checklists/mobile-bridge.md)、[Antigravity 审批](checklists/antigravity-approval.md)。
- **岛的行为，新旧逐条对过的一份**：[岛的行为：新旧对照表](checklists/shell-behaviour.md)。外壳那份的 1、1b、2、4、9 到 12 节，哪条已一样、哪条规则有了没接上、哪条漏了，末尾有按严重程度排的补漏表。
- **还没有清单、开工前要先补的**：主程序里的三样：指纹验证，Mac 切桌面时的扫光，Mac 应用菜单和误按 ⌘Q。
- **清单跟到哪**：五份都补到了 `b2ed0c930`。以前列在这里的过时处（插件设置和小存储、官方插件自己的文件、手机名单、倒数日的重复、截图和录屏三处）都已改进清单。旧版以后再修，修的那个提交要顺手改对应的一条。
- **和「没有权限」冲突、要划掉或改写的**，各份细稿里单独列了表。

## 旧版知道但没修的

这些不是要保住的行为，新版别照搬。没写「实测」的都是看代码得出的。

| 现在怎样 | 为什么会这样 | 新版要做到 | 旧代码 | 新版哪一步做 |
|---|---|---|---|---|
| 电脑时钟拨快几天再拨回来，待办停在未来那天：到那天之前不跨天，定时和收尾提醒不响，笔记记到未来的日期下，界面上改不回来 | 待办的日期只进不退，比今天晚就直接返回 | 时钟回来以后能退回今天，两边写的内容都不丢；差一两天的也要想好怎么办 | `src/desktop/tauri/crates/fuyu-kernel/src/todos/rollover.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/todos/worker.rs` | `todos`，第 2 批（M3） |
| 电脑换了时区，插件还按旧时区算，重启浮屿才好；影响闹钟、每天和 cron 定时动作、倒数日提醒、下班倒计时、待办摘要 | 官方插件跑在 Node 的 worker 里，开着的 worker 不跟着换时区（拿不准：只用小样改时区变量试过，没有真改系统时区） | 时区由主程序告诉插件，变了马上重排到点的事 | `packages/plugin-base/src/host/` | 主程序的 `timer` 第 1 批（M1）就管到点和改系统时间，换时区一起做进去；闹钟、定时动作第 3 批接，倒数日、下班倒计时第 4 批接，待办摘要随 `todos` 第 2 批 |
| 插件存储不在几台电脑之间同步：镜像 `fuyu-plugin-storage` 从 0.3.18 起不更新，也不把别的电脑来的写回 | 内置的 `updater` 读写别的插件的存储被拒；直接放开的话，两台各有各的内容时，后对账的会整份盖掉先对账的 | 先定好两边都有内容时怎么合，再打开 | `src/desktop/ui/features/updater/host/storageMirror.mjs` | 存储归主程序的 `plugin-settings`（第 1 批）；同步和怎么合在 `sync`，第 3 批（M4） |
| 数据文件夹在移动硬盘或网络盘上，盘没连上时浮屿照样打开，没有提示，看着像数据全没了 | 那个文件夹建不出来，就悄悄改用应用数据目录跑这一次，只在标准错误写一行；这期间新写的内容盘回来后也不会合并（拿不准：只读了代码，没跑过） | 先等一会儿；还不在就说明是哪个文件夹，让用户选重试、这次先用默认位置、退出 | `src/desktop/tauri/src/home_dir.rs` 的 `init` | 主程序的 `home-dir`，第 1 批（M1） |
| 倒数日「当天提醒」和「提前提醒」在早上 9 点前都不响；9 点后没开过浮屿，那天就没有提醒 | 9 点写死在代码里，设置里也没写 | 时间能改，或在设置里写明 | `plugins/v3/official/countdown/src/reminders.ts` | `countdown`，第 4 批（M4） |
| 下班倒计时里，下班时间不晚于上班时间时，两个时间一起退回原来的值，不说原因；所以夜班填不了，想先改上班再改下班也会被退回 | 存之前统一校正，不合格就整对换回；文件里就不合格的退回 09:00–18:00 | 允许跨过零点；真不能存时写明原因，留着用户填的 | `plugins/v3/official/off-work-countdown/src/model.ts` 的 `normalizeSettings` | `off-work-countdown`，第 4 批（M4） |
| 图床的桶名带点（如 `a.b`）时传不上去，设置里却说可以用点 | 桶名默认拼在域名前面，带点就多了一级，HTTPS 证书对不上；打开「桶名放在路径里，不放在域名里」能绕开（拿不准：看代码推断的，没有实际传过） | 桶名带点时自动放进路径 | `plugins/v3/official/image-host/src/model.ts` 的 `objectUrl` | `image-host`，第 4 批（M4） |
| 有些插件只有一个开关，没有设置可调：官方的书签搜索、离线词典、选中文字问 AI、窗口分屏没有设置页；内置的设备插拔、摄像头和麦克风提示在设置里只有一行开关（拿不准：只核到这六个，可能还有没查到的） | 当时就没做 | 迁移时按各自的细稿决定要不要给设置，不当成漏搬 | 各插件的 `package.json`、`src/desktop/ui/windows/settings/SystemAlertsGroup.tsx` | 随各自的插件：`system-indicators` 第 1 批；离线词典、划词、设备和电量第 3 批；书签、窗口分屏第 4 批 |

## 怎么数的

- 总数 70 万行：`git ls-files` 里 `src/desktop`、`packages`、`plugins/v3/official` 的 `.rs`、`.ts`、`.tsx`、`.mjs`、`.css`，去掉测试、类型声明和文案，也去掉手机和编辑器扩展用的 4 个包。其中 Rust 25.2 万、后台 JS 7.5 万、界面 36.8 万。另有文案 3.3 万行、写在代码目录里的测试约 15 万行。
- 每行的旧代码：由细稿各自按文件归类，一个文件只算给一个功能；合并的不重复算。误差约一成；其中 AI 代理、截图、媒体三组没扣写在文件里的测试，会偏大几个百分点。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| 契约底座<br>`sdk-api` | 1 | v4-rust-plugins.md「要保证的事」 | — | — | — | — | — |
| 开发包本体<br>`sdk-plugin` | 1 | v4-rust-plugins.md「要保证的事」 | — | — | — | — | — |
| fuyu plugin 命令<br>`plugin-tools` | 1 | 没有行为清单，对着 PRD 的故事 7 | — | — | — | — | — |
| fuyu relay<br>`relay` | 1 | agents-and-messages.md「审批与提问」；data-and-contracts.md「12 本地接口、审批、MCP、钩子」 | `http-server` | — | — | — | — |
| 模板和两个测试插件<br>`templates-fixtures` | 1 | v4-rust-plugins.md「要保证的事」 | — | — | — | — | — |
| 把界面树画出来<br>`render` | 1 | view-components.md「界面树的规矩」 | — | — | — | — | — |
| 界面组件<br>`kit` | 1 | view-components.md「组件清单」 | — | — | — | — | — |
| 整机测试和量性能的命令<br>`whole-tests` | 1 | v4-rust-plugins.md「要保证的事」 | — | — | — | — | — |
| 市场流水线<br>`market-pipeline` | 3 | data-and-contracts.md「13 插件包和市场」 | — | — | — | — | — |
