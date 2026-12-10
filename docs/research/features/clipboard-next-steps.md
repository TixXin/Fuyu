# 剪贴板下一步（第四轮调研）

> 日期：2026-12-05。问题：剪贴板功能接下来该怎么继续完善、扩展、优化？全网调研同类软件、AI 与智能体、平台 API 与隐私、存储与性能、用户反馈，先出报告。范围：竞品官网和更新日志（Paste、Raycast、Alfred、PowerToys Advanced Paste、ClipBook、Clipbara 等）；GitHub（`gh search repos clipboard --created ">2025-06-01" --sort stars`、`gh search repos "clipboard mcp"` / `"clipboard history mcp"`，`gh api search/issues` 按赞数和评论数取 Maccy、CopyQ、Ditto、EcoPaste、CrossPaste、Clipy、PowerToys 的未关闭 issue）；8 个开源项目的源码（EcoPaste、QuickClipboard、TieZ、Ditto、CopyQ、Maccy、CrossPaste、Clipy）；Apple 与 Microsoft 文档、crates.io；HN（Algolia）、V2EX、少数派、WPS 社区；本机 10 万行 SQLite 合成基准。**Reddit（返回 403）、小红书、知乎评论区没抓到**，这几处的用户声音缺一手数据。star、版本、价格都是 2026-12-05 查的。相关任务：暂无。
>
> 本文接着 [clipboard-managers.md](clipboard-managers.md)（第一、二轮，2026-11-09/10）和 [clipboard-apps.md](clipboard-apps.md)（第三轮，2026-11-15）往下写。前三轮建议过且已经做了的不再列；「我们现在有什么」以 2026-12-05 读的代码为准。

## 结论

**现在在哪。** 第三轮建议「做」的 7 条里 6 条已落地（固定置顶和固定键、Mac 来源和接力、按时间段删除、密码管理器清空跟删和打码限时删、单条 1 MB 上限、Win+V 接管提示），剩下的 Mac 外接屏截屏隐藏实测（G1.20）还没做，但这个设置 11-17 已改成默认关，风险小了。11-14 以来三个剪贴板目录合计 87 个提交，又加了管理视图、复制卡片、链接书签、空格预览里编辑文字和标注图片、虚拟列表、局域网文字互传、统一搜索。**功能面我们仍是第一梯队**，这一轮外面没出现我们完全没有、又人人都要的新功能。外面变的是四件事：Paste 和 Raycast 把剪贴板历史经 MCP 开放给智能体，Raycast 还让 AI 能删除和置顶；macOS 27.3 给「辅助功能」权限加了醒目警告，直接打到所有靠模拟 ⌘V 自动粘贴的工具；几家从 WebView 换回原生界面；顺序粘贴升级成能看、能改、能撤销的队列。我们的短板也从「功能缺不缺」转到「底子够不够」：存储、粘不进去时的表现、给插件和智能体的接口、拿得出手的性能数字。

**最大的五件事：**

