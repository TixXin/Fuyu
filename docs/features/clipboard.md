# 剪贴板历史、常用短语与链接书签

剪贴板功能是内置插件 `clipboard`（可在 **设置 → 概览** 或 **设置 → 插件** 开关），支持记录文本、HTML、图片与文件复制历史，提供独立弹出窗口（快捷键唤起）与岛上页面两种使用方式。界面约定见 [docs/design/clipboard.md](../design/clipboard.md)，存储结构见 [data-storage.md](../architecture/data-storage.md) 与 [contracts.md](../architecture/contracts.md)。

## 主要能力

- **独立窗口与岛上页面**：默认快捷键唤起居中弹出窗口（支持模糊搜索、按类型筛选、键盘上下选、回车粘贴、空格打开预览窗 `clipboard-preview`）；也可在设置中切换为在岛上直接打开。
- **常用短语（Snippets）与收藏**：支持将常用文本固定为短语、为收藏条目绑定单键快贴（`pinKey`）、添加备注与标签；常用短语与可选的剪贴板文字收藏支持跨设备同步（详见 [sync.md](sync.md)）。
- **链接书签**：自动或手动收录常用网址，支持自定义排序、站点规则与浏览器书签导入/导出（存放在 `clipboard-links.json`）。
- **图片查看与标注**：支持缩放、OCR 识字、轻量标注编辑后重新复制或保存。
- **图片怎么读、什么算图片**（C199，思路借自上游 fly-island）：图片先经 arboard 读 PNG、CF_DIBV5；读不到时 Windows 上再依次读 CF_DIBV5、CF_DIB 经典位图，按不带文件头的 BMP 解码，原始数据和解码后都限 128 MB（`clipboard_history/bitmap.rs`），PrintScreen 和老截图工具放的图也能进历史。从微信、浏览器复制成单个图片文件、已有缩略图的条目，在「图片」筛选、「图片」视图和 `/img` 搜索里也算图片（`fileEntry.ts` 的 `showsImage`），「文件」筛选里照旧有它；原样复制或「复制为文件」时，Windows 上文件还在、能解码就先写位图再写文件路径，画图这类只收图片的地方和资源管理器都能粘贴，Mac 照旧只写文件。
- **源文件已不在的条目**（C206）：文件条目的文件全被删掉或移走时（网络路径和 Mac 的 `/Volumes/` 不查，免得卡住），列表里标「源文件已不在」，原样粘贴时报错说明，按路径复制照常；动作面板「清除源文件已不在的条目」一次删掉这些（收藏的不删，可撤销）。只在发给窗口的副本上算，不写进历史文件。
- **输入法组字**（C206）：剪贴板窗口和管理视图里，拼音等输入法正在组字时，回车、数字、空格交给输入法，不触发粘贴、数字直贴和空格预览。
- **Mac 读取剪贴板的授权**（G1.41）：macOS 15.4 起，系统可能在应用读剪贴板时提示，用户能在系统设置里对每个应用选「询问 / 总是允许 / 总是拒绝」。浮屿探测变化只用 `changeCount`（不触发提示）；命令 `get_pasteboard_access` 在主线程读 `NSPasteboard.accessBehavior`（系统不认这个方法时返回空），剪贴板设置的隐私分组显示当前状态、能打开系统设置；被拒时剪贴板窗口顶上显示「记录已停」。没授权辅助功能时选中条目只复制，提示卡片上可以直接点「以后只复制」关掉自动粘贴，之后不再提示。
- **粘不进去时**（C205）：Windows 上目标窗口以管理员身份运行而浮屿不是时，系统会丢掉模拟的按键，这时只复制，卡片说明「请自己按 Ctrl+V」；目标是远程桌面、虚拟机、远控软件（`popup_place.rs` 的 `REMOTE_PROCESSES`）时多等 350ms 再按 Ctrl+V / ⌘V，让它们的剪贴板同步跟上；动作面板「模拟键入」把没打码的文字逐字打进去（最多 2000 字，换行按回车），给不认粘贴的程序用，Windows 用 Unicode 的 `SendInput`，Mac 用 CGEvent 的 Unicode 字符串。
- **Windows 内联重命名与开始菜单不抢焦点**（C260、D205、D222）：在 Windows 文件资源管理器、桌面图标、文件对话框及标准 `SysListView32` / `SysTreeView32` 内联重命名期间，或 Windows 11 开始菜单 / 搜索浮层打开期间，剪贴板独立弹窗以 `WS_EX_NOACTIVATE` 无焦点模式显示，并通过按需启停的 `WH_MOUSE_LL`（弹窗隐藏即卸载）拦截落在剪贴板弹窗客户区内的左键点击，阻止跨进程 WebView2 子窗口抢走焦点，将点击坐标映射为页面事件直接粘贴回原输入框；固定弹窗（`popupPinned`）已常驻打开后再按 `F2` 重命名并点选条目同样受保护。资源管理器地址栏、普通记事本等常规输入框不触发被动模式，仍保留完整键盘操作。开源文件管理器 Pulse 采用 Direct2D 自绘界面，没有标准 Win32 内联重命名控件祖先链，无法在不影响其搜索与普通浏览键盘操作的前提下可靠区分重命名态，暂不支持自动无焦点重命名粘贴（可先点选复制再手动粘贴）。
- **给智能体改剪贴板**（C207）：`fuyu mcp` 的 `read_clipboard` 返回带 `id`，新工具 `change_clipboard` 能把某一条放回剪贴板、收藏、取消收藏或删除，走本机接口 `POST /v1/clipboard/{id}`；每次都先在岛上弹确认（是谁、做什么、这一条的预览，打码的只给打码后的样子），用户同意才改。AI 改写的设置说明写清了文字会发给快捷翻译里选的服务，本机模型（Ollama、LM Studio）不出这台电脑，打码条目不能用 AI。
- **大选区复制**（D145）：文字本身已经超过单条文字上限（默认 1MB，设成不限时按 4MB）时不再读「HTML Format」，Excel、WPS 不用为浮屿现场生成一份最后会被丢掉的大 HTML；没超的照旧带格式。量法和数字见 [剪贴板性能基线](../investigations/performance/clipboard-performance-baseline.md)。
- **粘贴队列和拆分**（C208）：Ctrl+点击（Mac ⌘点击）或 Ctrl+空格挑出的条目排成底部的「粘贴队列」：带序号，拖左边的把手换顺序，× 跳过一条，「逐条粘贴」（Enter：先贴第一条，之后每次 Ctrl+V / ⌘V 贴下一条）或「全部粘贴」（Ctrl+Enter：按所选分隔符合成一次粘贴），Esc 清空；挑、跳过、换顺序、清空、拆分都能用 Ctrl+Z / ⌘Z 或「撤销」退回。文字条目的动作面板里「拆分进队列」按行、逗号（含中文逗号和顿号）、Tab、自定义分隔符或正则拆开，先预览会拆成哪几段（最多 200 段），Enter 才排进队列；拆出的片段只在队列里，不进历史。
- **文本变换与插件动作**：弹窗内按 `Ctrl+K`（Mac `⌃K`）打开动作面板，内置格式转换、Markdown 转换与 AI 改写，也汇入第三方插件通过 `clipboard.actions` 接缝登记的自定义动作。插件动作默认只对文字条目，登记时写 `kinds: ["image"]` / `["files"]` 的也出现在图片（给原图路径）和文件（给路径）条目上（E93）。
- **插件知道有新复制**（E93）：剪贴板历史记下新的一条时，宿主经 Rust 事件 `clipboard.captured` 让 `clipboard/v1` 发 `captured`：只有 `id`、类型、复制时间、大小、文件个数、是否打码和来源程序名，不带正文；无痕和同步过来的条目不发。插件要正文仍调 `history`。

