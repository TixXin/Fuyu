# 剪贴板性能基线：大选区复制和窗口打开

> 状态：大选区复制已改并量过（D145，2026-12-05）；窗口打开耗时和空闲内存的真机数字还没量，量法在下面「窗口打开」。

任务：[D145](../../tasks/0-archive/D/D145.md)（issue #1492）。调研依据：[剪贴板下一步](../../research/features/clipboard-next-steps.md)。

## 大选区复制（Excel、WPS）

### 浮屿记一条新复制时读什么

`clipboard_history/clipboard_io.rs` 的 `read_clipboard_capture`，两个平台同一份：

1. 开着「记文件」时读文件列表（Windows 是 `CF_HDROP`，没有就跳过）。
2. 读文字（Windows 是 `CF_UNICODETEXT`）。有文字就不再看图片，所以 Excel 提供的位图、EMF、Biff12 这些格式我们从来不要。
3. 开着「记格式」（`captureHtml`，默认开）时读「HTML Format」。

Excel、WPS 的这些格式都是**延迟渲染**：复制时只登记格式，谁来读，它们才现场生成。大选区的 HTML 带每个单元格的样式，是文字的十几倍；它常常超过「单条文字上限」（设置里的 `maxTextKb`，默认 1MB），存的时候被 `cap_text` 丢掉。也就是说，改之前我们会逼 Excel 生成一份几十上百 MB、最后又不用的 HTML。生成这段时间 Excel 停住不动、选区的虚线框会闪。

### 改了什么

`reads_html`：文字本身已经超过单条文字上限时，不再读 HTML；上限设成「不限」时按 4MB 算（`UNCAPPED_HTML_TEXT`）。文字没超的照旧带 HTML，所以小选区粘回去还是表格。超了上限的文字本来就会被截断、HTML 本来就会被丢掉，存下来的东西和以前一样。

### 怎么量

探针 `src/desktop/tauri/examples/clipboard_delayed_probe.rs` 扮演 Excel：用一个消息窗口把 `CF_UNICODETEXT`、`HTML Format`、`Biff12`、`CF_DIB` 都登记成延迟渲染，谁要哪个就现场生成（HTML 的样式照 Excel 的写法）并记下格式、大小和生成耗时；另一个线程照浮屿的顺序读（文件列表 → 文字 → HTML），改前（`before`）总是读 HTML，改后（`after`）按 `reads_html` 的规则读。参数是行数、列数、文字上限（KB）、每种重复几次。

```bash
pnpm heavy -- cargo run --manifest-path src/desktop/tauri/Cargo.toml --example clipboard_delayed_probe -- 20000 10 1024 3
```

`pnpm heavy` 把它转到 Windows 远程机，在 SSH 的会话 0 里跑，用的是那个会话自己的剪贴板，不碰桌面上用户的剪贴板和正在运行的浮屿。每一轮输出一行 JSON：`readMs` 是读完一次的耗时，`rendered` 是被逼出来的格式。探针是 debug 构建，生成耗时只用来比较前后；真 Excel 生成 HTML 要算格式，比探针慢得多，所以真机上省下的时间只会更多。

### 数字（2026-12-05，Windows 11，RTX 5070 那台，10 列，上限 1MB）

| 选区 | 文字 | 改前：读一次 | 改前逼出的 HTML | 改后：读一次 | 改后逼出的 HTML |
|---|---|---|---|---|---|
| 2000 行 | 0.15 MB | 19 ms | 2.8 MB | 19 ms | 2.8 MB（没超上限，照旧要） |
| 2 万行 | 1.7 MB | 202–205 ms | 28 MB | 133–134 ms | 不要 |
| 10 万行 | 9.0 MB | 1057–1071 ms | 142 MB | 712–873 ms | 不要 |

每档改前、改后各 2–3 轮，彼此相差不到 2%（10 万行改后第二轮多出的 160ms 在生成文字那一步，不在读 HTML）。所有轮次里 `CF_DIB`、`Biff12` 一次都没被要过。

### 还没在真 Excel、WPS 上量

远程那台没装 Excel 和 WPS（装软件要用户同意，Excel 还要授权）。真机上的看法：

1. 在 Excel 里选 10 万行 × 10 列，Ctrl+C，看 Excel 卡多久、选区虚线框闪不闪；装了这次改动的浮屿和旧版各试一次。
2. WPS 表格同样试一次。
3. 选 50 行复制、贴进 Word：还是带格式的表格（没超上限，HTML 照旧记）。

## 窗口打开（冷打开、热打开、空闲内存）

### 现成的打点