1. **存储该换了。** 历史还是一个 `clipboard-history.json`，每次变化整份重写，条数上限 500、默认 30。用户最常要的就是「历史别丢、留得久」（Maccy 的「无限历史」[#310](https://github.com/p0deje/Maccy/issues/310) 有 60 个赞，是它赞数最多的未关闭 issue）。活跃项目几乎都用 SQLite，做法已经成型：窄表加外置大数据、内容哈希去重、按时长保留、trigram 全文索引加 LIKE 兜底。这是本轮唯一的大件，其他好几条（不限条数、相关度排序、语义搜索、只加密打码条目）都等它。
2. **粘不进去的时候要说清楚。** macOS 27.3 的辅助功能警告上了 HN 首页（[359 分、261 条评论](https://news.ycombinator.com/item?id=50752861)，2026-12-03），有用户宁可不授权、自己按粘贴；Mac 的粘贴板读取授权一旦被拒，记录会无声停住；Windows 上 `SendInput` 往管理员窗口注入会被 UIPI 拦下且**不报错**（[Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)）；远程桌面、虚拟机、全屏游戏也是常见的「按了没反应」。我们要在每种情况下都退到「已复制，请手动粘贴」并说明原因。
3. **给插件和智能体开口子。** `clipboard/v1` 只有 `history`、`copyText`、`pasteText`，没有「新复制」事件；MCP 只有只读的 `clipboard_history`。Raycast 2.13（2026-11-18）已经让外部智能体搜剪贴板、AI 能删和置顶（[更新日志](https://www.raycast.com/changelog/macos/2-13)）。我们有岛和现成的审批流程，最适合做「智能体要改剪贴板 → 岛上点同意」。
4. **顺序粘贴变成看得见的队列。** Paste 11-17 重做 Paste Stack：拖动排序、插队、一次全粘、撤销、从选中建栈（[Paste Updates](https://pasteapp.io/updates)）；PasteMemo 1.18 加了「拆分」（[发布说明](https://github.com/lifedever/PasteMemo-app/releases/tag/v1.18.0)）。我们的顺序粘贴挑好就看不见了，也不能把一段文字拆进去。
5. **「轻、快」要拿数字说话，岛形态要拉开差距。** QuickClipboard 作者以 WebView 性能和内存为由停更并改写纯 Rust 版（[#528](https://github.com/mosheng1/QuickClipboard/issues/528)），vPaste 2.0 和 EcoPaste 2.0 换成原生界面。我们有 Windows 空闲内存的数字，但没有剪贴板弹窗打开耗时的对外数字。同时 Edge-Drop、exuupery/island、Rakko、CliperX 已把「岛 / 屏幕边缘里的剪贴板」做出来了，形态本身不再新鲜。

### 建议一览

工作量：小 = 一个会话半天内；中 = 一两天，要动 Rust 和前端；大 = 要换存储或跨多提交。

| # | 建议 | 结论 | 工作量 | 理由（一句话，带来源） |
|---|---|---|---|---|
| 1 | 存储换 SQLite：按时长保留（含永久）加可选条数上限、固定和收藏不删；trigram 全文索引，查询里有不到 3 个字的词就走 LIKE；图片按内容哈希分片存放；迁移时旧 JSON 改名 `.bak`，导出先于迁移上线 | **做** | 大 | 用户呼声第一（[Maccy #310](https://github.com/p0deje/Maccy/issues/310)）；EcoPaste、TieZ、Ditto、Clipy 都是 SQLite（见「详细」一） |
| 2 | Mac 粘贴板隐私：只用 `changeCount` 和类型探测变化，在主线程查 `accessBehavior`，不是「总是允许」就在设置和弹窗里显示状态、直达系统设置；被拒时明说「记录已停」 | **做** | 小–中 | [Apple 文档](https://developer.apple.com/documentation/appkit/nspasteboard/accessbehavior-swift.enum)、[Kopi 实测](https://github.com/code-devanshu/kopi/pull/20) |
| 3 | Mac 自动粘贴的信任说明：首次用时让用户选「自动粘贴 / 只复制」，讲清辅助功能只用来模拟 ⌘V；没授权就安静地只复制，不反复索要 | **做** | 小 | [macOS 27.3 警告帖](https://news.ycombinator.com/item?id=50752861)，有用户拒绝授权宁可手动粘贴（[HN](https://news.ycombinator.com/item?id=50756299)） |
| 4 | Windows 往管理员窗口粘贴：先看目标进程的权限级别，高于浮屿就只复制并提示手动 Ctrl+V | **做** | 小 | `SendInput` 受 UIPI 限制且失败不报错（[Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)） |
| 5 | 远程桌面和虚拟机：目标是 RDP、Windows App、VMware、Parallels、TeamViewer、Parsec 时按设置处理；加「模拟键入」动作（只限纯文本、限长度） | **做** | 中 | [Maccy #970](https://github.com/p0deje/Maccy/issues/970)、[CopyQ #3444](https://github.com/hluk/CopyQ/issues/3444)（31 条评论）、[openclip 1.10](https://github.com/ganeshmshetty/openclip/releases/tag/v1.10.0) 默认排除这些 |
| 6 | 搜索框输入法：拼音组字时不触发回车粘贴、数字直贴、空格预览 | **做** | 小 | 弹窗按键处理里没看到组字判断；[Maccy #716](https://github.com/p0deje/Maccy/issues/716)、[EcoPaste #524](https://github.com/EcoPasteHub/EcoPaste/issues/524) |
| 7 | 源文件已删除或移动的文件条目标「不可用」，清理时可只清失效的 | **做** | 小 | [Raycast 2.15](https://www.raycast.com/changelog)（12-03）、[WinPaste](https://github.com/eq1024/WinPaste) |
| 8 | 性能基线：Windows / Mac 冷打开和热打开耗时、空闲内存，分 30 / 500 / 5000 条测，写进 investigations | **做** | 小 | 对手在拿性能说事（[Raycast 2.13](https://www.raycast.com/changelog/macos/2-13) 内存少约 80%）；我们没有弹窗打开耗时的数字 |
| 9 | Excel / WPS 大选区：读剪贴板前看格式和声明大小，大选区只要文字和 HTML，不去催生其他延迟渲染格式 | **做**（先测再改） | 中 | [Maccy #217](https://github.com/p0deje/Maccy/issues/217)、[EcoPaste #1230](https://github.com/EcoPasteHub/EcoPaste/issues/1230)、[Ditto #1118](https://github.com/sabrogden/Ditto/issues/1118) |
| 10 | `clipboard/v1` 加「新复制」事件（默认只给类型、来源、大小，读正文要权限）；插件动作支持图片和文件条目 | **做** | 中 | 第三轮定的「等插件平台第 3 版再开」，第 3 版代码已完成；[CrossPaste 2.3.0](https://github.com/CrossPaste/crosspaste-desktop/releases/tag/2.3.0.2767) 已有本地进程插件 |
| 11 | MCP 补搜索、取单条、置顶、删除、复制回剪贴板；写操作在岛上审批；打码条目只给元数据，要说明理由才解锁 | **做** | 中 | [Raycast 2.13](https://www.raycast.com/changelog/macos/2-13)、[Paste MCP](https://pasteapp.io/updates)、[clipboard-history-mcp](https://github.com/d-khomenko/clipboard-history-mcp) |
| 12 | 可见粘贴队列：显示序号、拖动排序、跳过、全部粘贴、撤销；一段文字按行 / 分隔符 / 正则拆进队列（先预览） | **做** | 中 | [Paste Stack](https://pasteapp.io/updates)（11-17）、[PasteMemo 1.18](https://github.com/lifedever/PasteMemo-app/releases/tag/v1.18.0)、[OneClip](https://github.com/One-Clip/OneClip) |
| 13 | 多屏和全屏下弹窗位置：Mac 全屏 Space、副屏、DisplayPort 外接屏实测；可选「在哪块屏出来」 | **做**（并入 C101.5 / G1.20） | 小 | [Maccy #1136](https://github.com/p0deje/Maccy/issues/1136)、[EcoPaste #892](https://github.com/EcoPasteHub/EcoPaste/issues/892)、[Clipbara](https://github.com/mobrava/Clipbara/releases) 可选屏幕 |
| 14 | AI 首次启用时说清数据发到哪；每个 AI 动作标「本机 / 在线」；加「不用在线模型」总开关 | **做** | 小 | [PowerToys 0.102.3290](https://github.com/microsoft/PowerToys/releases/tag/v0.102.3290)（12-01）加合规提示；[PowerToys #32948](https://github.com/microsoft/PowerToys/issues/32948) 用户问数据会不会被存 |
| 15 | 岛上剪贴板页：点一行可选「直接贴到光标处」 | 以后（先核对岛展开时抢不抢焦点） | 中 | [exuupery/island](https://github.com/exuupery/island) 从不抢焦点、点了就贴 |
| 16 | 独占全屏游戏里唤出：先只复制，或像 Win顺 先最小化游戏、粘完恢复 | 以后（先实测） | 中 | [Win顺 0.6x](https://github.com/LingCore/WinShun/releases)；GitHub 和 HN 样本里几乎没有一手报告 |
| 17 | 按住快捷键挑条、松手粘贴（第三轮的「循环模式」） | 以后 | 中 | [Win顺 0.61](https://github.com/LingCore/WinShun/releases) 新加；排在队列之后 |
| 18 | 「复制为 AI 上下文」：多条合成带来源和代码块的 Markdown，估 token | 以后 | 小–中 | [ClipMCP](https://github.com/susmetaa01/clipmcp) 的 `get_debug_context`、[code2prompt](https://github.com/mufeedvh/code2prompt) |
| 19 | 发给在线 AI 前把密钥换成占位、回来再还原 | 以后 | 中 | 没找到现成产品，可做差异；现有项目都在记录时拦截 |
| 20 | 模糊匹配和相关度排序、本地语义搜索 | 以后（等 #1） | 中–大 | [nucleo](https://github.com/helix-editor/nucleo) 重排；[Copi](https://github.com/Pixlox/Copi) 用 multilingual-e5-small；开源界还很少 |
| 21 | 静态加密 | 以后（换存储时只加密打码条目） | 中 | [Ditto #986](https://github.com/sabrogden/Ditto/issues/986)、[EcoPaste #367](https://github.com/EcoPasteHub/EcoPaste/issues/367)；CopyQ 因加密需求搁置 SQLite（[#510](https://github.com/hluk/CopyQ/issues/510)） |
| 22 | 完整历史和图片跨设备、手机端 | 不做（本轮） | 大 | [CrossPaste](https://github.com/CrossPaste/crosspaste-desktop/issues/5341) 的用户声音几乎全是配对和稳定性 bug；Android 10+、iOS 后台读不了剪贴板（[KDE Bug 436329](https://bugs.kde.org/show_bug.cgi?id=436329)） |
| 23 | 预测下一条要粘贴什么 | 不做 | 大 | 第三轮已判；Paste 要 Apple Intelligence 本地模型（[Paste Updates](https://pasteapp.io/updates)） |
| 24 | 弹窗改原生界面 | 不做 | 大 | 先用 #8 的数字说话；体积小是我们的卖点（Edge-Drop 因 Electron 被质疑，[HN](https://news.ycombinator.com/item?id=49078497)） |

### 建议建的任务

给主 agent 让用户挑，没有建任务和 issue。分组沿用 `docs/tasks/README.md`：C 新功能、D 质量与性能、E 插件平台、G macOS。

| 建议名 | 内容 | 分组 | 工作量 | 涉及文件 |
|---|---|---|---|---|
| Mac 剪贴板权限与「只复制」模式 | 建议 2、3：探测与读取分开，主线程查 `accessBehavior`，状态显示和直达设置；首次选粘贴方式，辅助功能说明 | G | 小–中 | `src/desktop/tauri/src/macos/pasteboard.rs`、`src/desktop/tauri/src/clipboard_history/listener_macos.rs`、`system_macos.rs`、`src/desktop/ui/features/clipboard/ClipboardRecordSettings.tsx`、`settings.ts`、i18n |
| 粘不进去时的降级 | 建议 4、5：目标是管理员窗口时只复制并提示；远程桌面和虚拟机列表（放在终端列表旁）；「模拟键入」动作 | C | 中 | `src/desktop/tauri/src/clipboard_history/popup_place.rs`、`clipboard_io.rs`、`actions.rs`、`src/desktop/tauri/src/win32/`、`src/desktop/ui/features/clipboard/popupActions.ts` |
| 剪贴板小修：失效条目和输入法 | 建议 6、7 | C | 小 | `src/desktop/ui/features/clipboard/ClipboardPopup.tsx`、`useStrayKeys.ts`、`fileEntry.ts`、`ClipboardPopupRow.tsx`、`src/desktop/tauri/src/clipboard_history/file_image.rs` |
| 剪贴板性能基线和 Excel 大复制 | 建议 8、9：测打开耗时（已有 `FUYU_CLIPBOARD_TRACE`）、内存、Excel / WPS 10 万格复制耗时和闪烁，再决定读格式的改法 | D | 小–中 | `src/desktop/tauri/src/clipboard_history/open_trace.rs`、`background.rs`、`listener.rs`、`bitmap.rs`、`clipboard_io.rs`；结果写 `docs/investigations/` |
| 剪贴板存储换 SQLite（分步） | 建议 1：先在 `docs/architecture/` 写分步计划；导出先上线；再迁移、搜索、保留策略 | D | 大 | `src/desktop/tauri/src/clipboard_history/persist.rs`、`store.rs`、`mod.rs`、`service.rs`、`deletion.rs`、`transfer.rs`、`favorites_sync.rs`、`image_protocol.rs`、`src/desktop/tauri/Cargo.toml`；`docs/architecture/contracts.md`、`data-storage.md` |
| 插件剪贴板事件和图片 / 文件动作 | 建议 10 | E | 中 | `packages/plugin-services/src/services/clipboard.mjs`、`clipboard.d.mts`、`clipboardActions.mjs`、`src/desktop/ui/features/clipboard/host/`、`usePopupPluginActions.ts`、`src/desktop/tauri/src/clipboard_history/host.rs` |
| MCP 剪贴板写工具和岛上审批 | 建议 11，加建议 14 的 AI 去向说明可顺手 | C | 中 | `packages/plugin-cli/src/app/mcp.mjs`、`src/desktop/tauri/src/local_api/routes.rs`、`ask.rs`、`src/desktop/tauri/src/clipboard_history/secrets.rs`、`src/desktop/ui/features/clipboard/ClipboardAiPromptSettings.tsx` |
| 可见粘贴队列和拆分 | 建议 12 | C | 中 | `src/desktop/tauri/src/clipboard_history/sequence.rs`、`sequence_watch_macos.rs`、`src/desktop/ui/features/clipboard/ClipboardPopup.tsx`、`ClipboardPopupFooter.tsx`、`popupKeys.ts` |
| （不新建）多屏全屏实测 | 建议 13 写进 C101.5、G1.20 的实测清单 | C / G | 小 | `docs/tasks/C/C101.5.md`、`docs/tasks/G/G1.20.md` |

## 详细

### 一、存储：一个 JSON 撑到 500 条就到头了

**我们现在**：`~/.fuyu/clipboard-history.json` 一个文件装设置、条目、片段和墓碑，每次变化 200 ms 去抖后在后台线程整份重写（`persist.rs`）；图片是 `clipboard-images/<hash>.png` 加缩略图；没有 SQLite，没有静态加密；条数 5–500，默认 30；自动清理按天、收藏不删。D97 已经把读盘挪到后台、缩略图改走 `fuyu-clip://` 协议，所以 500 条以内体验够用，但「不限条数、按时长保留」这条路只有换存储能走通。

**别人怎么做。** 2026 年活跃的项目几乎都用 SQLite：EcoPaste（Tauri 2，`sqlx`，WAL）、TieZ 和 QuickClipboard（`rusqlite` 内置版）、Ditto、CrossPaste、Clipy；Maccy 的 SwiftData 底层也是 SQLite；只有 CopyQ 还按标签页存文件，它的 SQLite 分支因为加密需求搁置了（[CopyQ #510](https://github.com/hluk/CopyQ/issues/510)）。

共识是主表只放元数据和可搜索文本，大块数据外置：EcoPaste 的图片按 blake3 哈希命名、按前两位分 256 个子目录，同一张图只落盘一次，缩略图在前端第一次取时才生成（[storage.rs](https://github.com/EcoPasteHub/EcoPaste/blob/master/src/desktop/tauri/src/clipboard/storage.rs)）；CopyQ 超过 1 KB 的数据就写外部文件、按 sha256 寻址（[serialize.cpp](https://github.com/hluk/CopyQ/blob/master/src/item/serialize.cpp)）。

保留策略是「时长（含永久）加可选条数上限，固定和收藏豁免，后台定时清理」，EcoPaste 默认永久、不限条数（[cleanup.rs](https://github.com/EcoPasteHub/EcoPaste/blob/master/src/desktop/tauri/src/clipboard/cleanup.rs)）；CrossPaste 还按图片、文件分别设时长，并设总容量上限（[AppConfig.kt](https://github.com/CrossPaste/crosspaste-desktop/blob/main/shared/src/commonMain/kotlin/com/crosspaste/config/AppConfig.kt)）。

**搜索，特别是中文两字词。** 做全文索引的项目都选了 SQLite FTS5 的 `trigram` 分词器，因为它对中日韩文字和子串都能用；硬伤是**少于 3 个字的查询永远搜不到**（[SQLite FTS5](https://www.sqlite.org/fts5.html)），而中文最常见的就是两字词。EcoPaste 的规则最务实：按空白切词，每个词都不少于 3 个字才走全文索引，有一个短词就整条退回 `LIKE '%词%'`（[items.rs](https://github.com/EcoPasteHub/EcoPaste/blob/master/src/desktop/tauri/src/db/items.rs)）。

本机合成基准（Apple M4，SQLite 3.54.0，10 万行中英混合文本，脚本在本次会话临时目录）：搜罕见词时 LIKE 全表扫描 26–55 ms（中文 39–55 ms），trigram 不到 0.1 ms；代价是库从 34.9 MB 涨到 118.9 MB（`detail=none` 时 73.3 MB）。也就是说两字词走 LIKE 在 10 万条以内也只是几十毫秒，加 150–200 ms 输入防抖就感觉不到。

我们现有的拼音全拼和首字母搜索没有现成的 SQLite 方案（中文分词扩展 [wangfenjin/simple](https://github.com/wangfenjin/simple) 有拼音，但要加载 C++ 扩展，没看到剪贴板项目在用），建议存一列拼音首字母和全拼，或者继续在最近若干条上内存过滤。

**迁移要防的坑。** Maccy 从 Core Data 换到 SwiftData 时丢了级联删除，孤儿数据让库在 11 天里涨到 1.89 GB（[#1496](https://github.com/p0deje/Maccy/issues/1496)），清空后文件也不缩（[#1240](https://github.com/p0deje/Maccy/issues/1240)）；Clipy 1.3.0 迁库时在发布说明里写「可能失败，先导出」（[Clipy releases](https://github.com/Clipy/Clipy/releases)）；CopyQ 17.0.0 换数据目录后旧版读不到新数据（[CHANGES](https://github.com/hluk/CopyQ/blob/master/CHANGES.md)）；TieZ 用 Rust 的 `DefaultHasher` 算去重哈希，而 Rust 文档写明这个算法不保证跨版本稳定（[Rust 文档](https://doc.rust-lang.org/std/collections/hash_map/struct.DefaultHasher.html)）。

TieZ 做得好的是把三个旧版本的库结构存成测试夹具，并用 `EXPLAIN QUERY PLAN` 断言按时间倒序的查询走索引（[migrations.rs](https://github.com/jimuzhe/tiez-clipboard/blob/master/src/desktop/tauri/src/infrastructure/repository/migrations.rs)）。

**建议的做法**（细节放进分步计划，这里只定方向）：

| 方面 | 建议 | 依据 |
|---|---|---|
| 库 | `rusqlite` 内置 SQLite（保证 trigram 可用，不依赖系统版本），单写线程；WAL、`synchronous=NORMAL`、`busy_timeout`、`auto_vacuum=INCREMENTAL` | EcoPaste、TieZ 的参数；[rusqlite](https://github.com/rusqlite/rusqlite) 0.43.0 |
| 表 | 一张窄表：id、种类、内容哈希（blake3 等稳定算法）、摘要（约 256 字）、截断的搜索文本、大小、来源、时间、固定 / 收藏 / 打码；正文、HTML 放单独的表；图片沿用 PNG 文件，改成按哈希分片 | [EcoPaste 0001_init.sql](https://github.com/EcoPasteHub/EcoPaste/blob/master/src/desktop/tauri/migrations/0001_init.sql) |
| 列表 | 按 `(时间, id)` 键集分页给虚拟列表，不用深 OFFSET | [CrossPaste PasteDatabase.sq](https://github.com/CrossPaste/crosspaste-desktop/blob/main/shared/src/commonMain/sqldelight/com/crosspaste/db/PasteDatabase.sq)、TieZ |
| 搜索 | trigram 外部内容表，只在搜索文本变化时重建；有短词就 LIKE；保留拼音和斜杠规则 | EcoPaste、CrossPaste |
| 保留 | 时长（含永久）加可选条数或容量上限；固定、收藏、有备注的豁免；后台清理时一并删无引用的图片并做增量 vacuum | EcoPaste、CrossPaste；Edge-Drop「有备注就不自动删」（[v0.4.0](https://github.com/Deepender25/Edge-Drop/releases/tag/v0.4.0)） |
| 迁移 | 先发「完整导出」；首次启动在一个事务里导入旧 JSON，旧文件改名 `.bak` 留一个版本；旧格式夹具测试 | Clipy、TieZ 的教训 |
| 契约 | `clipboard-history.json` 是数据目录文件名，属对外契约；片段、书签、同步戳是否一起进库要在计划里定，并同步改 `contracts.md`、`data-storage.md` | 根 `AGENTS.md`「对外契约」 |

换存储解决的是写放大和查询，**不会降低常驻内存**（那主要是 WebView），这一点要在计划里讲清，避免期望错位。

### 二、粘不进去的时候：权限、管理员窗口、远程桌面、全屏

**Mac 粘贴板隐私。** 从 macOS 15.4 起，`NSPasteboard.accessBehavior` 和不读内容的 `detect*` 系列 API 正式可用：从没触发过提醒的应用报告 `default`，第一次触发后变成「询问」并出现在「隐私与安全性 → 从其他 App 粘贴」里；弹窗上的「允许」只放行这一次，设置里的「允许」才是永久的（[Apple 文档](https://developer.apple.com/documentation/appkit/nspasteboard/accessbehavior-swift.enum)、[Michael Tsai 汇总](https://mjtsai.com/blog/2025/05/12/pasteboard-privacy-preview-in-macos-15-4/)）。

开源剪贴板 Kopi 在 macOS 26.6.2 和 27.0.1 上实测：读 `changeCount` 和类型**从不弹提醒**；27.0.1 上默认**没有强制**；**在非主线程调用 `accessBehavior` 会让应用直接崩溃**；他们的结论是只在「总是允许」时读内容、粘贴板调用都放主线程（[Kopi PR #20](https://github.com/code-devanshu/kopi/pull/20)）。另一个项目 clipsody 提到用户选「拒绝」后后台读取被静默拦下，历史记录无声无息停了（[clipsody PR #15](https://github.com/tillackt/clipsody/pull/15)，只看到搜索摘要，未核实）。

27.2 已经删掉开发者预览开关（[Michael Tsai 页面后续评论](https://mjtsai.com/blog/2025/05/12/pasteboard-privacy-preview-in-macos-15-4/)；[27.2 发布说明](https://developer.apple.com/documentation/macos-release-notes/macos-27_2-release-notes)正文没抓到，未核实），但删开关是「要默认开启」还是「撤回」，没有 Apple 一手说法。

我们现在每 400 ms 读 `changeCount`，这一步不会触发提醒；要补的是读内容前的状态判断、状态显示和「被拒」时的说明。[macos-platform-apis.md](../macos/macos-platform-apis.md) 在 2026-11-13 已记过 API 本身，这一轮补上了实测结论。arboard 和 clipboard-rs 都没封装 `accessBehavior`，要用 objc2-app-kit 自己调（[arboard releases](https://github.com/1Password/arboard/releases)）。

**Mac 辅助功能警告。** macOS 27.3 给辅助功能权限加了醒目警告，HN 讨论里 Maccy 作者说明要这个权限只是为了模拟 ⌘V（[HN](https://news.ycombinator.com/item?id=50755760)），多人希望系统拆出单独的「粘贴」权限，也有人拒绝给 Paste 授权、宁可手动粘贴（[HN](https://news.ycombinator.com/item?id=50756299)）。V2EX 上的「浮贴」干脆让 App Store 版不要辅助功能、只复制（[V2EX](https://global.v2ex.co/t/1217742)）；Clipbara 1.5.x 把「直接粘贴到当前应用」默认关（[Clipbara Releases](https://github.com/mobrava/Clipbara/releases)）。

我们 Mac 上没授权时已经只复制并说明原因，缺的是首次使用时的选择和一句话解释，以及在用户拒绝后不再反复索要。

**Windows 管理员窗口。** `SendInput` 只能注入到权限级别相同或更低的窗口，被 UIPI 拦下时返回值和错误码都不说明原因（[Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)）。浮屿不以管理员运行，用户在管理员的终端、注册表编辑器、部分游戏启动器里选一条，结果是「什么都没贴」。做法是粘贴前看目标进程的权限级别，高于自己就只写剪贴板，在岛上或弹窗里提示「目标窗口以管理员运行，已复制，请按 Ctrl+V」。这条第一轮记为「未核实」的风险，这一轮有了微软文档佐证。

**远程桌面、虚拟机、不认 Ctrl+V 的目标。** Maccy 在微软 Windows App（远程桌面）里用不了（[#970](https://github.com/p0deje/Maccy/issues/970)，19 条评论）；CopyQ 用户要「目标忽略 Ctrl+V 时模拟打字」（[#3444](https://github.com/hluk/CopyQ/issues/3444)，31 条评论）；Ditto 也有人要按原始按键发送（[#100](https://github.com/sabrogden/Ditto/issues/100)）。openclip 1.10 粘贴前先确认目标能接收文字，并对 Parallels、VMware、RDP、TeamViewer、Parsec 默认关闭（[openclip 1.10.0](https://github.com/ganeshmshetty/openclip/releases/tag/v1.10.0)）。

我们 `popup_place.rs` 已有一张终端程序表用来改粘贴方式，加一张远程桌面 / 虚拟机表顺理成章；「模拟键入」第二轮记为可选，现在有了明确的用户声音，建议做成动作面板里的一项，只对纯文字、限制长度（长文本逐字敲太慢也容易被输入法截走）。向日葵、ToDesk 这类国内远程工具没找到具体报告，未核实，可先放进列表待实测。

**全屏游戏。** Win顺 0.6x 在独占全屏游戏里先把游戏最小化，再显示剪贴板，粘贴或 Esc 后游戏回到全屏（[WinShun Releases](https://github.com/LingCore/WinShun/releases)）；PasteMemo 1.19 把更新提示从弹窗改成系统通知，理由之一是弹窗会把全屏游戏拉出来（[1.19.0](https://github.com/lifedever/PasteMemo-app/releases/tag/v1.19.0)）。但 GitHub 和 HN 样本里几乎没有游戏场景的一手抱怨，所以列为「以后，先实测」。

**弹窗出在哪块屏。** Windows 上我们按鼠标所在屏幕的工作区定位（`popup.rs`），Mac 是非激活面板，全屏应用的桌面里也能弹。同类问题在别家反复出现：Maccy 只在主屏打开（[#1136](https://github.com/p0deje/Maccy/issues/1136)，起因是同一个「截屏隐藏」设置）、EcoPaste 在 Mac 全屏应用下有时只在主屏（[#892](https://github.com/EcoPasteHub/EcoPaste/issues/892)）、CopyQ「在当前屏幕打开」无效（[#1886](https://github.com/hluk/CopyQ/issues/1886)，32 条评论）。Clipbara 让用户选「鼠标所在 / 当前窗口所在 / 主屏」（[Clipbara Releases](https://github.com/mobrava/Clipbara/releases)）。

我们的 C101.5（空格预览多屏 DPI 实测）和 G1.20（Mac 外接屏截屏隐藏）还没做，建议把「全屏 Space、副屏、DisplayPort、Windows 不同 DPI 的两块屏」写进它们的实测清单，有问题再加选项。

**搜索框和输入法。** 中日韩输入在剪贴板搜索框里出问题很常见：Maccy 搜索框不跟系统输入语言（[#716](https://github.com/p0deje/Maccy/issues/716)，23 条评论）、韩文组不了字（[#476](https://github.com/p0deje/Maccy/issues/476)），EcoPaste 用小狼毫搜中文时界面卡住（[#524](https://github.com/EcoPasteHub/EcoPaste/issues/524)）。

我们的编辑器（`ClipboardEditor.tsx`）判断了组字状态，但弹窗的按键处理（`ClipboardPopup.tsx` 的 `onKeyDown`、`useStrayKeys.ts`）里没看到。拼音输入时按回车上屏英文、按空格选词、按数字选候选，都可能被当成「粘贴 / 预览 / 直贴第 N 条」。这是读代码的推断，要在 Windows 微软拼音和 Mac 系统拼音上各试一次。

### 三、Excel 和 WPS 的大选区

**现象。** 从 Excel 复制几十万格会把剪贴板工具拖慢好几秒（[Maccy #217](https://github.com/p0deje/Maccy/issues/217)，2026-10-27 有人提议读任何内容前先跳过大选区）；EcoPaste 0.5.0 遇到大选区 CPU 和内存打满，删掉条目后窗口仍打不开（[#1230](https://github.com/EcoPasteHub/EcoPaste/issues/1230)）；Ditto 监听时 Excel 复制单元格会闪烁（[#1118](https://github.com/sabrogden/Ditto/issues/1118)，2026-07，未关闭）；EcoPaste 用户说大单元格看不出复制了什么（[#928](https://github.com/EcoPasteHub/EcoPaste/issues/928)）。中文侧还有一个特有问题：从 WPS 表格复制，剪贴板里同时有文字和一张小图，微信默认取图片，粘过去成了图（[WPS 社区](https://bbs.wps.cn/topic/55564)）。

**原因。** Excel 用延迟渲染：只有有人来要某种格式时才生成它。剪贴板工具一枚举并读取所有格式，Excel 就得把每种都生成一遍。我们的条目只有文字、图片、文件三种，文字附带 HTML、没有 RTF，读取路径本来就比「每种格式存原始字节」的 Ditto、Maccy 窄；但图片读取在 Windows 上会依次试 PNG、CF_DIBV5、CF_DIB（`bitmap.rs`），Excel 选区同时提供位图时，我们可能在催生一张大图。

没有实测数字，所以结论是先测：Windows 上从 Excel 和 WPS 各复制 1 万、10 万格，记监听耗时、内存峰值、Excel 是否闪烁、记下来的是文字还是图片。如果慢，改法是读之前先看格式列表，有文字格式且选区大时不读位图。WPS 粘到微信变图的问题，我们写回时只放文字和 HTML，理论上不会发生，可在同一次实测里确认，确认后可以当卖点写进说明。

### 四、给插件和智能体开口子

**插件拿不到「新复制」。** 第三轮把「自动规则」定为不进核心、等插件平台第 3 版暴露剪贴板事件；第 3 版代码已完成，`clipboard/v1` 仍只有 `history`、`copyText`、`pasteText`（`packages/plugin-services/src/services/clipboard.mjs`），插件动作也只对未打码的文字条目开放（`usePopupPluginActions.ts`）。

别家的做法：CrossPaste 2.3.0 的右键本地进程插件是「一个文件夹 + manifest + 脚本，内容从 stdin 进、stdout 写回」，默认关（[2.3.0](https://github.com/CrossPaste/crosspaste-desktop/releases/tag/2.3.0.2767)）；剪贴板 MCP 里 `watch_clipboard` 让调用方等下一次变化（[mnardit/clipboard-mcp](https://github.com/mnardit/clipboard-mcp)）；PasteMemo 有「转为纯文本」等自动化规则（[1.18.0](https://github.com/lifedever/PasteMemo-app/releases/tag/v1.18.0)）。

建议事件默认只带种类、来源、大小、是否打码，要读正文得另申请权限；打码、隐私、远程来的条目永远不给正文。插件动作放开到图片（给路径）和文件（给路径列表）。

**MCP 从只读到能写。** 剪贴板 MCP 在 2026 年分成两类：只读写当前剪贴板的薄封装，和带历史、搜索、密钥保护的常驻进程；**专用剪贴板 MCP 没有一个超过 20 star**（`gh search repos "clipboard mcp"`，2026-12-05），价值在集成进已经常驻的应用，Paste（2026-06，[Paste Updates](https://pasteapp.io/updates)）和 Raycast（2026-11-18，[2.13](https://www.raycast.com/changelog/macos/2-13)）正是这么做的。

值得照抄的细节有三个：Raycast 的 AI 改写条目前有确认步骤，审批弹窗说明要做什么、影响是什么（[Raycast 2.3](https://www.raycast.com/changelog/macos/2-3)）；clipboard-history-mcp 把密钥类条目只以元数据列出，取原文要调 `unlock_secret(id, reason)` 并过 Touch ID（[README](https://github.com/d-khomenko/clipboard-history-mcp)）；cyanheads 的实现开只读模式时写工具从工具列表里消失，但它明说不会对内容里的密钥脱敏（[README](https://github.com/cyanheads/clipboard-mcp-server)），这正是我们打码能力的用武之地。

我们的 MCP 工具在 `packages/plugin-cli/src/app/mcp.mjs`，走本地接口；本地接口已有岛上提问（`src/desktop/tauri/src/local_api/ask.rs`）。建议：新增搜索、取单条、置顶、删除、写回剪贴板，读类工具沿用「允许本地接口读取历史」开关，写类工具每次在岛上弹审批（说清是哪个智能体、要改哪一条），打码条目只给元数据，解锁要写理由并在岛上确认。

**AI 的告知和成本。** 行业做法已经一致：AI 默认关、非 AI 动作保证在本机、本机模型和在线模型并列、可以按动作选。PowerToys Advanced Paste 是 Windows 上的参照：AI 默认关，可接 Ollama、Foundry Local、Phi Silica 等本机模型，组策略能禁用在线模型，12-01 起开启时显示 AI 合规提示（[Microsoft Learn](https://learn.microsoft.com/en-us/windows/powertoys/advanced-paste)、[0.102.3290](https://github.com/microsoft/PowerToys/releases/tag/v0.102.3290)）。

我们的 AI 改写复用翻译服务配置、可用本机模型、打码条目不给 AI，基础已有；缺的是首次启用时一句「内容会发到哪个服务」、每个动作旁的「本机 / 在线」标识、一个「不用在线模型」的总开关。再往后可以做「发出去前把检测到的密钥换成占位符、回来再还原」，本轮没找到有产品这么做，是差异点但不急。

**复制给 AI。** Windows 上截图工具的原始位图粘不进 Claude Code 仍是高频痛点（[#22068 镜像](https://claudeissues.com/issue/22068-ctrl-v-image-paste-does-not-work-with-raw-clipboard-images-from-snipping-tool-on)、[#57316](https://github.com/anthropics/claude-code/issues/57316)，当前状态未逐个核实），这一点我们已经用「终端里图片贴路径」（默认开）解决，不用再做。还能做的是「复制为 AI 上下文」：选几条合成一段带来源、类型、代码块围栏的 Markdown 并估 token，参照 ClipMCP 的 `get_debug_context`（[clipmcp](https://github.com/susmetaa01/clipmcp)），列为以后。

### 五、顺序粘贴变成看得见的队列

我们已有：Ctrl+点击挑多条后每按一次 Ctrl+V 贴下一条，Ctrl+Enter 合并粘贴，删除可撤销。缺的是挑完以后队列在哪、还剩几条、顺序能不能改。Paste 11-17 的重做给了完整答案：面板里预览清楚、拖动排序、双击插队、⌃⌥⌘V 一次全粘、撤销能找回粘过或删掉的条目、选中多条按 ⇧⌘C 直接建栈（[Paste Updates](https://pasteapp.io/updates)）。

PasteMemo 1.18 按点击顺序粘并显示序号，「拆分」能把一条按行、段落、编号、分隔符或正则拆成多条，拆前逐段预览，合并、拆分、编辑都能在 8 秒内撤销（[1.18.0](https://github.com/lifedever/PasteMemo-app/releases/tag/v1.18.0)）；OneClip 用 ⌘⇧S 把复制的内容按行拆进栈（[README](https://github.com/One-Clip/OneClip)）。Maccy 用户要「粘完就从列表移除」（[#1175](https://github.com/p0deje/Maccy/issues/1175)，25 条评论），本质也是队列。

建议队列在弹窗底栏或岛上显示「第 2 / 5 条」，可展开看全部、拖动、跳过；「拆分」进动作面板，复用现有转换的预览。Mac 上顺序粘贴靠物理键码 9 判断 V 键、Dvorak 等布局失效，做队列时一起修。

**失效条目。** 文件条目指向的文件被删或移走后，Raycast 2.15 把条目标成「不可用」（[更新日志](https://www.raycast.com/changelog)，12-03），WinPaste 标「已删除或移动」并允许只清这些（[README](https://github.com/eq1024/WinPaste)），TieZ 也有类似处理。我们现在显示首个文件名加 +N，没看到存在性检查，粘贴失效条目时的表现要实测。建议显示时懒检查、灰掉并写原因，管理视图里加「清除失效条目」。

### 六、轻和快：手上的数字和缺的数字

| 对象 | 数字 | 来源 |
|---|---|---|
| 浮屿 Windows，空闲（0.3.15-beta.4，不算插件宿主） | 私有内存 361 MB，其中 Rust 主进程 33 MB、WebView2 合计 328 MB | [idle-usage.md](../../investigations/performance/idle-usage.md) |
| 浮屿 Mac（0.3.12-beta.1，修之前） | 剪贴板窗口预热的 WebContent 常驻约 41 MB | [macos-memory.md](../../investigations/macos/macos-memory.md)（2026-11-20） |
| 浮屿剪贴板弹窗打开耗时 | **没有对外数字**；有 `FUYU_CLIPBOARD_TRACE`（仅 Windows），Win+V 卡顿排查时列过测法但没留结果 | [clipboard-winv-lag.md](../../investigations/performance/clipboard-winv-lag.md) |
| Raycast 2.13 | 剪贴板搜索快约 50%、内存少约 80%（相对自己旧版） | [更新日志](https://www.raycast.com/changelog/macos/2-13) |
| clipboard-history-mcp（Rust 常驻，无界面） | 约 24 MB，空闲约 1 mW | [README](https://github.com/d-khomenko/clipboard-history-mcp) |
| CrossPaste | 用户报约 500 MB | [#5309](https://github.com/CrossPaste/crosspaste-desktop/issues/5309) |
| Maccy | 用户报 200 条历史进程 11 GB、999 条库 609 MB（未关闭） | [#1240](https://github.com/p0deje/Maccy/issues/1240) |
| EcoPaste | 8 GB 内存笔记本开机后首次唤起卡顿（未关闭） | [#1468](https://github.com/EcoPasteHub/EcoPaste/issues/1468) |

这些数字测法各不相同，不能直接比大小，但能看出两点。一是内存的大头在 WebView，换存储不会改变它；我们 Windows 空闲 361 MB 里 328 MB 是 WebView2，剪贴板只是其中一个窗口。二是**冷打开**（开机后、空闲很久后第一次唤起）是各家共同的软肋，EcoPaste #1468、Win顺「内存紧张的机器放一夜后第一次打开不再慢」（[Releases](https://github.com/LingCore/WinShun/releases)）都在修这个，而我们的弹窗空闲 3 分钟就销毁、Mac 默认不预热，正好落在这个区间。

建议定一个固定测法：Windows 和 Mac 各测冷打开、热打开到第一帧可见的耗时，分 30、500、5000 条（5000 条要等换存储）；空闲 10 分钟的内存；写进 investigations 并在说明里引用。对手在往原生界面迁（[vPaste 2.0 RC](https://github.com/Loxonl/vPaste-desktop/releases/tag/v2.0.0-rc.5) 用 WinUI 3 / AppKit、[EcoPaste 2.0 分支](https://github.com/EcoPasteHub/EcoPaste/tree/refactor/nsgo-migration) 改 Go + AppKit 且只做 macOS、[QcClip](https://github.com/mosheng1/QcClip) 无 WebView），我们不跟着换，但要有数字回答「Tauri 会不会重」。

### 七、岛形态的直接对手，以及浮屿的差别

| 产品 | star（2026-12-05） | 形态 | 剪贴板做法 |
|---|---|---|---|
| [Edge-Drop](https://github.com/Deepender25/Edge-Drop) | 852 | Windows，鼠标碰屏幕边缘展开 | 点卡片贴进当前应用或拖出；每张卡片一条备注，有备注不自动删；8 步真实演示引导；Electron，被质疑体积（[HN](https://news.ycombinator.com/item?id=49078497)） |
| [exuupery/island](https://github.com/exuupery/island) | 208 | Windows 灵动岛，悬停或推到顶边展开 | **从不抢键盘焦点，点条目直接贴在光标处**；同时显示 Claude Code、Codex 等智能体状态 |
| [Rakko](https://github.com/henryyu333/rakko) | 192 | Mac 刘海加 Windows 顶边，Go 写 | ⌃⌥V 搜历史，带来源和图片 OCR，跳过密码管理器；顶边暂存文件；AI 用量卡片和编码智能体钩子 |
| CliperX | — | 「住在灵动岛里的剪贴板」（Show HN，2026-06） | 只见 [HN 帖](https://news.ycombinator.com/item?id=48457344)，细节未核实 |

同一类还有 fly-island（1287★）、zickrian/isle（358★）（`gh search repos`，2026-12-05）。这几家的剪贴板都比我们浅：没有固定键、动作面板、本地转换、打码、空格预览编辑、终端贴图片路径、拼音搜索、局域网互传。Rakko 和 island 也做智能体状态，说明「岛 + 智能体 + 剪贴板」这个组合已经有人想到，我们的优势在每一项都做深了，而不在组合本身。

有两处我们反而落后。一是 island「点了就贴在光标处」：我们岛上剪贴板页点一行只复制，要贴还得自己按 Ctrl+V；独立弹窗才自动粘贴。要先核对岛展开时是否抢焦点，不抢的话「点一行 = 贴到光标处」可以做成选项。

二是 Edge-Drop「碰边缘就展开」和真实应用演示的引导；我们的岛本来就在边上，引导里是否演示剪贴板入口值得看一眼。中文社区里「贴边、跟随鼠标弹出」也一直有人要（[EcoPaste #383](https://github.com/EcoPasteHub/EcoPaste/issues/383)、V2EX 上 PasteNow 的口碑，[V2EX](https://www.v2ex.com/t/1186248)），这和岛的形态天然契合。

### 八、用户在要什么（按声量排）

| 诉求 | 代表 | 我们的状态 |
|---|---|---|
| 历史别丢、留得久 | [Maccy #310](https://github.com/p0deje/Maccy/issues/310) 60 赞、[CopyQ #510](https://github.com/hluk/CopyQ/issues/510) 27 赞 | 上限 500，建议 1 |
| 长期运行不涨内存 | [Maccy #384](https://github.com/p0deje/Maccy/issues/384) 42 赞 74 评、[CopyQ #3247](https://github.com/hluk/CopyQ/issues/3247) | 有空闲测量，缺长期曲线，建议 8 |
| 多选、批量 | [Maccy #239](https://github.com/p0deje/Maccy/issues/239) 36 赞、[EcoPaste #1373](https://github.com/EcoPasteHub/EcoPaste/issues/1373) | 已有管理视图多选 |
| 粘贴可靠（焦点、不认 Ctrl+V、远程桌面） | [Maccy #144](https://github.com/p0deje/Maccy/issues/144)、[CopyQ #3444](https://github.com/hluk/CopyQ/issues/3444)、[Maccy #970](https://github.com/p0deje/Maccy/issues/970) | 建议 3、4、5 |
| 加密、隐私 | [Ditto #171](https://github.com/sabrogden/Ditto/issues/171)、[Clipy #336](https://github.com/Clipy/Clipy/issues/336)、[Maccy #1126](https://github.com/p0deje/Maccy/issues/1126) | 已有打码、排除、截屏隐藏；加密见建议 21 |
| 同步 | [EcoPaste #62](https://github.com/EcoPasteHub/EcoPaste/issues/62)（讨论最多） | 已有收藏、片段、书签同步和局域网文字互传 |
| AI 可选、能用本机模型、数据去向透明 | [PowerToys #46741](https://github.com/microsoft/PowerToys/issues/46741)、[#32948](https://github.com/microsoft/PowerToys/issues/32948) | 建议 14 |

中文用户的硬性要求是免费或买断、本地不联网、无限历史、分组收藏、队列粘贴、跟随鼠标弹出（[V2EX 13 款测评](https://www.v2ex.com/t/1186248)、[少数派](https://sspai.com/post/100668)）；他们的「默认竞品」是输入法自带的剪贴板，短板是图片、搜索、快捷键，正好是独立工具的基本功。在 EcoPaste 的 issue 里，含「微信」的有 50 条，含「拼音」的只有 2 条（[搜索](https://github.com/EcoPasteHub/EcoPaste/issues?q=%E5%BE%AE%E4%BF%A1)），说明粘进微信的兼容性比拼音搜索更常被提起。

### 九、竞品近况速览（2026-11 中旬以后）

| 产品 | 版本 / 日期 | 新东西 |
|---|---|---|
| Paste | 11-17 | Paste Stack 重做（见第五节）；9-28 Intelligent Clipboard 本机模型猜下一条 — [Updates](https://pasteapp.io/updates) |
| Raycast（macOS） | 2.13（11-18）– 2.15（12-03） | MCP 开放剪贴板、AI 能删和置顶、失效条目、接力内容更可靠 — [Changelog](https://www.raycast.com/changelog) |
| Alfred | 6.0（11-18） | 认「信息」里的富文本类型，查看器条数和字号可调 — [Change Log](https://www.alfredapp.com/changelog/) |
| PowerToys Advanced Paste | 0.102.3290（12-01）、0.103 预览（11-10） | AI 合规提示；粘贴为 .jpg — [Releases](https://github.com/microsoft/PowerToys/releases/tag/v0.102.3290) |
| PasteMemo | 1.18（11-19）、1.19（11-25） | 贴边条、拆分、8 秒撤销；更新改发通知 — [Releases](https://github.com/lifedever/PasteMemo-app/releases) |
| Win顺 | 0.60–0.69（12-01 → 12-05，1503★） | 按住选条松手粘贴、读屏 UIA、全屏游戏、冷打开 — [Releases](https://github.com/LingCore/WinShun/releases) |
| ElegantClipboard | 未发版提交（11-27 → 12-04） | 不激活窗口也接管键盘、可替换 Win+V、固定条目书签角标 — [commits](https://github.com/Y-ASLant/ElegantClipboard/commits) |
| EcoPaste | 2.0 分支（最近 11-30，未发版） | Go + AppKit 重写，只做 macOS，不迁旧数据 — [分支 README](https://github.com/EcoPasteHub/EcoPaste/tree/refactor/nsgo-migration) |
| Maccy / Ditto / CopyQ / Win+V / macOS 27 Spotlight | — | 这段时间没有新功能（Maccy 仍 2.8.0，Ditto 仍 3.25.113）— [Maccy](https://github.com/p0deje/Maccy/releases)、[Ditto](https://github.com/sabrogden/Ditto/releases) |

EcoPaste 2.0 只做 macOS，对 Windows 用户等于停止维护（推断）；中文开源 Windows 剪贴板（Win顺、TieZ、ElegantClipboard、WinPaste）都免费、拼更新速度，这是我们在 Windows 上值得接住的一批用户。定价上买断和免费仍比订阅受欢迎，ClipBook 一次性 14.99 美元（[官网](https://clipbook.app/)，2026-12-05）、Pastebot 3 直购 39 美元含一年更新（[9to5Mac](https://9to5mac.com/2026/07/24/tapbots-launches-pastebot-3-with-improved-organization-and-automation-tools/)）。

## 顺手发现

- **`docs/features/clipboard.md` 写「历史默认上限 500 条」**，实际默认 30、范围 5–500（`mod.rs` `DEFAULT_MAX_ITEMS=30`）。
- **`docs/design/clipboard.md` 写「共享屏幕时隐藏」默认开**，2026-11-17（`046a462af`）已改为默认关并迁移旧数据。
- 以上两处在 `HEAD` 里仍是错的；2026-12-05 查看时工作区里这两个文件已经有改正的**未提交**修改（不是本文作者改的），提交时注意别漏掉，也别重复改。
- [macos-platform-apis.md](../macos/macos-platform-apis.md) 2026-11-13 已记过 `accessBehavior`，本文第二节补了 Kopi 的实测结论（`changeCount` 不弹提醒、非主线程调用会崩溃），以后改 Mac 粘贴板代码两篇一起看。
- 弹窗按键处理里没看到输入法组字判断（见第二节），属于读代码的推断，未实测。

## 来源

查询日期都是 2026-12-05，另注的除外。

**竞品官网与更新日志**：[Paste Updates](https://pasteapp.io/updates)；Raycast [Changelog](https://www.raycast.com/changelog)、[2.3](https://www.raycast.com/changelog/macos/2-3)、[2.13](https://www.raycast.com/changelog/macos/2-13)、[Manual](https://manual.raycast.com/clipboard-history.md)；[Alfred Change Log](https://www.alfredapp.com/changelog/)；PowerToys [Advanced Paste 文档](https://learn.microsoft.com/en-us/windows/powertoys/advanced-paste)、[0.102.3290](https://github.com/microsoft/PowerToys/releases/tag/v0.102.3290)；[ClipBook](https://clipbook.app/)；[Pastebot 3（9to5Mac）](https://9to5mac.com/2026/07/24/tapbots-launches-pastebot-3-with-improved-organization-and-automation-tools/)；[Clipbara](https://github.com/mobrava/Clipbara/releases)。

**开源项目**：[EcoPaste](https://github.com/EcoPasteHub/EcoPaste)（及 [2.0 分支](https://github.com/EcoPasteHub/EcoPaste/tree/refactor/nsgo-migration)）、[QuickClipboard](https://github.com/mosheng1/QuickClipboard)、[QcClip](https://github.com/mosheng1/QcClip)、[TieZ](https://github.com/jimuzhe/tiez-clipboard)、[Ditto](https://github.com/sabrogden/Ditto)、[CopyQ](https://github.com/hluk/CopyQ)、[Maccy](https://github.com/p0deje/Maccy)、[CrossPaste](https://github.com/CrossPaste/crosspaste-desktop)、[Clipy](https://github.com/Clipy/Clipy)、[PasteMemo](https://github.com/lifedever/PasteMemo-app)、[Win顺](https://github.com/LingCore/WinShun)、[ElegantClipboard](https://github.com/Y-ASLant/ElegantClipboard)、[WinPaste](https://github.com/eq1024/WinPaste)、[OneClip](https://github.com/One-Clip/OneClip)、[openclip](https://github.com/ganeshmshetty/openclip)、[vPaste](https://github.com/Loxonl/vPaste-desktop)、[Edge-Drop](https://github.com/Deepender25/Edge-Drop)、[exuupery/island](https://github.com/exuupery/island)、[Rakko](https://github.com/henryyu333/rakko)、[Kopi PR #20](https://github.com/code-devanshu/kopi/pull/20)。

**剪贴板 MCP 与 AI**：[clipboard-history-mcp](https://github.com/d-khomenko/clipboard-history-mcp)、[mnardit/clipboard-mcp](https://github.com/mnardit/clipboard-mcp)、[cyanheads/clipboard-mcp-server](https://github.com/cyanheads/clipboard-mcp-server)、[ClipMCP](https://github.com/susmetaa01/clipmcp)、[Copi](https://github.com/Pixlox/Copi)、[code2prompt](https://github.com/mufeedvh/code2prompt)、[nucleo](https://github.com/helix-editor/nucleo)。

**平台文档**：Apple [NSPasteboard.AccessBehavior](https://developer.apple.com/documentation/appkit/nspasteboard/accessbehavior-swift.enum)、[macOS 27.2 Release Notes](https://developer.apple.com/documentation/macos-release-notes/macos-27_2-release-notes)（正文未抓到）；[Michael Tsai 汇总](https://mjtsai.com/blog/2025/05/12/pasteboard-privacy-preview-in-macos-15-4/)；Microsoft [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)、[Clipboard Formats](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats)；[SQLite FTS5](https://www.sqlite.org/fts5.html)；[arboard releases](https://github.com/1Password/arboard/releases)；[rusqlite](https://github.com/rusqlite/rusqlite)；[Rust DefaultHasher](https://doc.rust-lang.org/std/collections/hash_map/struct.DefaultHasher.html)；[KDE Bug 436329](https://bugs.kde.org/show_bug.cgi?id=436329)。

**用户声音**：GitHub issue 见正文各处链接（赞数和评论数是 REST search API 的 `reactions.total_count` 与 `comments`，不分正负表情）；HN [macOS 27.3 辅助功能警告](https://news.ycombinator.com/item?id=50752861)、[Edge Drop 帖评论](https://news.ycombinator.com/item?id=49078497)、[CliperX](https://news.ycombinator.com/item?id=48457344)；V2EX [13 款 Mac 剪贴板测评](https://www.v2ex.com/t/1186248)、[浮贴](https://global.v2ex.co/t/1217742)；[少数派](https://sspai.com/post/100668)；[WPS 社区](https://bbs.wps.cn/topic/55564)。

**本仓库**：[clipboard-managers.md](clipboard-managers.md)、[clipboard-apps.md](clipboard-apps.md)、[macos-platform-apis.md](../macos/macos-platform-apis.md)、[idle-usage.md](../../investigations/performance/idle-usage.md)、[macos-memory.md](../../investigations/macos/macos-memory.md)、[clipboard-winv-lag.md](../../investigations/performance/clipboard-winv-lag.md)；代码基线读自 `src/desktop/ui/features/clipboard/`、`src/desktop/ui/windows/clipboard/`、`src/desktop/tauri/src/clipboard_history/`、`src/desktop/tauri/src/macos/pasteboard.rs`、`packages/plugin-services/src/services/clipboard.mjs`、`packages/plugin-cli/src/app/mcp.mjs`。

**本机**：SQLite 合成基准脚本在本次会话的临时目录（`/private/tmp/claude-501/s/102270762064/scratchpad/bench/`），不进仓库；源码只做了浅克隆阅读，没有保存。