## 隐私与容量控制

- **隐私过滤**：忽略带系统隐私/排除剪贴板格式的复制内容、自动识别并打码常见密钥特征，支持配置忽略应用列表；隐私、打码、密钥或非文本条目绝不参与跨设备同步。
- **容量限制**：历史默认上限 30 条，可在设置中调到 5–500 条；单条文本上限可在设置中调整（256 KB / 1 MB / 4 MB / 不限），超长 HTML 自动跳过，支持随时暂停记录或清空历史。
- **数据位置**：全部历史、短语与缩略图默认保存在家目录的 SQLite 数据库 `clipboard-history.db`（D147 起默认启用：新装直接用数据库，旧版升级首次启动自动从 `clipboard-history.json` 迁入并将原 JSON 留作备份一周），另有 `clipboard-links.json`、`clipboard-images/` 与 `clipboard-text/`，仅存在本机。设置 → 剪贴板历史 →「导入导出」里的「历史存储方式」可在「数据库」与「JSON 文件」间切换；改回 JSON 文件要先确认，历史整份写回 `clipboard-history.json` 并删掉数据库，旧版本也能读。数据库坏了打不开时，它会被改名为 `clipboard-history.db.broken-<时间>` 留下，剪贴板窗口顶上说明从旧备份恢复了多少条。

## 扩展与实现

- **对外服务**：提供 `clipboard/v1`（`history`、`copyText`、`pasteText`）与扩展接缝 `clipboard.actions`（详见 [services-and-slots.md](../plugins/services-and-slots.md)）。
- **实现位置**：Rust 侧在 `src/desktop/tauri/src/clipboard_history/`，前端在 `src/desktop/ui/features/clipboard/` 与 `src/desktop/ui/windows/clipboard/`。
