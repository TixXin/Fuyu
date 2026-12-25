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

   不答的两种：

   - `HandBack`：卡给用户看过，回到终端再问。TRAE、TRAE CN、Droid 收到 `ask`，别家收到空输出。
   - `Silent`：没出过卡（在岛上批准关着、没有插件接）。每一家都是空输出、正常退出，等于没装这个钩子。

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

## 钩子命令怎么写（Windows）

代理用哪种 shell 跑钩子，命令就得能在那里跑。表在 `src/command.rs` 的 `HOOK_SHELLS`，`relay/v1` 的 `hook_line` 按第二个参数（代理 id）查。Mac 上都由 `sh` 跑，用同一种写法。

| 写法 | 样子 | 哪些 shell 能跑 |
|---|---|---|
| `Bash` | `[ -f '…' ] && '…' …; exit 0` | 只有 Git Bash。机器上没有 Git Bash 就改用 `Any` |
| `Any` | `…/powershell.exe … -Command "if (Test-Path …) { … }; exit 0"` | cmd、Windows PowerShell、PowerShell 7、Git Bash。比 `Bash` 慢，因为要先开 PowerShell |
| `Unquoted` | `C:/…/fuyu.exe relay …`，不带引号；路径有空格或符号就用短名，没有短名退回 `Any` | 同上，还能过会改引号的那一层 |

| 代理 | 它用什么跑钩子 | 写法 | 依据 |
|---|---|---|---|
| `claudeCode` | 钩子里能写明 `"shell": "bash"` | `Bash` | Windows 实测过 |
| `codex` | PowerShell 7，没有就 Windows PowerShell，都没有才 cmd | `Any` | 旧版 798f2a787，查过 0.128.0 到 0.180.0 |
| `cursor` | PowerShell | `Any` | 旧版 182b02213，3.32.25 的程序文件 |
| `codebuddy`、`workbuddy` | Git Bash，没有就 PowerShell | `Any` | 旧版 2dc824d7b，2.191.6 实跑过；WorkBuddy 是同一份执行代码 |
| `qoder` | Git Bash | `Any` | 旧版 2dc824d7b，1.2.4 |
| `grok` | PowerShell 或 Git Bash，找到哪个用哪个 | `Any` | 旧版 2dc824d7b，1.0.116 实跑过 |
| `trae`、`traeCn` | PowerShell | `Any` | 官方钩子文档，没实跑 |
| `qwen` | 跟着启动它的终端走；走 cmd 时会改双引号 | `Unquoted` | 旧版 2dc824d7b、73d90c7b4，0.31.0 实跑过 |
| `copilot` | 配置里 `powershell` 那一栏由 PowerShell 跑 | `Any` | 官方格式，没实跑 |
| `kimiCode` | cmd（Node 的 `spawn(…, { shell: true })`） | `Any` | 上游 `runHook.ts` |
| `droid`、`zcode`、`antigravity` | cmd | `Any` | 旧版一直按 cmd 写；ZCode 没核实过，三家的新写法都没实跑 |

不在表里的代理一律用 `Any`。opencode、MiMo Code、pi、DeepSeek Harness 用自己的插件报信，Hermes 和豆包没有钩子，都不需要命令。

## 空输出是什么意思

钩子什么都不打印、退出码 0 时，各家怎么办。2026-12-25 查的。

| 代理 | 空输出 | 依据 |
|---|---|---|
| `claudeCode` | 照自己的规矩 | 官方钩子文档写明不出声不等于批准；浮屿一直这样用 |
| `codex` | 照自己的规矩，约 29 毫秒后终端自己问 | 旧版实测，见 `docs/investigations/agent/agent-island-interaction-notes.md` |
| `droid` | 照自己的规矩 | 官方钩子文档：`{}` 什么都不改，只有 `allow` 跳过确认。同一页说 `ask` 也不改变自动放行，没有真机核过 |
| `copilot` | 照自己的规矩 | 官方钩子文档写明空输出或 `{}` 走平常的流程 |
| `qwen` | 照自己的规矩，照常弹框 | 源码 `toolHookTriggers.ts`：没有输出就是没有决定。标准输出空着时它会读标准错误，所以两样都不能打印 |
| `kimiCode` | 照自己的规矩 | 源码 `runHook.ts`：只认拦截；`PermissionRequest` 只通知，不看回答 |
| `antigravity` | 照自己的规矩 | 官方钩子文档：没有决定就走平常的检查；旧版 afa829e32 改成空输出，因为 `{}` 曾被当成拒绝 |
| `qoder` | 照常确认，文档没有单独写空输出 | 官方钩子文档推出来的 |
| `codebuddy`、`workbuddy`、`zcode` | 没查到 | 钩子格式和 Claude Code 一样，旧版交回时就是空输出；没有实测记录 |
| `trae`、`traeCn` | 没查到 | 旧版审批关着时就是空输出；没有实测记录 |
| `cursor` | 不用这一条 | relay 对它始终回 `{"permission":"ask"}`；新版不给它装审批钩子 |

## 请求里有什么

`Request`：`id`（relay 启动时随机生成）、`channel`、`args`、`wait`、`body`（钩子的标准输入，原样）、`ancestors`（父进程链和启动时间）、`cwd`、`env`（只带点名的几个：在哪个终端里跑，以及各家的配置目录变量，如 `CODEX_HOME`、`KIMI_CODE_HOME`；名字像密钥、令牌的不带）。

## 认卡做到了哪一步

- 按编号认卡。同一编号、同样内容再来是原来那张卡；内容不同、答过、送达过的编号不再接。
- 还在等的请求记在家目录，主程序重启后时限接着算。
- 连接断了 15 秒没回来就收卡。
- 连接前核对对方：relay 只认记下来的那个主程序；管道只许本用户连。
