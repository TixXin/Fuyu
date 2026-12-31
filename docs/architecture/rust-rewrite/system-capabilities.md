---
status: accepted
last_reviewed: 2026-12-30
---

# 系统能力：主程序给插件的标准库

> 状态：2026-12-23 定稿，已照它动工，细节以 `src/fuyu/app/` 的代码为准；里程碑 M0 到 M6 的排期没有照走，见 [PRD「定稿以后变了什么」](prd.md#定稿以后变了什么)。Mac 那半的编译和测试在 GitHub 的 Mac 机器上跑，要真机看的记进 [Mac 清单](mac-queue.md)。
>
> 2026-12-23 只读代码得出，没有编译，没跑过。代码行数都不算测试，数法见第 9 节。写「估」的没有实测。

几个词：

- **能力**：主程序提供、插件按名字调用的一组功能，例如 `fs`。
- **编号**：图片、音频这类大块数据留在主程序，插件只拿一个号，拿它下命令。
- **活数据**：音量、播放进度这类一直在变的数。绑在界面上，主程序自己画，不叫醒插件。
- **助手进程**：同一个 `fuyu` 程序另起一份，干一件重活，干完就退。
- **还原单**：动过别人的东西就记一张，写明怎么撤。单子由内核管。
- **到点单**：到点要弹的话、按钮、铃声，登记时一起交给主程序。
- **流水**：主程序记的一本账，写插件动过什么。只看，不拦。
- **照搬、改、重写**：照搬是只改引用路径；改是逻辑留下，去掉全局变量、Tauri 和授权代码；重写是推倒。

路径缩写，都在 `src/desktop/tauri/` 下：**P** = `crates/fuyu-platform/src`，**K** = `crates/fuyu-kernel/src`，**S** = `src`，**B** = `crates/fuyu-base/src`。

## 1. 结论

1. **一共 34 个能力**，分 10 组。第 1 批（M1、M2）要用其中 28 个，多数只用几个方法，先写哪些见[第 3 节的名单](#先写哪些)。`archive`、`sysinfo`、`dialog`、`video`、`media-session`、`speech` 可以整个后做。
2. **现有代码底子好。** 约 1.8 万行照搬，约 2.4 万行改了能用，5,698 行推倒重写。重写的大头是同一件事写了好几遍，快捷键就写了 11 份。另外约 1.6 万行新写（估）。
3. **五样东西今天的 Rust 里没有**：磁盘插拔和推出、显卡和温度、已装程序列表、WebSocket、Mac 上用系统接口剪视频。前两样现在靠插件起 PowerShell，一个就占 65–70 MB（`docs/tasks/0-archive/E/E113.11.15.md`）。
4. **四件重活放助手进程**：识字、语音识别、录屏、剪视频。
5. **开发包里的名字和常用库一样**，多数只多一个 `.await`。有两个坑不报错、只出错结果：Windows 路径和本地时间，见第 6 节。
6. **小文件、时间、随机数、打印，建议插件进程直接提供**，不绕主程序。编译目标先按 `wasm32-wasip1`，成不成由 [M0 第 8 样](../history/rust-rewrite-m0-spikes.md)定。

## 2. 所有能力共用的规矩

1. **大块数据不进插件。** 要收大块数据的地方都认三种写法：文件路径、编号、一小段直接内容。结果也能指定存到哪。截图、打码、存盘、复制四步，插件只传编号。
2. **有人订阅才开。** 最后一个退订，线程、钩子、轮询就停。现在 Windows 上有 16 个文件各开一个隐藏窗口、各占一条线程（搜 `run_message_loop`）；新版合成一个窗口、一条线程，再加一条统一的轮询。
3. **没有全局变量。** 要搬的代码里有 227 个全局变量、57 处自己起线程，快捷键一家占 95 个。新版的状态都放进能力自己的对象里。
4. **谁开的归谁。** 插件停用，它起的程序、监听、快捷键、防睡眠、录屏一起收掉，录屏要先把文件写完整。插件只是换一份实例（更新、崩溃、闲置放掉）时都不断，接着给新的那份用；这段时间收到的先排队，有上限。
5. **动别人的东西，当场记还原单。** 分两种，见第 5 节。
6. **中途不能停的，做成一步。** 贴回窗口、取选中的文字、临时改标题找标签，都是几十到几百毫秒内好几步。插件只调一次，中途出事由主程序还原。
7. **错误码统一**：`unsupported`（这个系统没有）、`os-permission`（Mac 没授权，写明哪一项）、`not-found`、`busy`、`timeout`、`gone`。每次调用都能取消，都有时限。
8. **路径一律用正斜杠**，主程序在进出口换算。
9. **名字写成 `fs/v1`。** M5 开放给第三方之前都能改，谁改谁把用到的一起改掉；M5 起同一版只加不改。第 3 版已有截屏、识字、窗口、键鼠、选中文字等系统类服务（`packages/plugin-services/src/services`），字段能抄的照抄，授权那部分去掉。
10. **都在后台线程跑，不依赖 GPUI。** 非要主线程不可的几处（多在 Mac，还有 Windows 上申请读通知），由外壳递进来一个「到主线程去做」的入口。
11. **四件事记流水**：读别的插件的密钥，起程序，动自己文件夹以外的文件，连了哪个域名。不拦、不弹框，见[平台那份](features/platform.md#插件动过什么只看不拦)。

## 3. 34 个能力

怎么读：

- **第 1 批**是 M1、M2 要用的方法，**以后**是其余的。怎么算的：照[功能总表](features.md)里批次是 1 的功能，加上 M2 的「屏幕选区、图上标注两个组件」。
- 没标的是一问一答。「分段」是边做边给，「订阅」是变了就说，「事件」是一次性的。
- 「现有」里的（7/3）是要清掉的全局变量数和自己起线程的处数。
- **三问**：是系统接口或重计算吗、名字没有业务词吗、别的插件用得上吗。34 个都过。下面只写第一问的答案，后两问有疑问才写。
- **谁用**只列主要的几家，以各份细稿最后的接口表为准。

### 先写哪些

第 1 批的方法分两步写，先写的是 M1 三个插件（系统提示、GitHub 问题、倒计时）要的：

| 什么时候 | 写哪些 |
|---|---|
| **M1** | `timer` 的全部第 1 批方法；`net.request`；`shell-integration` 的 `open`、`hide_system_osd`；`audio` 的放声音和音量；`screen` 的 `displays` 和亮度；`device` 的三样；`accessibility.focused`；`power` 的锁屏和睡醒；`hotkey`；`db` |
| **M2** | `clipboard`、`input.paste`、`image`、`blob`、`apps`、`text`、`ocr`、`scan`、`http-server`、`process`、`windows`；`screen` 的抓屏、取色、认窗口 |
| **谁先用到谁先写** | `fs`、`secrets`、`notify`、`appearance`、`os-permission`、`crypto`、`selection`，和 `net.download`、`shell-integration` 的登记两样。内核和外壳也要用，M2 做完之前写齐 |

### 地基组 base

**1. `blob` 大块数据**：图片、音频、下载内容放主程序，插件拿编号。

- 第 1 批：`read`（按范围）、`size`、`save`、`release`
- 以后：`create`、`append`、`from_file`
- 现有：没有。第 3 版把图片转成 base64 文字传。新写，不碰系统接口，超过 8 MB 落临时文件（初定）
- 谁用：剪贴板、截图、贴图、每日笔记、邮件、手机远控
- 三问：重计算。插件内存默认 64 MB，消息要转 JSON，塞不下

**2. `timer` 时间**：到点叫、隔一阵叫、换时区。

- 第 1 批：`at`（准点，可以附到点单）、`after`、`every`（大概就行，能合并）、`cancel`、`now`。事件：到点了。活数据：现在时间、倒计时
- 以后：`zone`（按时区名换算当地时间，时区表主程序只装一份）
- **到点单**：登记「什么时候、写什么、有哪些按钮、响什么、响几遍、能不能稍后、晚多久就不算了」。到点由主程序弹和响，插件没起来也照做；插件起来后补一条带序号的事件，只补一次。睡眠和改系统时间由主程序算对。怎么弹、几条同时到怎么合并，归外壳的横幅；`timer` 只管准点。单子存盘，主进程崩了重开也不漏
- 现有：`elapsed.rs`、`clocks.rs` 78 行照搬，分得清睡着的时间。没有公共定时器，内核里 `thread::sleep` 有 47 处。在 `P/elapsed.rs`、`P/{win32,macos}/clocks.rs`
- 接口：Win `QueryUnbiasedInterruptTime`；Mac `clock_gettime`
- 谁用：计时、日历、待办、天气、股票；28 个官方插件里 20 个写了定时器。`zone`：日历、世界时钟、天气、股票、日常组件
- 三问：插件从不等待，只能由外面叫醒。`zone` 不是系统接口，理由弱一些：只为少装几份时区表

**3. `os-permission` 系统授权**：查 Mac 系统自己要用户点头的几样给了没有，打开系统设置里对应的那一页。这不是给插件设权限，是 Mac 躲不掉的弹框。细则见[系统权限](os-permission.md)。代码放在桌面组。

- 第 1 批：`state`、`open_settings`。事件：`changed`。认 `accessibility`、`screen-recording`、`automation`、`pasteboard`、`notifications`、`keychain`、`files-and-folders`；问不出的回 `unknown`
- 以后：定位、麦克风、摄像头、蓝牙，有功能用到时再加
- 没有「申请」：系统自己的框只在用户真的用到时弹
- 现有：`permissions.rs` 两处 97 行，改；蓝牙、通知、录屏的查法散在各处。在 `{K,S}/system/permissions.rs`
- 接口：Mac 的屏幕录制、辅助功能、自动化、读剪贴板；Win 全部回用不着
- 谁用：截图、录屏、语音输入、设置窗口、首次引导；碰到这些授权的能力自己也查
- 三问：系统接口

### 数据组 data

**4. `fs` 文件**

- 第 1 批：`read`、`write`（先写临时文件再换名）、`edit`（改别人的文件，附还原单）、`undo`（自己先撤）、`append`、`list`、`stat`、`create_dir`、`move`、`remove`、`trash`（放进回收站）、`known_dirs`。订阅：`watch`
- 以后：`open`（按位置读写）、`copy`（报进度）、`free_space`、`find`（分段，按名字找，能取消）；大文件的 `move`、`remove` 报进度
- **删自己文件夹以外的东西，默认进回收站。** `remove` 碰到这种路径就当 `trash` 做，要彻底删得在参数里写明。防的是写坏的插件，不是防人。没有回收站的盘（多数网络盘）回 `unsupported`，由插件去问用户
- **`watch` 要说出哪个文件变了**，合并通知。系统漏报时主程序自己补列一遍，插件不列目录、不看时间
- **改别人的配置**：保住注释、加标记块的算法是 `sdk/libs` 里的一个库，小文件插件自己算得动。写的时候把「怎么撤」一起交给 `edit`，主程序写文件和记还原单一步做完。遇到软链接拒绝
- **`stat` 一次一批**，每个盘最多等 300 毫秒，回「在、没了、连不上」三种，也说这个文件别人能不能改。照 `K/file_shelf/availability.rs` 搬
- 现有：写文件 186 行、磁盘和目录 112 行照搬。`tree_watch` 200 行重写：现在只说「变了」，不说是哪个；Mac 上改内容还不报。回收站旧代码里没有，新写。在 `B/{fs_write,private_files}.rs`、`P/{win32,macos}/tree_watch.rs`、`P/macos/volume.rs`、`P/win32/{disk_space,drive,known_folder}.rs`
- 接口：Win `ReadDirectoryChangesW`（新）、`IFileOperation`（新）；Mac FSEvents、`NSFileManager`；`find` 用 Mac 的 Spotlight、Win 的 Everything
- 谁用：28 个官方插件里 25 个读写文件，加几乎所有内置功能
- 三问：系统接口

**5. `scan` 扫文件**：一批文件过一遍，只把要的几样交给插件。

- 第 1 批：`tail`（订阅，跟着文件尾巴走，只给新增的整行）、`tree`（分段，列目录树，带通配和改动时间）、`lines`（分段，按行找，先只用来在文件开头找标题）
- 以后：`lines` 的后台慢跑和接着上次读、`json`（分段，大 JSON 或一行行的 JSON 里取几项）、`search`（分段，搜内容）
- 都能取消。超长的文字换成编号，带开头一小段和总长。文件被截断或换掉了，说一声，从头来
- 现有：`watch_tail.rs`、`session_files.rs` 478 行改（1/0），断点续读、认出文件被换掉都写好了。规则匹配新写。不碰系统接口。在 `K/agent_status/transcript/watch_tail.rs`、`K/agent_status/session_files.rs`
- 谁用：AI 会话和各家代理、额度、花费、文件搜索
- 三问：重计算，怎么表达和数字见第 7 节

**6. `db` SQLite 数据库**

- 第 1 批：`open`、`execute`、`query`（分页给行）、`transaction`。订阅：`watch`（哪张表的哪几行变了）
- 以后：`open_readonly`（别的程序的库、插件包里带的库；没有日志文件或正被占用也能读）、`backup`（用 SQLite 自己的备份，正在写也拷不坏）
- 现有：没有公共的一层，内核里 7 个文件各开各的（搜 `Connection::open`）。新写。不碰系统接口，自带的 SQLite 3.54.1 已经编进全文搜索。参考 `K/clipboard_history/store/sqlite.rs`、`K/agent_status/codex_threads.rs`
- 谁用：剪贴板历史、待办、每日笔记、日历、搜索、词典；只读打开别的程序的库：Codex、Antigravity、Cursor、opencode、Hermes
- 三问：重计算。SQLite 是 C 写的，进解释器又慢又要 C 工具链

**7. `archive` 压缩包**

- 第 1 批：不要
- 以后：`list`、`extract`（分段报进度，能只取几个文件）、`create`、`compress`、`decompress`。认 zip、tar.gz、tar.bz2、zst、gz
- 现有：散在文件中转（打 zip）、语音模型（解 tar.bz2）、用量（读 zst）三处。新写一层，库不变。参考 `K/file_shelf/convert.rs`、`K/voice_input/model.rs`、`K/agent_status/token_history/scan.rs`
- 谁用：文件中转、语音输入、cc-connect。`.fuyu` 插件包不走它，由 `app/market` 自己拆、自己核对
- 三问：重计算。打包现在最大 512 MB（`K/file_shelf/convert.rs:20`）

**8. `crypto` 加解密**

- 第 1 批：`hash`（剪贴板图片去重）、`hmac`、`random`（还没重装的旧审批钩子要签名）
- 以后：`derive_key`、`seal`、`open`、`key_exchange`、`sign`、`verify`、`self_signed_cert`、`pair`（六位码配对）
- **密钥给编号。** 钥匙不出主程序，插件只拿编号。加密序号由主程序往上加，发过的绝不再发，插件重启也不从头数。不这样，同一把钥匙、同一个随机数会用两次，这种加密最怕这个
- 内容可以是文件或编号，解开直接落成文件
- 现有：`sync/crypto` 和同步写在一起，只能参考。新写一层，底下用现成的 Rust 库。参考 `K/sync/crypto/mod.rs`
- 谁用：剪贴板、审批、额度、同步、手机远控、图床；主程序装插件和更新时的核对
- 三问：重计算。口令换钥匙一次要 64 MiB 内存（`K/sync/crypto/mod.rs:20`），正好顶满插件的上限。几百字节的签名插件自己算就行

**9. `text` 文字**

- 第 1 批：`pinyin`（剪贴板按拼音搜，入库时多存一列）、`simplify`（繁转简，歌词和歌名匹配用）、`toml`（读一份 TOML，插件不用自己带解析库；AI 用量认 Codex 的地址用）
- 以后：`to_traditional`、`detect_encoding`、`decode`。都是一次一批
- 现有：Win 简繁 28 行照搬，Mac 那半在 `pasteboard.rs`；拼音现在是 JS 库 `pinyin-pro`；编码识别在歌词里。新写。在 `P/win32/chinese.rs`、`P/macos/pasteboard.rs`、`K/lyrics/local.rs`
- 接口：繁转简用 crate `hanconv`（OpenCC 词表，两个系统同一份结果）；简转繁到时候再定
- 谁用：剪贴板、搜索、启动台、歌词、动作
- 三问：简繁是系统接口；拼音和编码是为了字典只装一份，这半条理由弱一些

### 联网组 net

**10. `net` 联网**：自动走用户设的代理和系统证书，本机地址不走代理。

- 第 1 批：`request`、`download`。订阅：`status`（断网、按流量计费）
- `tls/v1`（已有）：不是 HTTP 的加密长连接，给邮件用。连、读（按行或按块）、写、关，也能把接下来的若干字节边解码边放进 `blob`；一律按系统证书校验，没有跳过的开关；IMAP、SMTP 的 `STARTTLS` 由主程序做完才交给插件，服务器不肯加密就连不上；走用户代理；一个插件最多 16 条，停用就断
- `charset/v1`（已有）：把 GBK、Big5、Shift-JIS 这类老编码的字节读成文字，邮件和旧网页用；插件不用自己带对照表
- `links/v1`（已有）：只传文字的 WebSocket，给手机远控用。插件说听哪个端口、哪条路径，或者一直拨着哪些地址；连接在主程序手里，插件换新、崩溃重起都不断，这期间收到的先留着，回来后用 `list` 对账。没认出来的对方到点就断，收包有大小和速率上限；停用就全断
- `lan/v1`（已有）：本机的名字和网卡，网络变了会再报；用多播 DNS 告诉同一个网络的设备这台电脑上有什么服务
- 以后：`tcp`、`udp`、`discover`（找别的设备）
- **`request`**：正文能按行收，也能一小块一小块收；没人要了马上断；连接、静默、总时长分开限；能带「没变就不重下」的条件；请求体能由文字、文件的一段、编号拼成，发的时候再编码
- **`download`**：直接落盘，续传，几个地址抢，报进度，大过说好的两倍就停，下完核对校验值
- **长连接**：归主程序拿着，断了自动重连。收下来的能边收边解码，直接落成文件或编号，邮件附件和手机传文件都靠它
- 现有：代理 1,803 行最完整（系统代理、PAC、手填），改；下载抢源 328 行、局域网发现和证书 220 行，改；系统那层 400 行照搬（7/3）。32 个文件里 35 处各建各的 HTTP 客户端，合成一个。WebSocket 旧版没有，新写在 `links/v1`。在 `K/system/proxy/`、`K/system/download_mirrors/`、`K/sync/lan/{tls,discovery}.rs`、`P/win32/winhttp_proxy.rs`、`P/macos/pac.rs`
- 接口：Win WinHTTP、`NetworkInformation`；Mac `scutil`、CFNetwork、Network.framework
- 谁用：GitHub 问题、天气、股票、AI 服务、邮件、日历、同步、手机远控
- 三问：系统接口

**11. `http-server` 本机接口**：主程序拿着端口和请求，插件各挂一段路径或一个通道。

- 第 1 批：`from_command`（`fuyu relay <通道>` 送进来的）、`mount`、`listen`（要固定端口）、`respond`。事件：来了一个请求、对方断开了
- 以后：`listen` 对局域网开、`stream`、`accept_websocket`（和网页请求同一个端口）、`wait_once`（等一次网页登录回调，现在最长等 300 秒，`K/calendar/graph_auth.rs:29`）
- **命令送进来**：`fuyu relay <通道>` 读标准输入，经本机管道交给主程序，主程序转给登记了这个通道的插件。管道只许本用户连，不用端口、令牌、签名。一并带上父进程编号和启动时间、所在目录、tty、点名的几个环境变量。只报信的送到就退；要答复的等到通道登记的时限。浮屿没开：报信的先存着，下次启动补送；要答复的什么都不打印、退出 0。这个小程序被删了、被杀毒软件隔离了，AI 工具也要照常干活，见 [AI 代理](features/agents.md)
- **挂着的请求**：请求由主程序拿着，最长能挂 11 分钟。现在等得最久的是 `ask_user`，10 分钟（`K/local_api/ask_store.rs:15`），留一点余量。登记通道时必须写好「没人答时回什么」，时限到了、插件被停用了就回它。插件换新时，没答完的带着原来的编号和到达时间重送。对方断开马上告诉插件，不再每 250 毫秒探一次（`K/agent_approval/server.rs:25`）
- **没答的请求存盘。** 主进程崩了重开，`fuyu relay` 带着原来的编号重新接上，插件接着答；等不到就按「没人答」回
- 旧端口照留：审批 47830、本机接口 39271、手机 47821。没重装的旧钩子和旧命令行还在用
- 预览版和旧版同时开着时，47830 一直归旧版：新钩子走 `fuyu relay`，不占它，所以能一家一家换。47821 跟着手机走，手机最后才接，见 [PRD「数据」](prd.md#数据)
- 现有：两份，583 行（1/4），都是一个请求开一条线程，重写成一份。在 `K/local_api/server.rs`、`K/agent_approval/server.rs`
- 谁用：AI 审批、各家代理的钩子、本机接口、手机远控、日历（网页登录）
- 三问：监听端口是系统接口；去掉「浮屿自己的」这层意思，谁都能挂

### 机器组 machine

**12. `process` 运行程序**

- 第 1 批：`run`（跑完给结果）、`which`、`login_env`（Mac 上拿终端里的 PATH）、`list`、`info`（路径、参数、环境变量、父进程、tty）。订阅：`watch_exit`
- 已做：`keep`、`kept`、`lines`、`let_go` 和订阅 `said`（一直开着的程序，逐行给输出，最后给退出码）。按插件和名字认，插件重启、换新都不断；停用插件、浮屿退出或崩溃时连子孙一起结束
- 以后：常驻程序运行中再送输入（现在只能启动时用 `input` 送一次）、按原始字节收发、`kill`、`ports`（在听哪个本机端口）
- `run` 有时限和输出上限，按系统编码转成文字。常驻程序一行最多 8 KB，每秒最多 500 行，再快就让它等；程序退出后剩下的照样按这个快慢读完，管道 2 秒没东西或者满一分钟才收尾，满一分钟还没读完的标 `truncated`；Windows 上认得 npx 这类 `.cmd`
- 现有：进程一族 932 行照搬（0/0）。其中 `P/win32/process_memory.rs` 100 行只有微信那个插件用，先不搬。上层乱：42 个文件里 54 处起程序，各写各的超时和收尾，合成一套。在 `P/{win32,macos}/{job,process,process_env,process_times,process_tree}.rs`、`P/macos/proc_info.rs`、`P/win32/ansi.rs`
- 接口：Win 作业对象、`NtQueryInformationProcess`；Mac 进程组、libproc、sysctl
- 谁用：AI 会话、额度、终端、动作、SSH 隧道、cc-connect
- 三问：系统接口

**13. `sysinfo` 系统状态**

- 已做：`base`（处理器和每核、内存、网速、温度、电脑名）、`gpu`、`top_programs`（按程序合好，只给前几名）、`disk`（只有系统盘）、`battery`，订阅 `displays_awake`（屏幕亮着没有）。没人问就不采样，不起任何子进程
- 插件页看每个插件用多少，靠沙箱自己数，不靠它
- 以后：别的盘、磁盘读写速度
- 不做：「释放内存」。`P/win32/memory_trim.rs` 171 行不搬
- 现有：读数 450 行照搬（含上面不搬的 171 行），合并和估算 785 行改（3/0）。显卡、温度、磁盘读写、每个程序的 CPU 在 Rust 里没有，新写。在 `P/{win32,macos}/system_stats.rs`、`K/system_widgets/`
- 接口：Win `NtQuerySystemInformation`（每核和进程表）、`GetIfTable2`、PDH（显卡引擎、温区）、NVML、WMI（LibreHardwareMonitor 的传感器）；Mac `host_statistics`、IORegistry
- 谁用：系统监控、设备和电量、首次引导、主程序更新
- 三问：系统接口

**14. `device` 设备**

- 第 1 批：`in_use`（谁在用麦克风和摄像头）、`caps_lock`、`num_lock`。订阅：这三样变了
- 以后：`drives`、`eject`、`bluetooth`、`batteries`、`radios`、`set_radio`、`hid_request`（往 HID 设备发一段、等一段）。订阅：耳机、蓝牙、磁盘插拔，电量变了或越过某个值。活数据：电量
- 现有：读数 1,230 行照搬，1,593 行改，调度 582 行重写（12/3）。磁盘插拔和推出没有，新写。在 `K/device_events/`、`K/device_use/`、`K/caps_lock/`、`P/logitech/`、`P/{win32,macos}/ble_battery.rs`
- 接口：Win 设备节点、蓝牙 GATT、`Radio`、注册表，新加 `WM_DEVICECHANGE`；Mac IOBluetooth、CoreBluetooth、IOKit、CoreMediaIO，新加 DiskArbitration
- 谁用：系统提示、设备和电量、外部存储
- 三问：系统接口。蓝牙一步最多等 3 秒、一轮 10 秒（`P/win32/ble_battery.rs:17`）

**15. `power` 电源和离开**

- 第 1 批：`is_locked`。订阅：睡了、醒了、锁屏、解锁
- 以后：`keep_awake`（拿着、放开）、`sleep`、`lock`、`display_off`、`idle`、`low_power`。订阅：离开了、回来了（多久没动算离开由插件说；第 3 批，推送到手机要用：人离开了才推）、省电模式、显示器睡了、显示器醒了、插上电源、拔下电源
- **显示器睡醒单独一路**：电脑没睡、屏幕黑了，插件也该停下取数。代码现成（`K/system/displays_awake.rs`）。插拔电源现在是设备那边轮询顺手告诉防睡眠的（`K/device_events/mod.rs:355`），改成谁要谁订
- 现有：200 行照搬，852 行改（18/4）。在 `P/{win32,macos}/{power,power_actions,keep_awake,session}.rs`、`K/system/power_mode.rs`
- 接口：Win `SetThreadExecutionState`、`RegisterPowerSettingNotification`、WTS；Mac IOPMAssertion、CGSession、CGEventSource
- 谁用：计时、防睡眠、日历、消息、推送到手机、健康提醒、系统监控、设备和电量
- 三问：系统接口

**16. `secrets` 密钥**

- 第 1 批：`get`、`set`、`remove`、`list`
- 以后：`read_other`（别的程序存的，能说「不许弹框」）、`unprotect`（解开 Win 的 DPAPI）、`approval_status`（Mac：自己的条目有哪几条还没授权，查的时候不弹框）、`approve`（Mac：逐条请系统弹框，弹之前先报是哪一条、做什么用）、`confirm_user`（指纹、面容，第 4 批）
- **`confirm_user` 有人在用**：市场上的「2FA 验证码」（`@abramovathekla621/authenticator`）。旧版只有 Mac 做了，Windows 回 `unsupported`。一次只弹一个框，最长等 60 秒（`S/macos/biometrics.rs:18`）
- **`approval_status` 和 `approve`** 给设置「通用」页的「钥匙串」一行用，和 `os-permission` 合起来就是 Mac 上「还缺哪些授权」。改条目的显示名也照搬（`S/system/keychain_access.rs`）
- 默认只看得到自己的。读别的插件的要写明全名，不弹框，只防误读。「没有」和「读不出」分得开，读不出绝不当成没有
- 上限照旧：每个插件 32 条、名字 64、值 8,192（`K/plugin_kernel/secrets.rs:13`）。Mac 列不出钥匙串，名字清单 `plugin-secrets.json` 要留着，卸载靠它
- 现有：412 行照搬，926 行改（5/0）。15 个文件里 20 处各开各的凭据条目，合成一处；长令牌自动分段，Win 一条最多 2,560 字节。在 `P/macos/keychain.rs`、`P/win32/{credentials,dpapi}.rs`、`{K,S}/system/keychain_access.rs`、`K/plugin_kernel/secrets.rs`、`S/plugin_kernel/biometrics.rs`、`S/macos/biometrics.rs`
- 接口：Win 凭据管理器、DPAPI；Mac 钥匙串、LocalAuthentication
- 谁用：AI 服务、邮件、日历、同步、图床、额度、手机远控
- 三问：系统接口

### 桌面组 desktop

**17. `apps` 别的程序**：和 `windows` 分开，因为启动台、消息、音乐只关心程序，不关心窗口。

- 第 1 批：`front`、`info`（名字、版本、路径、图标编号）。订阅：前台程序换了
- 以后：`installed`、`running`、`launch`、`activate`、`quit`、`is_browser`、`click_tray_icon`（点一下某个程序的托盘图标，只有 Windows）。订阅：装了或卸了
- 现有：464 行照搬，590 行改（3/0）。已装列表没有：启动台只扫开始菜单的快捷方式，商店应用搜不到。新写。托盘那段从 `S/qq_notifications/launcher.rs` 搬，现在是挨个试 2–256 号图标。在 `P/macos/apps.rs`、`P/win32/app_activation.rs`、`{K,S}/system/foreground_app.rs`、`K/system/browsers.rs`
- 接口：Win `IApplicationActivationManager`，新加 `shell:AppsFolder`；Mac NSWorkspace、LaunchServices
- 谁用：剪贴板（来源和排除名单）、截图、音乐、消息、启动台、手机远控
- 三问：系统接口

**18. `windows` 别的程序的窗口**

- 第 1 批：`list`、`front`、`focus`。订阅：前台窗口、哪块屏被占满
- 已做：`place`（把窗口摆到哪、多大，一次做完；收和 `list` 一样的坐标，Windows 是物理像素、Mac 是点）
- 以后：`minimize`、`show_desktop`、`console_of`（命令行程序在哪个窗口哪个标签）。订阅：`flash`（任务栏闪了，说是哪个程序）
- `place` 自己处理看不见的边、最大化和最小化要先还原、换了缩放再摆一次；不抢焦点、不改层级，浮屿自己的窗口不给摆。逻辑坐标由插件换算。`console_of` 要临时改标题去找，最多等 900 毫秒（`K/agent_status/wt_focus.rs:8`），主程序保证改回来
- 现有：125 行照搬，2,689 行改（7/1）。全屏判断 529 行带 735 行测试，是踩坑攒出来的，别重写。在 `P/win32/window.rs`、`P/fullscreen_match.rs`、`S/{win32,macos}/managed_windows.rs`、`S/wechat_reminders/shell_hub.rs`
- 接口：Win `EnumWindows`、DWM、`RegisterShellHookWindow`；Mac CGWindowList、辅助功能、没公开的桌面空间接口
- 谁用：岛的全屏让位、AI 会话、截图、消息、分屏
- 三问：系统接口

**19. `accessibility` 读别的程序的界面、点控件**

- 第 1 批：`focused`（现在的焦点是什么控件、是不是密码框）
- 以后：`tree`、`find`（按角色、名字、编号、网址）、`act`（按、填、展开、选中）。订阅：某个控件变了
- `find` 和 `act` 能一次调用做完：找到就点，不来回跨进程。`focused` 只说是不是密码框，不给里面的字；现在只有 Windows 做了（`S/caps_lock/mod.rs`），Mac 新写
- 现有：269 行照搬，1,353 行改（2/0）。另有 834 行写死了 Orca、浏览器链接、终端标签的找法，改成插件里的查询。在 `S/{win32,macos}/desktop_ax.rs`、`P/macos/accessibility.rs`、`P/win32/uia_list.rs`、`K/computer_control/`
- 接口：Win UI Automation；Mac AXUIElement
- 谁用：系统提示（密码框里开着大写）、终端（跳标签）、Claude Code（往桌面版发消息）、截图（认控件）、手机远控
- 三问：系统接口。固定一条线程，一次最多等 1 秒（初定）

### 输入组 input

**20. `input` 键鼠**

- 第 1 批：`paste`
- 以后：`type_text`、`key`（也用来关掉大写锁定）、`mouse_move`、`click`、`scroll`、`key_state`。订阅：鼠标进出某块区域。活数据：指针位置
- **`paste` 要写四样**：
  1. 贴什么：文字、图片编号或文件；或者逐字打，最多 2,000 字。写明贴完是留在剪贴板里，还是放回原来的
  2. 目标是终端时换成什么，可以不写。例如图片改贴它的路径，分成几行的命令并成一行
  3. 弹窗要不要留着。用户把弹窗固定住时留着
  4. 贴完要不要按回车
- **一步做完**：藏弹窗、切回刚才的窗口、等一下（Win 70、Mac 120、远程桌面 350 毫秒）、发粘贴键、按回车。按回车前再看一次锁没锁屏、还是不是那个窗口
- **藏弹窗和「刚才的窗口」是外壳的事。** 外壳启动时递给 `system/input` 一个入口，做法和第 2 节第 10 条「到主线程去做」一样，所以这一组不用认识外壳
- **结果六种，别处照这里写**：贴了、没有目标、Mac 没授权、目标是管理员窗口、锁屏了、焦点跑了。没贴成时，说好要留着的内容还在剪贴板里，用户能自己按。用户关了「自动粘贴」时，插件只写剪贴板，不调它
- 终端和远程桌面的程序名单跟着它走（`S/clipboard_history/popup_place.rs:17`、`:40`），插件不用知道对方是不是终端
- 现有：发键发鼠标 555 行照搬；盯鼠标 241 行改、429 行重写，一大半是授权（5/1）。`paste` 的流程在 `S/clipboard_history/{popup,popup_macos}.rs` 和 `S/agent_status/paste_submit.rs`，两份合一份，没算进行数。在 `S/{win32,macos}/input.rs`、`{K,S}/plugin_kernel/pointer_monitor.rs`
- 接口：Win `SendInput`；Mac CGEvent
- 谁用：剪贴板、终端、常用短语、动作、手机远控；岛自己的贴边和悬停
- 三问：系统接口

**21. `hotkey` 全局快捷键**

- 第 1 批：`register`（可以写「强制接管」）、`unregister`、`conflicts`、`record`（设置里录键）、`grab`（临时占住 Esc）。事件：按下、松开
- 以后：小键盘数字、单按 PrintScreen 这两种键
- **强制接管**给 Win+V 和 PrintScreen 用：低级键盘钩子吞掉 V，再补发一个空键，开始菜单就不弹（`S/win32/win_key_hook.rs:30`）。接管、录键共用一条线程
- 审批的键只在卡片能点时占着，点完就还
- 现有：同一件事写了 11 份，21 个文件 2,767 行，Windows 上 11 个隐藏窗口各一条线程，重写成一份。解析和钩子 702 行留用（全部合计 95/13）。在 `S/timer/hotkey.rs`、`S/translation/hotkey.rs`、`S/screenshot/hotkeys.rs`、`S/plugin_kernel/keybindings.rs`、`S/win32/win_key_hook.rs`、`P/macos/hotkeys.rs` 等
- 接口：Win `RegisterHotKey` 和键盘钩子；Mac `global-hotkey` 库
- 谁用：剪贴板、审批、计时、截图、翻译、待办
- 三问：系统接口

**22. `clipboard` 剪贴板**：读写系统剪贴板。历史是插件的 `clipboard-history/v1`，两回事。

- 第 1 批：`read`、`write`（可以标「这次别记」）、`formats`、`owner`（谁写的）、`borrow`（先存下原内容，用完放回，期间的变化不发给任何人）。订阅：`watch`（从第几号起）
- 以后：`clear`
- **不漏**：
  1. 一条线程只干一件事：收到变化马上读，编号，放进缓冲。压图、缩略图换别的线程。
  2. 谁要听写在插件清单里。主程序一启动就按清单听，不等插件起来。
  3. 缓冲留最近 10 分钟，最多 64 条、64 MB（初定），也存一份在本机。插件起来时报「上次收到第几号」，从那里补发；主进程崩了重开也接得上。
  4. 密码管理器标了「别记」的，当场带标记发，不进缓冲、不落盘、不补发。
  5. 主程序替谁写的，事件里写明是谁。不再像现在这样停记 800 毫秒。
- 已知限制：Mac 没有变化通知，每 0.4 秒看一次（`S/clipboard_history/listener_macos.rs:9`），这中间连着复制两次，前一次一定漏
- 现有：629 行照搬，560 行改，Win 的监听和快捷键挤在一个窗口里，158 行重写（5/2）。在 `P/win32/clipboard.rs`、`P/macos/{pasteboard,pasteboard_contents}.rs`、`P/clipboard_gate.rs`、`S/clipboard_history/{clipboard_io,listener}.rs`
- 接口：Win `AddClipboardFormatListener`；Mac NSPasteboard
- 谁用：剪贴板历史、翻译、截图、文件中转、同步、图床
- 三问：系统接口。Mac 上同一时间只许一条线程碰它，现有的闸门是修崩溃加的

**23. `selection` 选中的文字**

- 第 1 批：`get`。第 1 批的 8 个插件都不用，但命令「按下时先取好选中的文字」要它，排在第 1 批最后
- 回五种结果：有字、没选、对方是管理员窗口、原来的剪贴板没存好所以没去复制、上一次还没做完。密码框不读
- 第四种是怕弄丢用户原来复制的东西：存不下来，或存了超过 0.8 秒，就不发复制键（`S/translation/selection.rs:28`、`:383`）
- 现有：1,406 行，基本整块搬（2/1）。Win 先模拟复制再把剪贴板放回去，Mac 先问界面接口。时钟和剪贴板能换成假的测，是质量最好的一块。在 `S/translation/{selection,selection_clipboard,selection_target,selection_lane}.rs`、`P/win32/uia_selection.rs`
- 接口：Win UI Automation 加 Ctrl+C；Mac 辅助功能加 ⌘C
- 谁用：翻译、划词，和「先取好选中的文字」的命令
- 三问：系统接口。每 40 毫秒盯一次剪贴板，1.75 秒内晚到的复制也管（`S/translation/selection.rs:26`、`:36`），隔进程会慢

### 系统集成组 integration

**24. `shell-integration` 和系统接上**

- 第 1 批：`open`（打开网址或文件）、`url_scheme`、`file_types`（登记打开方式；Windows 上会改掉默认程序的后缀不登记，D301）、`hide_system_osd`（藏系统自带的音量条，只有 Windows）
- 以后：`reveal`、`open_with`、`share`、`preview`、`autostart`、`context_menu`、`registry_read`、`registry_write`（Mac 回 `unsupported`）。订阅：注册表变了
- 现有：375 行照搬，2,479 行改（18/4）。写过哪些注册表已有台账，并进还原单。开机自启的值名 `Fuyu` 不变。在 `K/shell_integration/`、`K/system/startup.rs`、`P/win32/{registry,registry_watch,share,native_osd}.rs`、`S/macos/{share,quick_look}.rs`
- 接口：Win 注册表、`DataTransferManager`、窗口事件钩子；Mac SMAppService、NSSharingServicePicker、QLPreviewPanel
- 谁用：GitHub 问题、系统提示、启动和深链、文件中转、右键菜单、开机自启
- 三问：系统接口

**25. `notify` 通知**

- 第 1 批：`show`（标题、正文、按钮、图）、`update`、`close`、`quiet_state`（勿扰、锁屏藏不藏内容）。事件：点了哪个按钮
- 以后，都是订阅：`others`（别的程序发的通知）、`badges`（程序坞角标）
- `others` 主程序只问一路，分给所有要听的插件。来源的程序编号、验证码怎么认，归插件
- 现有：发通知写了三套，534 行重写成一套；Mac 那份 453 行改；读别人的通知和角标 318 行照搬、882 行改（16/2）。在 `P/macos/notifications.rs`、`S/toast_notifications/`、`S/macos/dock_badges.rs`、`S/plugin_kernel/notifications.rs`、`S/system/agent_notifications.rs`
- 接口：Win Toast、`UserNotificationListener`（每秒问一次，申请许可要在主线程，`S/toast_notifications/access.rs`）；Mac UserNotifications，角标走辅助功能（每 3 秒）
- 谁用：安全模式、会话提醒、岛关着时的横幅、主程序更新；读别人的：消息
- 三问：系统接口。Mac 读不到别的程序的通知正文

**26. `appearance` 外观**

- 第 1 批：`theme`、`accent`、`locale`。订阅：这些变了。试点插件不用，是外壳画界面要的
- 以后：`wallpaper`、`fonts`（系统里装了哪些字体）
- 从文件加载字体不在这里：导入和名单归 `app/market`，加载归 `app/kit`
- 不给 Windows 的「文本大小」：界面字号不跟它走，和旧版一样，见[平台那份](features/platform.md)
- 现有：743 行，几乎都要改（2/2）。Mac 读壁纸没做。在 `K/wallpaper/`、`K/custom_fonts/`、`P/win32/wallpaper.rs`、`P/macos/appearance.rs`、`K/system/accent_color.rs`
- 接口：Win 注册表、`IDesktopWallpaper`；Mac NSColor；字体用 `fontdb` 库。深浅色由外壳从 GPUI 转过来
- 谁用：外壳、桌面组件画布、主题、自定义字体
- 三问：系统接口

**27. `dialog` 系统对话框**

- 第 1 批：不要
- 以后，第 2 批起：`open_files`、`open_folder`、`save_file`、`message`、`confirm`
- 现有：靠 Tauri 的对话框插件。新写，用 GPUI 0.3 自带的选文件接口。契约放这里，实现放 `app/shell/ui`：要挂在窗口上，也要用 GPUI
- 谁用：截图另存、歌词、剪贴板导出导入、换家目录、邮件附件、主题和字体、备份和配置包、同步文件夹
- 三问：系统接口

### 画面组 capture

**28. `screen` 屏幕**

- 第 1 批：`displays`、`brightness`、`set_brightness`、`capture`（整屏、区域、窗口）、`pixel`、`targets`（窗口和控件的边框）。订阅：屏幕增减、亮度。活数据：亮度。后三个方法是「屏幕选区」组件要的
- 以后：`capture_scrolling`（分段，自己滚、抓、拼，报进度和小预览）、`record`（开始、暂停、停）。活数据：录了多久
- `record` 自己管收尾：磁盘快满、屏幕拔了、电脑睡眠、麦克风没了，都把文件写完整。主程序退出时等它写完
- 现有：4,250 行照搬，702 行改（4/6）。多屏、HDR、独占全屏都处理过，和 Tauri 几乎没关系。滚动截图的循环在 `S/screenshot/long.rs`，每 45 毫秒一次，没算进行数。在 `P/win32/{graphics_capture,video_writer}.rs`、`P/macos/{screen_stream,asset_writer}.rs`、`K/recording/`、`S/screenshot/{capture,hdr,targets}.rs`、`S/macos/screen_capture.rs`
- 接口：Win GDI、WGC、Direct3D 11、Media Foundation、WMI、DDC/CI；Mac ScreenCaptureKit、AVAssetWriter、没公开的 DisplayServices
- 谁用：系统提示、屏幕选区、截图、录屏、翻译
- 三问：系统接口，一块 4K 画面 33 MB。**`record` 放助手进程**，崩了不连累主程序

**29. `video` 视频**

- 第 1 批：不要
- 以后：`info`（时长、大小）、`trim`（分段）、`to_gif`（分段）、`frame`（某一刻的一帧）
- 现有：Win 剪辑和转 GIF 679 行照搬（0/3）；Mac 要用户自己装 ffmpeg，87 行重写成系统接口。剪完的码率现在固定按 1080p 算，改成按原片。在 `P/win32/video_trim.rs`、`K/recording/{gif,trim,trim_macos}.rs`
- 接口：Win Media Foundation；Mac AVFoundation（新）
- 谁用：录屏；文件中转以后也用得上
- 三问：重计算。**放助手进程**，干完就退

### 图片组 image

**30. `image` 图片**

- 第 1 批：`info`、`run`（一串步骤一次做完：裁剪、缩放、旋转、打码、模糊、加边、阴影、拼接、编码）、`thumbnail`、`icon_of`（程序或文件的图标）
- 以后：`palette`（主色）
- `thumbnail` 按显示大小解开，按路径缓存。存图、标注导出都走 `run`
- 现有：868 行照搬，619 行改（0/0）。在 `K/screenshot/{picture,beautify,window_shadow,stitch}.rs`、`K/file_shelf/{convert,thumbnail}.rs`、`P/{win32,macos}/icon.rs`
- 接口：图标 Win Shell、Mac NSWorkspace；其余纯计算
- 谁用：剪贴板、截图、贴图、音乐（封面）、启动台、文件中转、每日笔记
- 三问：重计算。解开超过 128 MB 的图直接拒（现在剪贴板的上限，`S/clipboard_history/bitmap.rs:6`）

**31. `ocr` 识字**

- 第 1 批：`read_qr`（剪贴板认二维码）、`recognize`（给编号加范围，回排好的段落和每个字的位置）
- 以后：`languages`
- `recognize` 不能晚：剪贴板默认给每张图识字，图里的密钥靠它才能打码
- 现有：671 行照搬，350 行改（0/0）。在 `S/win32/{ocr,ocr_worker}.rs`、`P/macos/{ocr,ocr_worker}.rs`、`K/ocr_language/`、`S/screenshot/{ocr_layout,qr}.rs`
- 接口：Win `Windows.Media.Ocr`；Mac Vision
- 谁用：剪贴板、截图、贴图、翻译、快问
- 三问：系统接口。**`recognize` 放助手进程**：现在两边就是短命子进程，退出才把模型内存还掉

### 声音组 sound

**32. `audio` 声音**

- 第 1 批：`play`（能同时放几个、循环）、`stop`、`volume`、`set_volume`、`mute`。订阅：音量、静音。活数据：音量、静音
- 以后：`record`（麦克风、系统声音，换设备自动接上）、`outputs`、`set_output`、`sessions`（谁在出声）。订阅：输出设备变了。活数据：声音大小
- 现有：1,868 行照搬，866 行改（3/2）。放声音 180 行重写：一次只能放一个，不能循环，也没有停。在 `P/win32/{audio,audio_capture,audio_outputs,sound}.rs`、`P/macos/{audio,audio_devices,microphone,sound}.rs`、`K/system_levels/`
- 接口：Win WASAPI、没公开的 `IPolicyConfig`；Mac CoreAudio、AVAudioEngine
- 谁用：系统提示、计时、会话提醒、音乐、语音输入、录屏
- 三问：系统接口

**33. `media-session` 正在放的歌**：叫这个名字，是因为音乐插件提供的服务已经叫 `media/v1`。

- 第 1 批：不要
- 以后：`sessions`、`now`、`artwork`（回编号）、`play_pause`、`next`、`previous`、`seek`、`shuffle`、`repeat`。订阅：换歌、暂停。活数据：播放进度
- 现有：1,691 行照搬，2,173 行改（13/3），断线重连写得细。播放器名字表和按窗口标题猜歌 964 行给音乐插件。在 `P/win32/media_session.rs`、`P/macos/{mediaremote,media_applescript}.rs`、`K/media_control/`
- 接口：Win 系统媒体会话；Mac 用随包的 MediaRemoteAdapter 小框架（Objective-C），由系统自带的 perl 加载，读不到再用 AppleScript
- 谁用：音乐、歌词、日历
- 三问：系统接口。Mac 上本来就有一个 perl 小进程，照旧

**34. `speech` 语音识别**

- 第 1 批：不要
- 以后：`status`、`install_engine`（装识别库，报进度，能取消）、`prepare`（先加载好等着）、`dictate`（分段：正在听、识别中、出字；能停能取消）、`transcribe`（给录音编号）、`unload`。除了装识别库，都要给模型文件夹
- **`dictate` 一次调用从录到出字**：主程序用 `audio` 录，说完把录音交给助手进程识别，插件不碰声音。为什么不在助手进程里录，见[截图和 AI](features/capture-ai.md)
- **`prepare`**：开始录音时主程序自己就会叫它，插件也能提前叫。实测加载 1–3 秒、识别 0.1–1 秒（`docs/tasks/0-archive/C/C80.md`），现在是说完才加载
- **识别库归主程序**：地址、校验值，版本锁死 2.0.1（`src/desktop/tauri/crates/sherpa-runtime/src/lib.rs:17`），因为数据结构照那一版写死。**模型归插件**：地址、大小、校验值写在插件里，用 `net.download` 下、`archive.extract` 解
- 现有：`sherpa-runtime` 346 行照搬，装载和卸载 238 行改（1/1）；下载和模型清单 292 行给插件。在 `K/voice_input/{engine,model}.rs`
- 接口：不用系统的，加载下载来的 sherpa-onnx 动态库
- 谁用：语音输入。快问要听写，调语音插件的 `dictation/v1`
- 三问：重计算，模型解压后约 230 MB。**放助手进程**，闲 2 分钟退。现在是装在主进程里的

## 4. 活数据有哪几路

没有一个看得见的组件绑着它，主程序就停采。插件只在「事情变了」或「越过某个值」时被叫醒。滑块可以双向绑：拖的时候主程序直接改，松手才告诉插件一次。

| 哪一路 | 归谁 | 怎么来 | 批 |
|---|---|---|---|
| 现在时间、倒计时 | `timer` | 主程序的时钟 | 1 |
| 音量、静音 | `audio` | 两个系统变了都会说；登记不上才每 100 毫秒读一次 | 1 |
| 亮度 | `screen` | 每 400 毫秒读一次，20 秒没变改成 1 秒 | 1 |
| 声音大小 | `audio` | 主程序采样 | 以后 |
| 播放进度 | `media-session` | 系统只在换歌、暂停、拖动时报一次，中间按时钟推算 | 以后 |
| CPU、内存、网速 | `sysinfo` | 插件自己定时问，没人问不读 | 已做 |
| 电量 | `device` | 定时读 | 以后 |
| 录了多久 | `screen` | 录屏的助手进程报 | 以后 |
| 指针位置 | `input` | 有人绑才看 | 以后 |

哪个组件来画，见[界面组件](view-components.md)。读一次的间隔出自 `K/system_levels/mod.rs:23`–`26`。

## 5. 不归系统能力的

**功能提过、但落在别处的：**

| 要的东西 | 去哪 | 为什么 |
|---|---|---|
| 还原单 | `app/kernel` | 插件没起来也要能照单撤 |
| 临时实例：同一个插件临时再开一份，只跑一件事，跑完就扔 | `app/sandbox` | 和插件怎么跑绑在一起，不是系统接口。用户写的正则、大份导入、同步合并用它 |
| 每个插件用了多少内存和时间 | `app/sandbox` | 引擎自己数得准 |
| 命令写明「先取选中的文字再开岛」「先让岛拿到焦点」；「某个文件夹在才启动」 | `app/kernel` | 是启停和命令的规则 |
| 插件的设置、小存储、日志，快捷键冲突归谁 | `app/kernel` | 和插件启停绑在一起 |
| 装了哪些主题、字体、音效、宠物；字体的导入；整份快照和恢复 | `app/market` | 和插件包走同一个市场，系统接口一问过不了 |
| 把字体文件加载进来、设置的声明表单 | `app/kit` | 只有画界面的要用 |
| 插件动过什么的流水、日志 | `app/kernel` | 各个能力只管报，记在一处 |
| 主进程崩了再拉起来 | `app/sandbox` | 由插件进程来拉 |
| 到点单怎么弹和合并；不抢焦点的弹窗；贴图小窗；桌面层窗口；任务栏空位；拖文件进出；全屏选区窗 | `app/shell` | 有界面，见[外壳](shell-framework.md) |
| 图片标注、歌词跟唱、二维码画图、会走的时间、输入框「每个字都送」 | `app/kit` | 是组件，见[界面组件](view-components.md)。标注怎么算像素也在这里；`app/render` 只把界面树接到组件上 |
| Mac 的几样：切桌面时的扫光和「桌面 N」、应用菜单（编辑、窗口、关于）、误按 ⌘Q 要再按一次 | `app/shell` 的 `native` 和 `ui` | 都是浮屿自己的窗口和菜单，别的插件用不上 |
| 读旧版的网页存储，把旧文件分给各插件 | `app/migrate` | 只搬一次，见[从旧版搬数据](features/platform.md#从旧版搬数据migrate) |
| 改别人的配置、保住注释；农历；认密钥 | `sdk/libs` | 纯计算，插件自己算得动 |

**现有代码里分出去的：**

| 东西 | 去哪 | 为什么 |
|---|---|---|
| 播放器名字表、按标题猜歌（964 行） | 音乐插件 | 业务知识 |
| 选 Orca 工作区、点浏览器链接、切终端标签（834 行） | 终端插件，用 `accessibility` 查 | 写死了别家的界面 |
| 什么时候防睡眠（636 行）、半屏怎么排（340 行） | 各自的插件 | 是规则，不是系统接口 |
| 语音模型清单和下载（292 行） | 语音插件 | 业务 |

**还原单分两种。** 插件调能力时写明是哪种：

| 哪种 | 什么时候撤 | 例子 |
|---|---|---|
| 临时的 | 插件停用、连着崩溃被停掉、主程序退出或重启后 | 藏系统音量条、临时改的窗口标题 |
| 长期的 | 停用、卸载插件，卸载浮屿 | 装进别家配置的钩子、注册表里的打开方式、开机自启 |

撤的时候没有插件在跑，所以单子上写的是主程序看得懂的几种撤法：删掉这个标记块、删掉这几项、写回原值。主程序和插件用 `sdk/libs` 里同一份算法。旧版也有两份这样的记录：`K/system_levels/native_osd_state.rs:17` 的 `native-osd-state.json`，和 `K/shell_integration/ledger.rs` 的台账。

**微信联系人和内容先不管。** 它是单独一个插件，默认不装，放第 4 批（[细节](features/media-messages.md)）。它要改微信进程内存里的一个字节（`S/wechat_reminders/gate.rs`），还要在大文件里找一串字节、藏别的程序的任务栏按钮。这三样目前只有它一家用，过不了第三问，到第 4 批再加；现在的 `windows` 里也没有藏任务栏按钮这一项。

## 6. 开发包给什么替代

右栏带「建议」的，[M0 第 8 样](../history/rust-rewrite-m0-spikes.md)做完才算数。

插件编成 `wasm32-wasip1`。标准库的取时间、随机数、打印、读文件，在这个目标上会变成几个导入函数，插件进程接住就能用。小样用的是 `wasm32-wasip2`，最后用哪个也由那一样定。

| 平时用的 | 在沙箱里会怎样 | 开发包给什么 |
|---|---|---|
| `std::time`、`rand`、`uuid`、`HashMap`、`println!`、`env::var` | 小样里没接，用不了 | 建议插件进程接住这几个不用等的函数，原样能用，M0 定。一批消息里时间不走，不能用循环等 |
| `std::fs` | 同上 | 建议也做成原样能用，M0 定，见下 |
| `tokio::fs` | 编不过（tokio 直接报错） | `fuyu::fs`，函数名一样 |
| `tokio::process::Command` | 编不过 | `fuyu::process::Command`，`arg`、`stdin`、`spawn`、`output` 一样 |
| `reqwest` | 编不过，或者去找浏览器的接口 | `fuyu::http`，`Client::new().post().json().send().await` 一样，多一个 `save_to(路径)` |
| `rusqlite` | 能编，但要 C 工具链，且慢 | `fuyu::db`，`params![]`、`query_map(…, \|row\| row.get(0))` 一样，多 `.await` |
| `tokio::net`、`rustls`、`tokio-tungstenite` | 没有套接字，`tokio` 的联网部分编不过 | `fuyu::net` 的 `TcpStream`、`TlsStream`、`WebSocket`、`UdpSocket`，实现标准的异步读写，别的异步协议库能接在上面 |
| `tokio::time::sleep`、`tokio::spawn` | 没有计时器 | `fuyu::time::{sleep, interval, timeout}`、`fuyu::spawn`；`tokio::sync` 原样用 |
| `chrono` | **不报错，`Local` 悄悄变成 UTC** | `fuyu::time::Local`，能直接放进 `DateTime<Local>` |
| `image` | 能编，慢，占内存 | `fuyu::image::open().crop().resize().save()`，攒成一串一次交给主程序 |
| `sha2`、`aes-gcm`、`argon2`、`zip` | 能编。小数据直接用 | 大的走 `fuyu::crypto`、`fuyu::archive` |
| `keyring`、`arboard`、`notify`、`sysinfo`、`dirs`、`open` | 没有系统接口 | `fuyu` 里同名的模块。`dirs` 启动时就带过来，不用等 |
| `std::thread` | 不能开线程 | 并发用 `fuyu::spawn`，重活用能力 |
| `serde`、`url`、`base64`、`quick-xml`、`regex`、`log` | 纯计算 | 原样用 |

**怎么让作者和 AI 不用重新学：**

- **名字也能不变。** 模板里写 `reqwest = { package = "fuyu-http" }`，代码照旧 `use reqwest::Client`。`rusqlite`、`keyring` 同理。
- **用错了马上告诉他换成什么。** 模板自带一份 `clippy.toml`，禁用 `std::thread::spawn`、`chrono::Local` 这类，提示里写替代的名字。
- **坑一，路径。** 沙箱里的标准库只认 `/`，`C:\Users\a.txt` 会被当成一个文件名，`parent()`、`join()` 都错。所以路径一进插件就换成正斜杠，给人看时再换回来。
- **坑二，本地时间。** `chrono::Local` 在这个目标上写死偏移 0（`chrono-0.4.45/src/offset/local/mod.rs`），中国用户差 8 小时。

**`std::fs` 为什么建议直接给。** 以前绕一圈主程序是为了管权限，现在不设权限，绕路没有好处了。内核里 `fs::` 出现 920 处、分在 222 个文件，直接给能少改很多。

- 代价：要写约 25 个函数（估），Windows 多盘符得自己处理。网络盘断线时这个插件会卡住，所以用户选的路径、U 盘和大文件仍走异步的 `fuyu::fs`。改别人的配置也必须走它，不然没有还原单。直接用 `std::fs` 动了自己文件夹以外的东西，插件进程也要报一声，好记流水。
- 小样不成也行：全用 `fuyu::fs`，名字一样，每处加 `.await`，函数一路改成 `async`。

## 7. 重计算放主程序，怎么表达

**为什么不能让插件自己算**：[小样](../../investigations/plugins/rust-plugin-kernel-spike.md)里解析再写出 2000 个数要 0.89 毫秒，来回约 16 KB，折算每秒 10–20 MB。一条消息最多执行约 10 亿条指令，约 0.7 秒。

拿一台重度使用的 Mac 的 `~/.claude/projects` 量过（只数大小，不看内容）：

| | 行 | 大小 |
|---|---|---|
| 全部，1,956 个文件 | 236 万 | 11.1 GB |
| 带用量的行 | 41 万（17%） | 1.46 GB |
| 只取其中 9 个字段（每 20 行抽 1 行算的） | 41 万 | 约 72 MB |

所以**「只把匹配的行交给插件」还不够**，照这样插件还要解析 1.46 GB，要一到两分半钟。要再加三条：只给几个字段、接着上次的位置读、结果直接进数据库。最长的一行有 4 MB，也不能整行塞进消息。

`scan.lines` 和 `scan.json` 这样表达，里面没有一个业务词：

- **哪些文件**：一份名单，或者「目录 + 通配 + 改动时间」。压缩的自动解开。
- **从哪开始**：每个文件上次读到的位置。文件被换掉或截短了，从头来并说明。
- **要哪些行**：几条规则。每条写必须都含哪些字、只看行首多少个字，还不够再加正则。
- **给我什么**：整行、行首 N 个字，或者 JSON 里的几个字段（写路径，如 `/message/usage/output_tokens`）。大字段可以当场解开 base64，存成编号。
- **给到哪**：一批批交给插件，一批最多 1 MB；或者给一条 `INSERT` 语句，直接写进插件自己的 SQLite。去重和按天汇总，插件再写一条 SQL。
- **回来的**：匹配上的是哪条规则，加每个文件下次从哪读。

| 重活 | 用哪个能力 | 怎么表达 |
|---|---|---|
| 扫日志、搜文件内容 | `scan` | 见上 |
| 盯着日志尾巴 | `scan.tail` | 文件一变就给新增的整行，长文字换编号 |
| 全文搜索 | `db` | SQLite 自带的全文搜索，三字一切，中文能搜；一两个字退回普通查找 |
| 压缩、解压 | `archive` | 进出都是路径或编号 |
| 算哈希 | `crypto.hash`；`net.download` 边下边算 | 给文件，回一串字 |
| 口令换钥匙、大块加解密 | `crypto` | 钥匙给编号，内容给文件 |
| 图片 | `image.run` | 一串步骤一次交，中间结果不回来 |
| 视频、录屏、识字、识音 | `video`、`screen`、`ocr`、`speech` | 助手进程里做，只回结果 |

会话文件每秒长多少、跟读要多少 CPU，见 [AI 代理一族](features/agents.md)。

## 8. 分成几个 crate

分 10 组。每组两个 crate：`sdk/system/<组>` 只有类型和方法名，带一份假实现，能编成 wasm；`app/system/<组>` 是实现，自己带一份 `CHECKLIST.md`，抄行为清单里归它的条目。再加一个 `app/system/all`，把它们都登记成服务，也是助手进程的入口。整棵目录见 [layout.md](layout.md)。

```text
src/fuyu/
├── sdk/system/              契约，MIT
│   └── base/ data/ net/ machine/ desktop/ input/ integration/ capture/ image/ sound/
└── app/system/              实现，AGPL
    ├── base/ … sound/       同样十组
    │   └── src/<能力>/      mod.rs · win.rs · mac.rs · tests.rs
    └── all/                 登记；助手进程入口
```

| 组 | 能力 | 搬来的行 | 新写（估） | 独占的重依赖 |
|---|---|---|---|---|
| base | blob、timer；消息线程、轮询、助手进程、谁开的归谁 | 1,249 | 1,700 | — |
| data | fs、scan、db、archive、crypto、text | 618 | 3,400 | SQLite（C） |
| net | net、http-server | 2,751 | 1,900 | reqwest、rustls（加密库是 C） |
| machine | process、sysinfo、device、power、secrets | 7,380 | 2,700 | hidapi（Mac 上是 C）、keyring |
| desktop | apps、windows、accessibility、os-permission | 5,490 | 1,300 | — |
| input | input、hotkey、clipboard、selection | 4,093 | 1,500 | global-hotkey、arboard |
| integration | shell-integration、notify、appearance、dialog | 5,250 | 1,150 | fontdb |
| capture | screen、video | 5,631 | 900 | gifski |
| image | image、ocr | 2,508 | 600 | image |
| sound | audio、media-session、speech | 7,182 | 1,100 | sherpa 动态库 |

- **先写契约，带假实现。** 插件和真实现能同时开工，互不等。
- **一组一个会话**，文件不交叉。改实现不会让插件重编，插件只认契约。
- **依赖只许往下**：base → machine → desktop → 其余；data、net 只靠 base；capture 在最上面，录屏要用 sound 的录音。`fuyu-platform` 里反着来的引用只有 7 处（machine 用 desktop 4 处、用 integration 2 处，desktop 用 integration 1 处）。注册表读取挪进 base，其余几个小函数换个地方，就断开了。
- **不碰 GPUI**，它的约 680 个依赖不会拖慢这 10 组。
- **data、net 不许碰主线程和窗口。** 现在先放主进程；以后量出来过管道太费，可以整块挪进插件进程。
- **按方法做，不按整个能力做。** 第 1 批的方法名都在第 3 节，先后看[先写哪些](#先写哪些)。
- **剪贴板那一节清单分给五家**（[效率清单](productivity.md)「5. 剪贴板」）：监听归 `clipboard`，贴回归 `input`，Win+V 归 `hotkey`，弹窗归外壳的弹窗底座，其余归剪贴板插件。

**不是 Rust 的有五样**：SQLite、联网用的加密库、Mac 上读外设电量的 hidapi（都是 C），语音识别 sherpa-onnx（C++，用到才下载，只在助手进程里），Mac 读正在放的歌用的小框架（Objective-C）。旧版都在用，没找到一样可靠的 Rust 库。用户 2026-12-23 定了都留，见 [PRD「你定的」](prd.md#你定的)。

## 9. 能复制多少，要重写多少

只看 `fuyu-platform` 和 `fuyu-kernel`：**照搬 15,255 行，改 16,165 行，推倒 1,632 行。** 快捷键、截图入口这些在 Tauri 外壳里，一起算是：

| 从哪来 | 看了多少行 | 照搬 | 改 | 重写 | 给外壳 | 给插件 | 不要了 |
|---|---|---|---|---|---|---|---|
| `fuyu-platform`，全部 | 19,841 | 10,726 | 4,527 | 380 | 1,298 | 834 | 2,076 |
| `fuyu-kernel`，碰系统的 115 个文件 | 19,842 | 4,529 | 11,638 | 1,252 | — | 2,423 | — |
| Tauri 外壳，碰系统的 87 个文件 | 14,115 | 1,819 | 7,850 | 4,066 | 380 | — | — |
| `fuyu-base`、`sherpa-runtime` | 1,297 | 1,063 | — | — | 234 | — | — |
| **合计** | **55,095** | **18,137** | **24,015** | **5,698** | **1,912** | **3,257** | **2,076** |

- `fuyu-kernel` 一共 148,277 行，其余约 12.8 万行是功能本身，归各个插件，不在这里算。
- 照搬里有 271 行按后来的决定先不搬：释放内存 171 行，读写别的进程内存 100 行。没从合计里减。
- 「不要了」里约 1,460 行是 `P/win32/passive_click/`，剪贴板弹窗不抢焦点时替它收点击的鼠标钩子；其余是网页窗口那几个文件和模块清单。这套钩子先不搬：试过 GPUI 的弹窗自己收不到点击，再搬进 `app/shell/native`，不进系统能力。
- 能跟着搬的测试约 5,900 行。

**怎么估的：**

1. 脚本去掉测试文件和文件里的测试块，逐个文件数行、数全局变量、数起线程的地方。`fuyu-platform` 含测试 25,013 行，去掉是 19,841 行。
2. 每个文件判一个去处。照搬的条件：没有 Tauri，没有业务词，没有跨功能的全局变量。用脚本复查过，剩下的都是无害的缓存、锁和干完就退的线程。
3. 主要的几十个文件读过，其余看函数名、全局变量、线程和引用。判断误差大约两成。
4. 新写的约 1.6 万行按方法数估：一个方法 20–60 行，两个系统各写一遍的翻倍。上下可能差一半。不含契约里的类型和开发包。
5. 2026-12-23 在 `1493e86c2` 上把脚本重跑了一遍，上表数字没变。

## 10. 没核实的

- 插件进程直接给 `std::fs`、时间、随机数、打印，都没试过；`wasm32-wasip1` 也没编过。第 6 节的表是看各库源码和 Rust 的规则得出的，没有真去编。
- 每秒 10–20 MB 是按小样的一组数折算的，真日志没跑过，M0 要量。扫日志的数字来自一台重度使用的 Mac，普通用户会小很多。
- Mac 上助手进程录屏，系统把授权算在谁头上，要不要重新点一次。
- 新程序去读旧版存的钥匙串条目，弹不弹框。没试，因为会弹窗。
- `fuyu relay` 放在带空格、带中文的路径下，Git Bash、PowerShell、cmd 能不能用同一行跑；主进程重开以后它接不接得回来。
- 显卡、温度用 PDH 和 NVML 读，和现在 PowerShell 的数对不对得上。
- Windows 上按名字找文件，没装 Everything 时用什么。
- 长期开着写的文件，Windows 会不会晚报变化。会的话 `fs.watch` 和 `scan.tail` 要加一道定时补看。
