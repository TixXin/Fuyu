# fuyu-relay

`fuyu relay` 和浮屿主程序之间的话。命令行那一头在 `sdk/cli`，主程序那一头接这个库。目前只写了 Windows，别的系统上 `Desk::open` 返回「不支持」。

## 主程序怎么接

1. 启动时 `Endpoint::new(家目录)`，再 `record_program(主程序路径)`。没有这一步，relay 不发任何内容，直接交回终端。
2. `Desk::open(&endpoint, 时限)` 开始监听，返回 `(Desk, Receiver<Event>)`。时限是一张卡最多等多久，审批用 120 秒。名字被别的程序占着时返回错误。
3. 启动后 `drain(家目录)` 取出浮屿没开时存下的消息。
4. 在自己的线程里收事件：

| 事件 | 意思 | 要做什么 |
|---|---|---|
| `Card` | 一个等答复的请求 | `show` 为假就直接 `HandBack`、不出卡；否则按 `request.id` 建卡，`digest` 跟着卡走 |
| `Note` | 只报信的消息 | 按 `request.channel` 分给登记了通道的那一方 |
| `Closed` | 这个编号没人等了，或超时了 | 收卡 |

5. 用户点了以后 `desk.decide(编号, 卡上带着的摘要, Decision::Allow / Deny(理由) / HandBack)`，回复按发问那一家的格式拼。自己拼回复的给 `Decision::Answer(字节)`。

| 结果 | 意思 |
|---|---|
| `Ok` | 记下了，relay 会收到 |
| `Err(Unsupported)` | 这张卡的 `buttons` 里没有这个按钮 |
| `Err(Away)` | relay 这会儿没连着，多半是终端那边已经停了 |
| `Err(OtherContent)` | 摘要和这张卡的内容对不上，没有放行 |
| `Err(Late)`、`Err(Settled)`、`Err(Unknown)` | 过时限了、答过了、没有这张卡 |

6. 用户退出浮屿时 `desk.hand_back_all(时限)`，等着的请求马上交回终端。重启（更新、崩溃后拉起）前不要调：relay 会自己接回来，同一个编号、到达时间不变。

## 卡上能直接用的

| 字段 | 是什么 |
|---|---|
| `summary` | 代理名、工具名、命令或计划原文（文件类工具只有路径，要看改了什么读 `request.body`）、工作目录；读不出的是空 |
| `buttons` | 能不能画「允许」「拒绝」。两个都是假，只留「回终端处理」 |
| `show` | 假：提问、Cursor、Codex 设成自己审批、通道不是审批。直接交回，不出卡 |

认得回复格式的：`claudeCode`、`codex`、`workbuddy`、`qoder`、`codebuddy`、`qwen`、`zcode`、`trae`、`traeCn`、`droid`、`dsh`、`copilot`。

还没做、接代理插件时补：提问和计划作答、「总是允许」「本会话允许」、别家代理读了 Claude 的钩子配置时认出来并交回。

## 请求里有什么

`Request`：`id`（relay 启动时随机生成）、`channel`、`args`、`wait`、`body`（钩子的标准输入，原样）、`ancestors`（父进程链和启动时间）、`cwd`、`env`（只带点名的几个）。

## 认卡做到了哪一步

- 按编号认卡。同一编号、同样内容再来是原来那张卡；内容不同、答过、送达过的编号不再接。
- 还在等的请求记在家目录，主程序重启后时限接着算。
- 连接断了 15 秒没回来就收卡。
- 连接前核对对方：relay 只认记下来的那个主程序；管道只许本用户连。
