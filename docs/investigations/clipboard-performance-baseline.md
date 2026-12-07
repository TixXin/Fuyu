# 剪贴板性能基线：大选区复制和窗口打开

> 状态：大选区复制已改并量过（D145，2026-12-05）；窗口打开耗时和空闲内存的真机数字还没量，量法在下面「窗口打开」。

任务：[D145](../tasks/0-archive/D/D145.md)（issue #1492）。调研依据：[剪贴板下一步](../research/clipboard-next-steps.md)。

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

探针 `src-tauri/examples/clipboard_delayed_probe.rs` 扮演 Excel：用一个消息窗口把 `CF_UNICODETEXT`、`HTML Format`、`Biff12`、`CF_DIB` 都登记成延迟渲染，谁要哪个就现场生成（HTML 的样式照 Excel 的写法）并记下格式、大小和生成耗时；另一个线程照浮屿的顺序读（文件列表 → 文字 → HTML），改前（`before`）总是读 HTML，改后（`after`）按 `reads_html` 的规则读。参数是行数、列数、文字上限（KB）、每种重复几次。

```bash
pnpm heavy -- cargo run --manifest-path src-tauri/Cargo.toml --example clipboard_delayed_probe -- 20000 10 1024 3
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