D79、D78 加的打点（见 [clipboard-winv-lag.md](clipboard-winv-lag.md)）：启动前设环境变量 `FUYU_CLIPBOARD_TRACE=1`，每次唤起剪贴板窗口都往数据目录的 `clipboard-open-trace.log` 追加一行 `open`（从快捷键消息到达，经 toggle 各段、显示、拿到焦点，`total` 是总耗时）和一行 `first-frame`（页面收到打开事件后画出第一帧：`page`、`since-show`）。

### 量法

两个平台都要，量的时候不开别的重活：

1. 退出岛。Windows 在 PowerShell 里 `$env:FUYU_CLIPBOARD_TRACE='1'`，Mac 在终端里 `FUYU_CLIPBOARD_TRACE=1 open -n /Applications/Fuyu.app`（或者 `pnpm build:exe` 出的包），从同一个窗口启动。
2. **冷打开**：启动后等 30 秒，第一次按 Win+V / 剪贴板快捷键，记这一次的 `total` 和 `since-show`。
3. **热打开**：接着连续唤起、关上 10 次，取中位数。
4. 历史 30 条测一轮；设置里把保留条数调到 500、复制到满（夹 20 张图）再测一轮。
5. **空闲内存**：窗口关着放 1 分钟，Windows 看任务管理器「详细信息」里 `fuyu.exe` 和它的 `msedgewebview2.exe` 子进程的「内存（专用工作集）」之和；Mac 看活动监视器里 Fuyu 和它的 WebContent 进程的「内存」之和。30 条、500 条各记一次。
6. 结果按下表填回本节。

| | Windows 30 条 | Windows 500 条 | Mac 30 条 | Mac 500 条 |
|---|---|---|---|---|
| 冷打开 `total` / `since-show` | | | | |
| 热打开中位数 | | | | |
| 空闲内存 | | | | |

### 为什么这次没量

这一项要重启正在用的岛、往真实历史里塞 500 条测试数据：发布版没有单独的数据目录（独立数据目录的 lane 只有 debug 构建有，debug 构建的数字不能当基线），所以没在用户的两台电脑上动手，留给用户醒来后决定在哪台、什么时候量。

### 补测：Windows 默认历史下的外部耗时与 60 秒空闲内存（2026-12-07）

win-agy-6 在 `tixxin-computer`（Win11 专业工作站版，i5-14600KF，RTX 5070，安装版 `0.3.16-beta.12` + 默认 `%USERPROFILE%\.fuyu`，未改 `FUYU_HOME`、未读剪贴板历史、未注入 30/500 条测试数据）上做了一轮不碰数据目录的外部实测：

- 配置状态：独立窗口、标准宽度、`启动时预先准备剪贴板窗口` 开、备用快捷键 `Ctrl+Shift+W` 开。
- 测法：在桌面会话 1 重启安装版 `fuyu.exe`，等 30 秒后发 `Ctrl+Shift+W`，以 1 ms 轮询纯 Win32 `EnumWindows` + `IsWindowVisible` / `GetForegroundWindow`（不读 UIA 文本、不截屏），量完按 `Esc` 收起；先测 1 次冷打开，再连续测 10 次热打开取中位数；最后关窗静置 60 秒，取 `fuyu.exe` 及其所有 `msedgewebview2.exe` 子进程的 `WorkingSetPrivate` 之和。
- **冷打开**（启动 30 s 后首次 `Ctrl+Shift+W`）：窗口可见 **`87.4 ms`**、获得前台焦点 **`100.5 ms`**。
- **热打开**（连续 10 次 `Ctrl+Shift+W` → `Esc`）：10 次窗口可见/获焦耗时分别为 `32.8、36.5、33.5、32.7、32.5、33.1、32.9、33.4、48.5、35.2 ms`，中位数 **`33.2 ms`**（全部按 `Esc` 正常隐藏）。
- **空闲内存**（弹窗关闭 60 秒后 `WorkingSetPrivate`）：`fuyu.exe`（19.58 MB）+ 8 个 `msedgewebview2.exe`（187.94 MB）= **`207.52 MB`**（若计入插件宿主 `node.exe` 38.54 MB 与系统监控子进程 `powershell.exe` / `conhost.exe` 34.36 MB，整棵进程树为 `280.42 MB`）。
- **为什么上表仍留空**：
  1. 安全钩子禁止代理直接读写 `%USERPROFILE%\.fuyu`，因此既未读取 `FUYU_CLIPBOARD_TRACE=1` 写入该目录的 `clipboard-open-trace.log`（`total` / `since-show`），也未备份/替换 `clipboard-history.json` 去塞 30 条 / 500 条测试数据（未备份不可污染用户真实历史），且本轮约束不改 `FUYU_HOME`。
  2. 本机未安装 Excel 与 WPS，按真机规矩不装软件，故真 Excel / WPS 10 万行复制仍待装有两者的机器补测。

