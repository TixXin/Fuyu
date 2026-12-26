# 想要的插件

下面是用户提过的，或者我们觉得适合交给插件、浮屿自己不打算内置的功能。想做哪个，先在插件市场仓库 [TixXin/fuyu-plugins](https://github.com/TixXin/fuyu-plugins/issues) 开个 issue 说一声（标题写「想做：题目名」），免得两个人撞在一起；写完照[发布](publish.md)上架。每个题目写了它用浮屿的哪一块，名字和用法在[服务、接缝与插槽参考](services-and-slots.md)里查。

难度是大概的：「易」是半天以内、只用一个接缝或插槽；「中」要自己调第三方接口、存密钥或者处理几种情况；「难」要摸清别家没公开的数据格式。

## 先拿来练手

这三个我们用 AI 试过：在 `npm create fuyu-plugin` 建的项目里说一句需求，Claude 和 Gemini 都一次写到 `check` 通过（2026-12）。适合第一次写插件，或者先看看 AI 能做到哪一步。市场里已经有同类的官方插件（待办进度环 `@fuyu/todo-ring`、全能计算器 `@fuyu/calculator` 的汇率换算、健康提醒 `@fuyu/health-reminders` 的喝水），这三个只当练习；想上架就做出和它们不一样的地方。

| 题目 | 做什么 | 用到 | 难度 |
|---|---|---|---|
| 喝水计数 | 收起条上显示今天喝了几杯，点开岛能加一杯，零点清零 | 收起条 `island.collapsed/v1`、岛上页面 `island.page/v1`、数据目录 | 易 |
| 今日待办进度 | 收起条上显示今天的待办完成了几项，岛上列出没做完的，点一下勾掉 | `todos/v1`、收起条、岛上页面 | 易 |
| 汇率 | 岛上显示几种外币换人民币的汇率，每小时更新 | 岛上页面、宿主里联网（`fuyu.network`） | 易 |

## AI 代理和额度

内置已经接了 Claude Code、Codex、Cursor、WorkBuddy、Antigravity、TRAE、Qwen Code、Kimi Code、智谱 ZCode、Grok、豆包桌面端、Hermes Agent 等 21 家主流 AI 代理，额度环有 OpenRouter、New API / Sub2API 中转和 DeepSeek 的余额。下面这些还没有。

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| Gemini CLI | Gemini CLI 的会话、状态灯和额度 | 接缝 `agents.sources` | 中 | [代理插件调研](../research/plugin/upstream-plugin-system.md) |
| 更多 API 余额 | 硅基流动、Moonshot 开放平台、火山方舟这类的账户余额，低于自己设的线时提醒 | 收起条或岛上页面、`secrets/v1` 存密钥、`messages/v1` 提醒 | 中 | 上游的「通用 API 余额」想法（[调研](../research/product/upstream-recent-changes.md)） |

## 消息

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| 企业微信、钉钉、飞书的未读和内容 | 用各家的开放接口或机器人取未读数和消息内容（内置只认系统通知横幅） | 接缝 `messages.sources`、`messages/v1` | 中 | [企业 IM 提醒插件调研](../research/plugin/upstream-plugin-system.md) |

## 翻译

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| 更多翻译和词典引擎 | Azure 翻译免费层、小牛、有道、百度的个人免费额度，用户填自己的密钥 | 接缝 `translator.engines`、`secrets/v1` | 易 | [翻译引擎调研](../research/product/fly-island-issue-76.md) |

## 剪贴板和划词

剪贴板动作出现在剪贴板弹窗的 `Ctrl+K` 面板和岛上剪贴板的菜单里，写上 `surfaces: ["selection"]` 还会出现在划词动作条上。

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| 文本片段和模板 | 存常用的几段文字，带占位符，能按顺序一段段粘贴 | 接缝 `clipboard.actions`、设置分节 | 中 | [剪贴板调研](../research/features/clipboard-managers.md)：「可以留给插件」 |
| 剪贴板规则 | 复制时自动去掉链接里的跟踪参数、按正则改写文字 | `clipboard.actions` | 中 | 同上，CopyQ、Ditto 的做法 |
| 多行命令合成一行 | 把复制来的多行 shell 命令拼成一行再粘贴 | `clipboard.actions` | 易 | 同上（Trimmy） |
| Markdown 转文档格式 | 把 AI 回答里的 Markdown 转成 Word、WPS 能直接粘贴的格式，表格转成 Excel 的 | `clipboard.actions` | 中 | 同上（PasteMD） |
| 颜色值换算 | 复制到 `#3b9cf5` 这类颜色时，换成 RGB、HSL 再粘贴 | `clipboard.actions` | 易 | 同上 |
| 划词小工具 | 选中文字后改大小写、算一下算式、拿去指定网站搜索 | `clipboard.actions`（`surfaces` 含 `selection`） | 易 | 同上 |

## 截图之后

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| 更多图床 | 截完上传到 SM.MS、Imgur、WebDAV、七牛，复制链接（官方「截图图床」只支持 S3 兼容的存储） | 接缝 `screenshot.actions`、`secrets/v1` | 中 | [截图工具调研](../research/features/screenshot-tools.md) |
| 截图美化 | 给截图加背景、圆角、阴影再复制，发群发文档用 | `screenshot.actions` | 中 | 同上 |

## 岛上

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| 收起条上的时钟 | 岛收起又没别的事时，正中显示时间和日期 | `island.collapsed-center/v1` | 易 | 上游的想法，我们决定不内置（[调研](../research/product/upstream-recent-changes.md)） |

## 日历

| 题目 | 做什么 | 用到 | 难度 | 来源 |
|---|---|---|---|---|
| Google 日历等其他云日历 | 登录账号读日程，和内置的日程合在一起（内置已支持 CalDAV、ICS 订阅，以及 Microsoft Graph / Outlook 同步代码实现） | 接缝 `calendar.sources`、`secrets/v1` | 中到难（要做 OAuth 登录） | 我们的想法 |

## 不在这里的

已经有官方或第三方插件的不列：天气、番茄钟、倒数日、闹钟、世界时钟、计算器、股票、系统监控、离线词典、文件搜索、应用启动台、GitHub 提醒、截图图床、换歌提示、待办摘要、待办圆环、书签、外部存储、手机远控、健康提醒、下班倒计时、划词问 AI、设置聚焦、提词器、窗口贴靠、Agent 会话历史、Antigravity 审批和基础桌面组件，以及市场上第三方作者的插件。浮屿内置了的也不列，比如截图里的文字识别和二维码识别、各家音乐的歌词。
