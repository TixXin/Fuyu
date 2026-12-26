---
status: active
last_reviewed: 2026-12-23
---

# 行为清单：截图、AI 和媒体（Rust 重写验收用）

改写成全 Rust 时，拿这份逐条对：现在的浮屿怎么表现，换一套代码后哪些必须一样。

- 以代码为准，基线是 `8350aaa57`（2026-12-23），之后到 `b2ed0c930` 的修复逐笔补过。提交号都能用 `git show` 查。
- 没亲眼在代码或提交里看到的，写「没核实」。没有在真机上跑过任何一条。
- 只写现状，不写怎么重写。

## 先看这几条：全篇通用

| 项 | 现状 |
|---|---|
| 设置放哪 | 大多在 `fuyu-settings`（一个 JSON），以家目录 `settings.json` 为准，各窗口 `localStorage` 是镜像；内置插件的开关和 `config` 在家目录 `plugins-v3/plugins.yml` |
| 家目录 | 默认 `~/.fuyu`；便携版和 `FUYU_HOME` 会改它 |
| 同步四种 | **同步**；**首次**（`firstMergeOnly`：只在设备第一次合并时带过去，之后各管各的）；**可选**（用户开了那一组才同步）；**本机**（不同步）。清单是 `src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json`，没列的就是本机 |
| 功能开关 | 音乐、翻译、截图、设备提醒、音量提示、占用提示的开关都是**首次** |
| 内置插件的 `config` | 不同步；名单同步只收带 `@` 包名的插件 |
| 默认关着的 | `builtins.json` 里标了 `defaultOff` 的：快问（`ask`）、文字动作、大写锁定、中心图案、本地接口，还有不在本篇的 `session-ring`、`claude-usage`、`cc-connect`、`ssh-tunnel`、`app-notices`。没标、靠自己的设置默认关的：截图（`screenshotEnabled`）、语音输入（`fuyu-voice-input.enabled`）、桌面组件（`fuyu-desktop-widgets.enabled`，插件本身是开的） |
| 岛关掉（`desktop-forms.json`） | 岛窗口真的销毁。画在岛上的短提示不显示；要紧的提醒改发系统通知；独立窗口照常 |

## 一、截图

### 一句话

按快捷键把所有屏幕定住，框一块或点一个窗口，标注后复制、保存、贴住、识字、翻译、问 AI、长截图或录屏。

### 设置项（五节共用）

开关：`fuyu-settings.screenshotEnabled`，默认 `false`，只在首次合并时带过去（`firstMergeOnly`）；它是内置插件 `screenshot` 开关的镜像。`fuyu-settings.screenshotGuides`，默认 `true`，同步。

`fuyu-screenshot-settings`（界面读写 `src/desktop/ui/features/screenshot/settings.ts`，后台读 `src/desktop/tauri/src/screenshot/preferences.rs`）：

| 字段 | 默认 | 范围 | 同步 |
|---|---|---|---|
| `shortcuts` | `region` Ctrl+Shift+1、`copy` 2、`text` 3、`translate` 4、`long` 5、`record` 6、`fullscreen` 7；`last`、`delayed`、`pins` 为空 | 最多 64 字，空 = 关；类型不对或太长回默认 | 否 |
| `printScreen` | `false` | 开关，只有 Windows 有用 | 可选组 `screenshotCapture`，默认不同步 |
| `delaySeconds` | 3 | 3 / 5 / 10 | 是 |
| `saveFolder` | 空 = 图片\浮屿截图（英文 `Fuyu Screenshots`） | 最多 1024 字，绝对路径，不能有 `..` | 否 |
| `saveFormat` | `png` | `png` / `jpeg`（质量 90）/ `webp` | 是 |
| `fileName` | 空 = `Fuyu_{date}_{time}` | 最多 120 字；可用 `{date}` `{time}` `{app}` `{title}` | 是 |
| `afterSelect` | `toolbar` | `toolbar` / `copy` / `save` / `both`；只管 `region` 和 `last` | 是 |
| `cardSeconds` | 3 | 0 / 3 / 5 / 8 / 15 / 30；没有 `version: 2` 的旧数据按 3 | 是 |
| `historyDays` | 7 | 0 / 1 / 7 / 30 / 90 | 是 |
| `historyText` | `true` | 开关 | 是 |
| `agentSource` | `true` | 开关 | 是 |
| `restorePins` | `true` | 开关 | 是 |
| `askAi` | `false` | 开关 | 是 |
| `shortcutPanel` | `open` | `open` / `collapsed` / `off` | 是 |
| `shortcutCorner` | `bl` | `bl` / `br` / `tl` / `tr` | 是 |
| `record` | `fps` 30、`quality` `standard`、`systemAudio` 开、`microphone` 关、`format` `mp4`、`ownWindows` 关 | `fps` 30 / 60；`quality` `standard` / `high`；`format` `mp4` / `gif` | 可选组 `screenshotCapture`，默认不同步 |
| `version` | 2 | | 否 |

一个字段坏了只有它回默认，别的不受影响。

其他键：

| 键 | 内容和默认 | 同步 |
|---|---|---|
| `fuyu-screenshot-annotation` | `color` `#FF3B30`；`level` 1（0–2）；`fill` `none`（`none` / `soft` / `solid`）；`box` 关；`recent` 最多 5 个颜色 | 是 |
| `fuyu-screenshot-beautify` | `enabled` 关；`background` `ocean`（另有 `transparent` `white` `light` `dark` `sunset` `grape` `forest`）；`padding` 48（0–120）；`radius` 12（0–32）；`shadow` 开；`ratio` `free`（另有 `16:9` `4:3` `1:1`） | 否 |
| `fuyu-screenshot-last-region` | `window`、`width`、`height`、`rect` | 否 |
| `fuyu-screenshot-ask-consent` | 同意过的 AI 服务，最多 32 个（服务 id 或 `custom:<host>`） | 否 |

`fuyu-screenshot-settings` 和 `fuyu-screenshot-annotation` 进设置备份，另外三个不进。

### 看得到的行为

**入口**

| 从哪开始 | 行为 |
|---|---|
| 全局快捷键 | 见上表；Windows 上绑成 Ctrl+Shift+数字的，小键盘数字也算，别的组合不算。倒数中再按 `delayed` 是取消，录屏中再按 `record` 是停止 |
| 单按 PrintScreen | Windows，要先在设置里打开 |
| 托盘「截图」 | 等 250 ms 再开始；另有 3 / 5 / 10 秒延时 |
| 岛头部的剪刀 | 岛先收起，260 ms 后开始；右键选延时 |
| `screenshot_start` | `region` `copy` `text` `translate` `long` `fullscreen` `record` `last`。`fullscreen` 先选好鼠标所在的整块屏，`last` 先选好上次的区域，都再出工具条；`afterSelect` 管 `last`，不管 `fullscreen` |

**平常**

- 所有屏幕先定住，每个屏幕一个选区窗口；鼠标下的窗口和控件自动框出，滚轮换层级。
- 拖动框选，最小 4 px；Shift 变正方形或保持比例；宽高可以直接输入。
- 放大镜显示颜色，C 复制色值；按住 M 量距离。F 选整个屏幕、G 切换 GIF 只在录屏选区里有用，普通截图里没有作用。
- `?` 或 F1 开关快捷键提示卡，结果记进 `shortcutPanel`。
- 框内双击、Enter、Ctrl+C 复制；Ctrl+S 保存；T 贴住；Ctrl+Z / Y 撤销重做；Esc 取消。
- 工具键：R E L A P H I X B S Z N。
- 右键一次退一步：取消选中的标注 → 放下工具 → 清掉选区 → 取消截图。
- `copy` `text` `translate` 这类快速模式松开鼠标就完成。
- 复制同时放进图片（CF_DIB）、`PNG` 和文件，Mac 上是 PNG 和文件；历史关掉时不放文件。
- 存成 `jpeg` 时扩展名是 `.jpg`，透明处垫白；`webp` 是无损的。
- 收起条上出现「截图已复制 / 已保存」，停 `cardSeconds` 秒（0 = 不显示），鼠标移上去不走。可拖出文件、放进暂存、发给 Agent、点插件加的按钮、关掉。
- 发给 Agent：只有一个本机会话就直接发，多个出菜单，没有就变灰。内容是附言、「来源：应用 — 标题」、网址和带引号的路径；整段超过 4000 字时不截断，附言和来源都不要，只贴带引号的路径。没有附言也没有来源时同样只贴路径。
- 翻译：结果显示在岛上；原位翻译把译文盖在原文上，三档切换，撤销可去掉，只发文字。同方向的文字块合成一次请求，每次不超过 5000 字，放不下就分几次发，同时最多三个，发往本机的服务一次一个，截图或窗口关掉后不再发剩下的；单独一块就超过的，在空白或标点处断开。有一段失败时，译好的照样盖上，失败的留原文，并提示有几段没译、为什么，这时按钮变成「再译没译出来的几段」，点了只补这几段；全失败才只报错。提示最多三行、不撑宽工具条，全文在悬停提示里；贴图和剪贴板预览里字越多停得越久，最多 15 秒。
- 问 AI：图片长边最多 1600（JPEG 0.85），识别文字最多 8000 字，问题最多 2000 字；最多带 8 轮（第一轮加最近 7 轮），总共 19000 字。只有要把图片发给云端服务时，每个服务第一次要同意，也可以选只发文字；模型不能看图时直接发识别出的文字，不问；本机服务不问。
- 自动打码：邮箱、电话、IP、密钥、带标签的值、32 位以上且同时有大写、小写字母和数字的长串。二维码也在本机识别。
- 历史页 `screenshots`：最多 100 张，按天分组，按文字搜；点一下复制，拖 5 px 以上拖出文件，可贴住、删除。选「不保留」时问要不要删已有的。

**空、出错、断网**

| 情况 | 表现 |
|---|---|
| 没有历史 | 「还没有截图」；搜不到显示「没有截图里有「…」」 |
| `last` 但没截过 | 提示这块屏幕上还没有上次的区域 |
| 功能关着 | `screenshot_start` 返回 `screenshot.off`，托盘项变灰 |
| 没权限或一块屏都截不到 | 只写日志；只有一块屏失败时，别的屏照常 |
| 保存失败 | 选区窗口留着并显示错误，可以再试 |
| 历史设为 0 天 | 复制后没有卡片；存成 PNG 才有卡片 |
| 翻译没配密钥 | 提示去配置；服务不可用显示「AI 服务当前不可用，暂时无法翻译截图」 |
| 问 AI 时没有文字，模型也不能看图 | 什么都不发 |
| 断网 | 截图、标注、识字、二维码、打码、历史都照常；只有翻译和问 AI 报错，已收到的半截回答留着 |

**岛的状态**

| 岛 | 表现 |
|---|---|
| 收起 | 提示在收起条里 |
| 展开 | 不盖东西在面板上；截图时面板保持打开，岛也在定住的画面里 |
| 贴边 | 截图卡片让岛出来（`reveal: always`）；识字那一行是 `reveal: allowed`；延时倒数和录屏提示没登记 `reveal`，按代码不会让岛出来 |
| 关掉 | 快捷键、托盘、复制、保存、贴住、历史都能用；没有卡片、识字那一行、延时倒数、录屏提示和「没送到」提示，也不改发系统通知；截图翻译会临时打开岛 |

### Windows 和 Mac 的不同

| | Windows | Mac |
|---|---|---|
| 截屏 | GDI；独占全屏或黑图时用 WGC；HDR 屏用 WGC 再压亮度 | ScreenCaptureKit |
| 权限 | 不用 | 屏幕录制；第一次弹系统框，之后打开隐私设置页 |
| 选区窗口 | 藏起来留 3 分钟再用 | 每次销毁 |
| PrintScreen、小键盘数字 | 有 | 没有 |
| 坐标 | 物理像素 | 点，按倍率换成像素 |
| 单个窗口的阴影 | 自己画 | 用系统的 |
| 控件识别 | UI Automation，最多 8 个窗口、每个 4000 个控件、2.5 秒 | 辅助功能接口，数量和时间上限和 Windows 一样 |
| 历史文件 | 普通文件 | 只有本人能读 |
| 两个浮屿同时开 | 让出快捷键 | 无 |

### 必须保住的规则

**取消和按键**

1. Esc 总能关掉选区窗口，不管键盘焦点在哪（394cc9b6e）。
2. 任何一块屏上有没保存的标注，Esc 先提示，3 秒内再按一次才关（fc5bafe45、e6af3d309）。
3. 选区窗口有焦点但页面不响应时，2 秒内按三次 Esc 强制关；有没保存的标注时，按满三次先提示，3 秒内再按满三次才关。窗口没有焦点时一次就算，有没保存的标注也先提示。查不出焦点在哪时不算。按住不放不算第二次（fc5bafe45、782bbec73）。
4. 提示出来后，有焦点的窗口仍自己处理 Esc（782bbec73）。
5. 截图换了以后才到的 Esc 结果作废，同时只显示一条提示（d7616c2ee）。
6. Esc 只关它对应的那次截图，不关长截图和倒数（5f82f07d0）。
7. 选区还没显示时按 Esc 也算取消（f788273aa）。
8. Mac 上不用先点一下，Esc 就能取消（425869f11）。
9. 一次按键只完成一次截图，按多久都一样（faa491d6c）。
10. 上一次正在关闭时按的快捷键要补上，不能丢：结束前 250 ms 内按的算；还没开始就取消的，1 秒内按的算（1b8ee5ff8）。
11. 面板刚弹出 350 ms 内点到剪刀不算（394cc9b6e）。
12. 设置里录快捷键时，小键盘数字和 PrintScreen 只被录下，不触发截图（f15bf9bed）。
13. X 是马赛克，按住 M 仍是测量（4fad58c43）。

**结果不能丢**

14. 已存成文件、只是复制失败，仍算保存成功（12f6f6db0）。
15. 剪贴板被别的程序占用时稍等再试（Windows 上共 10 次，每次隔 10 ms）；还不行就说明，并把结果留下（20b378e94）。
16. 历史删除失败要告诉用户，哪怕用户已经改了选择（6bd5c6e02）。
17. 旧版本同步来的「7 天」不能盖掉「不保留历史」（612ba4243）。
18. 问 AI 聊久了丢掉旧的轮次，截图一直带着（4563ebc8f）。
19. 原位翻译能用插件提供的翻译引擎：截图窗口直接问插件宿主（e61b9a024）；贴图和剪贴板预览窗口不连宿主，由后台代问一次（C351）。
20. 自动选方向时每段文字各判各的（c031ab806）。
21. 截图关掉后，待办用的 `todos/v1` 照常提供（532cfb609）。

**窗口和画面**

22. 每个选区窗口只收自己那块屏的消息；贴图、目标、长截图进度也只发给对应窗口（8a0550d26、275488067）。
23. 页面开始监听后才去取窗口目标（247e40fda）。
24. 正在销毁的选区窗口不能再用（492e0bc33）。
25. 功能关掉时，藏着的选区窗口也要销毁（a055066a7）。
26. 不提前建截图和贴图窗口，也不出现重复的窗口（4d00b60e3、e88766a2b）。
27. Windows 上选区窗口要拿到前台，不然 Esc、Enter 和工具键没反应（caeabdc16）。
28. Mac 上别的屏的选区窗口不抢焦点，不用先点一下就能框窗口（c08e613eb、9bca35489）。
29. HDR 屏截出来不能过曝，区域截图也一样（34a62b192、0ac8ed046）。
30. 打开时屏幕不闪，取消时没有缩小动画，Mac 上没有窗口出现动画（c4b7e8cfc、79219a4d7、4ff2ca303）。
31. Mac 选区窗口一建好就是那块屏的大小和位置，藏着时也不降速（49518f522、0a9f929ba）。
32. 换到不同缩放的屏幕，窗口大小要对；Mac 上先改大小再移动（492ff6b19、aece77697）。
33. 系统文字放大不能让窗口内容被裁（6d516f464）。
34. 移动鼠标时不能每次都重读整张画面（9fb99bd9d）。

**和岛、别的窗口**

35. 岛留在定住的画面里，打开的面板不收起（a5abf4bf7）。
36. 选区窗口不能被当成全屏游戏（b0043bc90）。
37. 截图前清掉岛上的拖动和悬停提示（f9c7c81b0）。
38. 剪贴板窗口开着时要截进去，截完还开着（ed815d448、991dcc615）。
39. 截图提示放在收起条里，默认 3 秒（6171e466a）。
40. 延时菜单不能超出岛的边缘（57437694c）。
41. 快捷键提示卡框选前后一样大、内容一样，褪色后也能拖（69a6e34fa）。

### 数据和对外接口（五节共用）

**窗口**：`screenshot-<n>`（`?window=screenshot`）、`pin-<id>`（`?window=pin`）。

**命令**

| 组 | 命令 |
|---|---|
| 开始 | `screenshot_shortcut_status`、`screenshot_start(mode)`、`screenshot_start_delayed(seconds?)`、`screenshot_cancel_delay`、`screenshot_delay_status` |
| 选区窗口 | `screenshot_session`、`screenshot_frame(part?)`（每块 8 MiB）、`screenshot_targets`、`screenshot_overlay_ready(session)`、`screenshot_overlay_unsaved(session, unsaved)`、`screenshot_any_unsaved(session)`、`screenshot_overlay_pointer_left`、`screenshot_finish`、`screenshot_cancel(session?)`、`screenshot_find_words(x, y, width, height)`、`screenshot_read_qr` |
| 长截图 | `screenshot_long_bar(x, y, width, height)`、`screenshot_long_direction(horizontal?)`、`screenshot_long_pause(paused?)`、`screenshot_long_end(action, folder, folderName, format, fileName)`，`action` 为 `copy` / `save` / `cancel` |
| 历史和文件 | `screenshot_history`、`screenshot_history_copy(path)`、`screenshot_history_pin(path)`、`screenshot_history_delete(path)`、`screenshot_drag(path)`、`screenshot_paste_to_front(path, text?)` |
| 待办和笔记的图片 | `screenshot_keep(path)`、`screenshot_kept_image(path)`、`screenshot_import_kept_image`（原始内容，头 `x-file-name`、`x-ocr`）、`screenshot_paste_kept_image(ocr?)`、`screenshot_kept_text(path)`、`screenshot_remove_kept_image(path)` |
| 贴图 | `screenshot_pin_info`、`_image`、`_ready`、`_zoom(scale, anchorX, anchorY)`、`_click_through(through)`、`_copy`、`_save(folder, folderName, format, fileName)`、`_close`、`_turn`（`left` / `right` / `flipX` / `flipY`）、`_collapse(collapsed)`、`_reserve(width, height)`、`_replace`（原始内容，头 `x-width`、`x-height`）、`_opacity`、`_words`、`_text`、`_beautify(style)`（以上都以 `screenshot_pin` 开头）、`screenshot_pins_toggle`、`screenshot_pins_close_all` |
| 录屏 | `screen_recording_start(request)`、`_pause(paused)`、`_stop`、`_status`、`_copy_file(path)`、`_read_preview(path)`、`_export_mp4(request)`、`_export_gif(request)`、`_discard`（都以 `screen_recording` 开头） |
| 识字 | `ocr_language_status`、`ocr_open_language_settings` |

**`screenshot_finish` 的头**：`x-action`（`copy` / `save` / `pin` / `text` / `translate` / `long` / `record`）、`x-left` `x-top` `x-width` `x-height`、`x-patch-left` `x-patch-top` `x-patch-width` `x-patch-height`、`x-window-shadow`、`x-window-id`、`x-beautify`、`x-folder`、`x-folder-name`、`x-save-format`、`x-file-name`、`x-also-copy`；录屏另有 `x-fps`、`x-quality`、`x-system-audio`、`x-microphone`、`x-format`、`x-own-windows`。

**事件**

| 事件 | 内容 |
|---|---|
| `screenshot-session`、`screenshot-ended`、`screenshot-targets`、`screenshot-escape-confirm`、`screenshot-selecting` | 选区窗口用；`screenshot-ended` 只有 Windows 发，Mac 直接销毁窗口；最后一个是页面之间发的 |
| `screenshot-pin-assigned` | 贴图窗口领到图片 |
| `screenshot-long`、`screenshot-long-progress` | 长截图 |
| `screenshot-taken` | `path`、`thumbnail`、`saved`、`uncopied`、`source` |
| `screenshot-undelivered` | `missed`（`copy` / `save` / `copyAfterSave` / `text`）、`kept`、`text` |
| `screenshot-text`、`screenshot-translate`、`screenshot-history-changed`、`screenshot-shortcut-status` | |
| `screenshot-delay-state` | `active`、`remaining`、`total` |
| `recording-state` | `phase`（`idle` / `countdown` / `recording`）、`countdown`、`paused`、`elapsedMs`、`sinceMs`、`microphoneMissing` |
| `recording-finished` | `summary`、`error`；`summary` 是 `{path, width, height, seconds, frames, repeats, dropped, hardware, systemAudio, microphone, stopped}`，`stopped` 为 `diskFull`、`displayChanged` 或 `null` |

页面内事件：`fuyu-screenshot-settings-changed`。

**错误码**：`screenshot.off` `.closed` `.nothingSelected` `.pinClosed` `.saveFolder` `.failed` `.historyGone`；`recording.busy` `.idle` `.failed` `.diskFull`（带 `megabytes`）`.invalidRange` `.invalidFile` `.trimUnavailable`（Mac 上没装 ffmpeg）。快捷键问题：`invalid`、`duplicate`、`taken`；最多绑 16 个。

**文件**

| 位置 | 内容 |
|---|---|
| `screenshots/*.png`，旁边的 `<名>.thumb.txt`、`<名>.words.json` | 历史、缩略图、识别出的文字（坐标 0–1） |
| `screenshots/kept/*.png` | 待办和笔记的图片；导入最大 25 MB，解开后最大 128 MB；收 PNG / JPEG / WebP / GIF / BMP |
| `screenshot-pins/pins.json` 和 PNG | `{version: 1, pins: [{file, x, y, width, height, margin, density, opacity}]}` |
| 视频\浮屿录屏（英文 `Fuyu Recordings`） | `Fuyu_YYYY-MM-DD_HH-MM-SS.mp4` / `.gif`，重名加 `_2` |
| 临时 `fuyu-recording-<pid>.mp4`、`fuyu-recording-cache` | 录制和剪辑的中间文件 |

**给插件的服务**

| 服务 | 内容 |
|---|---|
| `screenshot.actions/v1` | `list` / `run`，事件 `changed`；动作 id 符合 `^[a-z][a-z0-9._-]{0,62}$` |
| `ocr/v1` | `recognize` / `readQr`；权限 `ocr:read`；受限插件只能传 `imageDataUrl`；每 10 秒最多 20 次；图最大 20 MB、边长 16384、6400 万像素；超时 20 秒 / 15 秒 |
| `capture/v1` | `permissions` / `displays` / `targets` / `capture`；权限 `capture:screen` 加用户授权，受限插件一律拒绝；10 秒内 `capture` 最多 10 次、别的最多 30 次；有记录；锁屏时拒绝 `capture`；`maxWidth` 64–4096，默认 1920；区域边长最大 16384；`jpeg` 质量默认 85；结果最大 10 MB，超时 15 秒 |

内置插件 `screenshot` 关掉时：取消长截图，结束选区，后台停掉录屏，先把还开着的贴图记下来，再关掉贴图；再打开时和重启后一样放回（`restorePins` 开着才放），见「贴图」规则 8。桌面组件：`screenshot-recent`。

### 能直接搬的测试

- 纯规则（只引用纯模块）：`tests/unit/screenshot/` 全部 31 个文件（后缀 `.test.mjs`，下面几节写文件名时省略）。其中 `screenshot-fresh-panel-click` 有一段靠界面属性，`screenshot-actions`、`screenshot-host-actions` 要插件宿主。
- 纯规则（Rust，应用）：`src/desktop/tauri/src/screenshot/` 下的 `tests.rs`、`delay.rs`、`deliver.rs`、`early_escape.rs`、`hotkeys.rs`、`preferences.rs`、`qr.rs`、`targets_macos.rs`；有几条会写临时文件，`tests.rs` 里 HDR 结构布局那条绑系统。
- 纯规则（Rust，内核）：`src/desktop/tauri/crates/fuyu-kernel/src/screenshot/` 下的 `beautify.rs`、`blank.rs`、`window_shadow.rs`。
- 绑在界面上：`tests/regression/screenshot/` 的 screenshot-ask、-card、-escape、-finish-once、-history、-measure、-overlay。

### 和文档对不上的

1. `docs/architecture/contracts/clipboard-media.md` 还把 `screenshot_configure`、`screenshot_pins_remember` 列为现有命令，代码里没有；`builtin-plugins.md` 写的是已删除。
2. 同一份文档第一条里的 `screenshot_copy`、`screenshot_copy_pixels` 已被 `screenshot_finish` 取代，文档在下一条里写明了。
3. 同一份文档的契约分散在几条里，后面的条目补了 `long`、`record`、`last`；快捷键动作 `delayed` 没写。
4. `builtin-plugins.md` 写翻译关掉时显示「快捷翻译已关闭」，代码里是「AI 服务当前不可用，暂时无法翻译截图」。
5. `island-off.md` 的「不再显示」清单没写截图卡片、识字那一行、延时倒数和录屏提示。

## 二、贴图

### 一句话

把截图钉在屏幕最上层，可以缩放、旋转、调透明、标注、识字，重启后还在。

### 设置项

用「截图」一节的 `restorePins`、`shortcuts.pins`（默认空）、`saveFolder`、`saveFormat`、`fileName`。美化样式见 `fuyu-screenshot-beautify`。

### 看得到的行为

| 操作 | 结果 |
|---|---|
| 滚轮 | 每格 1.1 倍，0.1–8 倍，以鼠标处为中心；离 1 倍不到 0.02 时吸到 1 倍 |
| Ctrl+滚轮 | 调透明度，每步 0.1，界面最低 0.2 |
| 收着或标注时滚轮 | 不起作用 |
| 右键菜单 | 复制、保存、原大小、标注、识字、左右旋转、两种翻转、美化、收起 / 展开、鼠标穿透、全部藏起、关闭、全部关闭；美化和穿透只能从这里进 |
| 拖动 | 整张图都能拖 |
| 双击（350 ms、6 px 内）或 M | 收成 56 px 的小块，再来一次展开 |
| 1 / 2，3 / 4 | 左右旋转，左右上下翻转；收着或标注时不行 |
| Space，O | 标注；识字 |
| Ctrl+C / S / 0 | 复制 / 保存 / 回到原大小 |
| T | 藏起或显示全部；岛有焦点时按 T 也行 |
| Esc | 关掉这张 |
| 标注时的按键 | Enter 完成；Esc 先取消选中，再退出标注，不关贴图；Ctrl+Z / Y、Delete 和工具键同截图 |

- 最多 20 张，再贴就关掉最早的一张。
- 鼠标穿透打开后点不到贴图；全部藏起再显示会取消穿透。
- 藏着的时候新贴一张，全部一起显示。
- 美化后窗口从中间变大，不能撤销。
- 从贴图复制、保存，也进历史、也出卡片。
- 变化后 800 ms 存盘；启动后先画出第一帧再恢复贴图。
- 恢复时露在屏幕里不到 40 px 的，拉回最近的屏幕。收着的按展开大小存。
- `restorePins` 关掉会删掉存着的贴图；清单一直是坏的，关掉再打开它就能重新开始记。
- 空：没有贴图时什么都不显示。断网：不影响。
- 岛收起、展开、贴边、关掉都不影响已有的贴图。

### Windows 和 Mac 的不同

- 最后一张关掉时，Mac 把前台还给之前的应用。
- 位置和大小：Windows 用物理像素，Mac 用点。
- 录屏时：Windows 上贴图会录进去；Mac 上跟着浮屿一起排除，除非打开 `ownWindows`。

### 必须保住的规则

1. 恢复的贴图从恢复时的大小接着缩放，不跳回原大小（8bfd292bc）。
2. 重启后每一张都要回来（f173631d1）。
3. 贴图窗口 600 ms 没接手也要结束截图，画面不能一直定住（8e0350d28）。
4. 整张贴图都能拖（8e0350d28）。
5. Mac 上关掉最后一张，只有浮屿在前台、设置窗口没开着时才还前台（53c728c35）。
6. 换屏、换缩放后大小要对，而且够得着（492ff6b19）。
7. 发给一张贴图的消息，别的贴图收不到（275488067）。
8. 关掉截图功能再打开，贴图要像重启后一样回来，用户自己关掉的不再出现；旧的全放回之前，新贴的不写进清单，不然清单只剩新的，旧图片会被清掉。放回途中又关掉，清单保持原样（b8e1f2241）。
9. 清单读不出、坏了或版本不认识时，不写清单也不删图片；改截图设置、重开截图功能或重启时再读，读到之前新贴的不记（93cccc475）。
10. 存清单要问窗口位置，问的时候不能拿着贴图的锁：主线程可能正等这把锁，两边互等就整个卡死（93cccc475）。

### 数据和对外接口

窗口 `pin-<id>`、`screenshot_pin_*`、`screenshot_pins_*`、`screenshot-pin-assigned`、`screenshot-pins/pins.json`，见「截图」一节。

### 能直接搬的测试

- 纯规则：`tests/unit/screenshot/screenshot-pin.test.mjs` 和 `screenshot-beautify`；`src/desktop/tauri/src/screenshot/` 的 `pin_focus.rs`、`pin_frame.rs`、`pin_store.rs`（会写临时文件）；`src/desktop/tauri/crates/fuyu-kernel/src/screenshot/pin_edit.rs`。
- 绑在界面上：`tests/regression/screenshot/` 的 screenshot-pin。

### 和文档对不上的

没有另外发现；已删除的 `screenshot_pins_remember` 见「截图」第 1 条。

## 三、录屏

### 一句话

框一块区域，倒数 3 秒后录成 MP4 或 GIF，在岛上暂停、停止、剪头尾。

### 设置项

用「截图」一节的 `record` 和 `shortcuts.record`（Ctrl+Shift+6）。

### 看得到的行为

- 框选时 F 选整个屏幕，G 切换 GIF。
- 倒数 3 秒，点 X 或再按快捷键取消。
- 录制中岛上显示「录屏中 mm:ss」，有暂停、继续、停止；再按快捷键也停止。停止按钮出现后 350 ms 内点了不算。
- 录完卡片停 8 秒，鼠标移上去暂停计时，预览开着时不计时：复制文件、预览并剪辑、打开所在文件夹、放进暂存、关掉。

| 项 | 数值 |
|---|---|
| MP4 | H.264，长边最多 4096（超出缩小，宽高取偶数），30 / 60 帧 |
| 码率 | 宽 × 高 × (30 + (帧率 − 30) ÷ 2) ÷ 10，`high` 翻倍，限制在 2–80 Mbps |
| 声音 | 48 kHz 双声道；GIF 没有声音 |
| GIF | 15 帧，宽最多 960，质量 90 |
| 剪辑 | 至少 0.2 秒；头尾各差 0.05 秒以内时不重新编码，把原文件整份复制成同文件夹里的新文件，原文件还在，返回 `reusedSource: true`；源文件是 GIF 时导出 GIF 总是整份复制；预览最大 256 MB |
| 剪辑后的码率（Windows） | 固定按 1920×1080、30 帧、标准算，不看原片大小和画质设置 |

| 情况 | 表现 |
|---|---|
| 剩余空间不到 300 MB | 不开始，报 `recording.diskFull` |
| 录制中不到 200 MB | 提前停，留下已录的；每 0.5 秒查一次 |
| 选区跨屏（Windows） | 只录选区中心所在的那块屏，超出部分裁掉 |
| 没有麦克风 | 照常录，并提示 |
| 出错 | 显示错误文字；已写好的部分能留就留 |
| 断网 | 不影响 |
| 岛收起 | 提示在收起条里 |
| 岛展开 | 不盖在面板上 |
| 岛贴边 | 倒数、录制中、录完的卡片都没登记 `reveal`，按代码都不会让岛出来 |
| 正在收尾时 | 再停返回 `null`，再开始报 `recording.busy` |
| 岛关掉 | 没有倒数、计时和按钮，录完也没有卡片；只能用快捷键停止 |

### Windows 和 Mac 的不同

| | Windows | Mac |
|---|---|---|
| 录制 | WGC 加 Media Foundation | ScreenCaptureKit |
| 声音 | 设备换了自动接上；系统声音包括浮屿自己的 | 系统声音和麦克风都走 `SCStream`；不录浮屿自己的声音 |
| 剪辑、从 MP4 导出 GIF | Media Foundation | 要电脑上装了 ffmpeg（`/opt/homebrew/bin`、`/usr/local/bin`、`PATH`），没有就报 `recording.trimUnavailable` |
| 不录浮屿自己 | 岛等窗口排除，贴图和选区仍会录进去 | 整个应用排除，包括贴图 |
| 空间不足时提前停 | 有 | 有（`1b9bb9c7b`） |
| 屏幕没了、分辨率变了时提前停 | 有 | 没有，`stopped` 不会是 `displayChanged` |
| 自己中断时收尾 | 有 | 有，和 Windows 同一段 |

HDR 屏录出来不压亮度（提交说明里写的，没上机核实）。

Windows N 版没装「媒体功能包」时没有 `mfplat.dll` 和 `mfreadwrite.dll`。这两个 DLL 延迟加载，用到前先确认能加载：浮屿照常启动，录 MP4、剪辑、从 MP4 导出 GIF 和播放非 WAV 的自定义声音会报错。

### 必须保住的规则

1. 退出、重启前先把视频写完，最多等 10 秒；装更新前走正常停止，等到写完为止，已经在收尾的最多等 10 秒。注销和关机不保证（4e0e63041）。
2. 正在收尾时再按停止不起作用（01c50d1c7）。
3. 录制自己中断时，要收尾并告诉用户，不等人按停止（06ff1e1f5）。
4. 屏幕拔掉或分辨率变了就结束录制，留下已录的（f24cbbc83）。
5. 磁盘快满时先停，不能让整段坏掉（c32a366e3）。
6. 换了耳机或输出设备，声音要接上（667972ea0）。
7. 记住真正打开的那个设备，不是打开前看到的（ccc331595）。
8. 没有麦克风也开始录，提示一直留到结束（9db99f965）。
9. 电脑睡眠的时间剪掉，不拿最后一帧填；两次之间隔了超过 10 秒就当睡眠，只在 Windows 的录制代码里（935143aae）。
10. 网络共享上的录像，复制出来的路径别的程序要能打开（661fd3053）。
11. 正在开始录的时候退出浮屿不能卡住：已经在录的写完，还没开始的不再开始，等锁和写文件合起来最多 10 秒（4c0de31fb）。
12. 不录浮屿自己的窗口时，「藏了哪些窗口」的名单只在增删时上锁，问窗口句柄时不上锁；不然录屏开始那一刻正好有窗口加载完，会互等卡死（052247856）。
13. Mac 上写视频中途已经失败（磁盘满、编码出错）时，再停止只报「录屏失败」和原因，不能闪退（74dab92dd）。

### 数据和对外接口

`screen_recording_*`、`recording-state`、`recording-finished`、`recording.*` 错误码和文件位置，见「截图」一节。`_discard` 只删自己记着的文件（最多 32 个）和缓存目录里的。导出请求是 `{sourcePath, startSec, endSec, durationSec, destinationPath?}`，返回 `{path, reusedSource, seconds}`。

### 能直接搬的测试

- 纯规则：`tests/unit/screenshot/` 的 `recording-stop-guard`、`recording-trim`、`screenshot-recording-time`；`src/desktop/tauri/crates/fuyu-kernel/src/recording/` 的 `audio_source.rs`、`early_stop.rs`、`session.rs`、`stereo.rs`、`timeline.rs`、`tests.rs`；`src/desktop/tauri/src/recording/control.rs`。
- 绑在系统上：`tests.rs` 里的 `records_the_primary_screen_to_a_gif`、`records_the_primary_screen_to_an_mp4`（真的录屏）和 `windows_media_foundation_trims_mp4_and_exports_gif`（真的调 Media Foundation）。
- 绑在界面上：`tests/regression/screenshot/` 的 recording-notice、screenshot-record。

### 和文档对不上的

1. `screenshot.md` 没写录完后的预览、剪辑、导出、丢弃和复制文件。

## 四、识字（OCR）

### 一句话

在本机认出图片里的文字，用来复制、翻译、搜历史、自动打码，也给插件用。

### 设置项

用「截图」一节的 `shortcuts.text`（Ctrl+Shift+3）、`shortcuts.translate`（Ctrl+Shift+4）、`historyText`。识别语言跟系统走，浮屿里不能选；Windows 的设置页有一行语言状态。

### 看得到的行为

- 框选后松开鼠标就认，文字进剪贴板，岛上显示一行，停 8 秒；点一下带着文字打开翻译面板。
- 排版：同一段的行接起来，中文之间不加空格，行尾连字符接回单词，列表项另起一行。
- 历史图片在后台一张一张认，认完能搜；`historyText` 关掉就不认。
- 透明的地方：Windows 按白底处理，Mac 忽略透明度，直接用原来的颜色。
- 剪贴板里的图超过 1600 万像素或长边超过 16000 才缩小。

| 情况 | 表现 |
|---|---|
| 没认出文字 | 「截图里没有识别到文字」 |
| Windows 没装识别语言 | 说明没有可用的识别语言 |
| 英文认得差、又没装英文识别 | 每次启动最多提示一次，拉丁字母至少 12 个，而且比中日韩字多 |
| 剪贴板被占 | 提示没送到，文字留着 |
| 断网 | 不影响 |
| 岛收起 | 一行提示在收起条里 |
| 岛展开 | 不盖在面板上 |
| 岛贴边 | `reveal: allowed` |
| 岛关掉 | 照样复制，但没有提示 |

### Windows 和 Mac 的不同

| | Windows | Mac |
|---|---|---|
| 引擎 | Windows.Media.Ocr | Vision |
| 语言 | 系统默认，没有就用第一个装了的 | `zh-Hans`、`zh-Hant`、`en-US`、`ja-JP` |
| 英文补认 | 默认是中日韩，且有一行至少 2 个字母、没有汉字时，再用英文引擎认一遍 | 无 |
| 大图 | 超过系统上限（10000）切块，重叠 240 px | 边长超过 16384 就认不出，结果和没有文字一样 |
| 语言状态行、打开语言设置 | 有，打开 `ms-settings:regionlanguage` | 没有；`ocr_language_status` 返回 `{installed: [], latin: null, latinMissing: false}`，`ocr_open_language_settings` 返回 `platform.unsupported` |

两边都在短命的子进程里认：`--fuyu-ocr text|words <宽> <高>`，Windows 另有 `languages`；像素从标准输入进，JSON 从标准输出出。

### 必须保住的规则

1. 超过系统上限的大图要整张认完，每行只出现一次，位置正确（be53b8a71）。
2. 很宽的图里，同一行的每一块都要留下（9f5428938）。
3. Windows 没有识别语言时要说出来，不能当成「没有文字」（d54707b92）。
4. 中文 Windows 上整行英文用英文引擎的结果，中文行和混排行保持原样（5d44b58a9）。
5. 识别放在子进程里，用完就退，不占常驻内存（fcf9cd06b）。
6. 剪贴板被占时说明，并留下文字（20b378e94）。

### 数据和对外接口

`ocr_language_status`、`ocr_open_language_settings`、`screenshot_find_words`、`screenshot-text`、`screenshot-translate`、`<名>.words.json`、`ocr/v1`，见「截图」一节。

### 能直接搬的测试

- 纯规则：`tests/unit/screenshot/` 的 `screenshot-ocr-language`、`screenshot-redact`、`screenshot-history-search`、`screenshot-translate-in-place`；`src/desktop/tauri/crates/fuyu-kernel/src/ocr_language/` 的 `tests.rs`、`tiles.rs`；`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/ocr_service.rs`；分段规则在 `src/desktop/tauri/src/screenshot/tests.rs`。
- 纯规则（只在 Windows 上编）：`src/desktop/tauri/src/win32/ocr.rs` 2 条、`ocr_worker.rs` 1 条。没有真的调识别引擎的自动测试。

### 和文档对不上的

1. `clipboard-media.md` 说 `ocr_language_status` 总返回一个对象；读不到识别语言时代码返回 `null`。
2. `screenshot.md` 写识字的纯逻辑在 `src/desktop/tauri/src/ocr_language/`；合并和切块现在在 `fuyu-kernel` 里。

## 五、长截图

### 一句话

框一块区域，边滚边拼成一张长图，竖着横着都行。

### 设置项

用「截图」一节的 `shortcuts.long`（Ctrl+Shift+5）、`saveFolder`、`saveFormat`、`fileName`。

### 看得到的行为

- 从快捷键或工具栏开始，先停在「准备好」；鼠标能穿过选区操作下面的窗口，只有控制条能点。
- Space 开始或暂停；H 换成横向，只能在拼第二帧之前换；Enter 完成并复制；Ctrl+S 保存；Esc 取消。
- 准备好和暂停时，用户自己在框里滚动也照样拼；暂停只停自动滚动。Ctrl+C 也是完成并复制。
- 自动滚动时把鼠标移到选区中间，滚完移回去。
- 自动滚动从 3 格开始，最多 8 格，按画面调整；对不上就退回一半，再把步子减半。
- 旁边有预览，最大 120×360。
- 状态：`ready`、`scrolling`、`paused`、`end`、`fast`、`full`。
- 固定的页头页脚只留一份；标注不进长图。

| 情况 | 表现 |
|---|---|
| 连续 2 轮（每轮 320 ms）没动 | 「到底了」 |
| 到 20000 px | 自动暂停，状态 `full` |
| 滚太快对不上 | 状态 `fast` |
| 第一帧就截不到 | 取消 |
| 保存文件夹不能用 | 结束前就检查，长图不丢 |
| 断网 | 不影响 |
| 岛收起、展开、贴边 | 控制条不在岛上，照常用；完成后的卡片同「截图」 |
| 岛关掉 | 照常用，完成后没有卡片 |

### Windows 和 Mac 的不同

- Windows 上普通屏只用 GDI，没有黑图改用 WGC 那一步；HDR 屏一直开着一路 WGC 画面流，取不到再单独抓一次。Mac 用 ScreenCaptureKit，排除浮屿自己的窗口。
- Mac 的 Retina 屏滚动条会自己出现和消失，见规则 2。
- 自动滚动：Windows 按滚轮格发；Mac 每格换成 3 行，代码不检查有没有发滚轮的权限。两边都先把鼠标移到选区中间。

### 必须保住的规则

1. 保存失败时长图进历史，并提示没送到；历史设为不保留时留不住（d08d30ff0）。
2. 拼接时每边忽略 24 pt，滚动条变化不能打断拼接（d38e9d4f3）。
3. 空的或太短的画面数据不能让程序崩（0db973f20）。
4. 给普通截图的 Esc 不能关掉长截图（5f82f07d0）。

代码里还有、没找到对应提交的：连续两次截到一样的画面才拿去拼（每 45 ms 看一次）；至少 6 行有内容的画面对得上、对不上的行不超过对上的十分之一才接；一次最多接可滚动区域的四分之三。

### 数据和对外接口

`screenshot_long_*`、`screenshot-long`、`screenshot-long-progress`，见「截图」一节。

### 能直接搬的测试

- 纯规则：`tests/unit/screenshot/screenshot-long-bar.test.mjs`；`src/desktop/tauri/src/screenshot/long.rs`；拼接规则在 `src/desktop/tauri/src/screenshot/tests.rs`。
- 绑在系统上：真的滚动别的窗口，没有自动测试。

### 和文档对不上的

没有另外发现；`x-action` 和快捷键漏写 `long`，见「截图」第 3 条。

## 六、翻译

**一句话**：把一段文字翻成另一种语言，可以打开面板翻，也可以在任何程序里选中文字按快捷键直接翻。入口：打开快捷键、划词快捷键、岛顶栏翻译按钮、托盘「翻译」、岛内「翻译」页、翻译小组件、截图识字后翻译、截图原位翻译、点收起条上的译文。内置插件 `translation`，默认开。

### 设置项

除注明外都存在键 `fuyu-translation-settings`。选哪个服务、密钥在哪，见下一节。

| 字段 | 默认 | 取值 | 同步 |
|---|---|---|---|
| `fuyu-settings.translationEnabled` | `true` | 布尔，内置插件开关的镜像 | 首次 |
| `fuyu-settings.translationTarget` | `island`（新装） | `island` / `window`。前端：不是 `island` 就当 `window`；Rust 后台：没有这个字段或读不到设置当 `island`，其他值当 `window` | 同步 |
| `shortcut` | `Ctrl+Shift+F` | 空串 = 关；旧默认 `Alt+Space`、`Alt+C` 由前端换成新默认，Rust 后台按存着的值注册 | 本机 |
| `selectionShortcut` | `Ctrl+Alt+T` | 空串 = 关 | 本机 |
| `direction` | `auto` | `auto` 或 `源-目标`，源可以是 `auto`；14 种语言 zh zht en ja ko fr de es ru pt it vi th ar；非法值回 `auto` | 同步 |
| `pasteClipboardOnOpen` | `true` | 布尔 | 同步 |
| `autoTranslate` | `false` | 布尔；停止输入 500 毫秒后翻 | 同步 |
| `keepOpenWithContent` | `false` | 布尔；岛内翻译页有内容时不自动收起 | 同步 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | Enter 翻译，Shift+Enter 换行，输入法组合中不触发。独立窗口里原文为空且有剪贴板预览时，Tab 粘贴 |
| 长度 | 一次最多 5000 字符；空文和超长各有提示；超过 5000 字不自动翻译 |
| 时限 | 连接 10 秒，整次 120 秒；流式中间静默 30 秒断开（服务在本机时 120 秒）。流式只有改写和问 AI，翻译本身不流式 |
| 自动方向 | 中文译英，其他译简中。中英混合时按行分段分别翻，再按原来的行序和空行拼回。一行算中文：有汉字，且汉字数 × 2 ≥ 其他字母数，或者其他词只有 1–2 个且汉字数 ≥ 词数 × 3。两种行都有、但全文汉字数 × 4 < 其他字母数时，整篇译成中文，不拆 |
| 打开时 | 先看有没有交接内容，再按设置填剪贴板。剪贴板是图片会先识字。带隐私标记的不自动填，手动粘贴照填 |
| 没配密钥 | 显示「去设置」 |
| 出错 | 显示原因、重试、打开设置。按原因分开说（翻译、改写、问 AI、列模型都一样）：密钥不对（401，或 403 说的是密钥、没写原因）`translation.keyRejected`；太频繁或额度用完（429，或 403 说的是额度、余额、欠费）`translation.rateLimited`；403 说的是别的事（如地区不支持）`translation.refused`，照服务的话显示；内容太长（413，或 400 且写明超过上下文）`translation.inputTooLong`；服务自己出错（5xx）`translation.serviceDown`；其他 HTTP 失败 `translation.status`，带状态码 |
| 服务写了原因 | 接在提示后面，最多 200 字；网页不显示；密钥（含打码的半截）、网址参数、邮箱先去掉。HTTP 200 但正文或流里带非空 `error` 的当出错：能从里面的状态码或名字认出的按上一行分，认不出的是 `translation.refused` |
| 断网 | 连不上（含 10 秒没连上）是 `net.unreachable`；连上后太久没回答是 `net.timeout`；中途断开是 `net.interrupted`；回答不是 JSON 才是 `net.unreadable`。离线引擎（如 `ecdict`）不联网 |
| 中途换语言、换服务、清空 | 在途的结果作废，不会晚到覆盖 |
| 划词 | 译文在收起条单行显示 8 秒，点开带着这一条进窗口或翻译页。普通窗口里没选中字时，翻译剪贴板里原有的文字；原内容带隐私标记、像密钥，或剪贴板没有文字时，才提示没有可翻译的文字。终端、敏感应用、管理员窗口不翻旧剪贴板。管理员窗口、剪贴板存不全各有各的提示。没配密钥时提示，并把原文留给面板 |
| 岛展开 | 正在翻译页时再按打开快捷键 → 收起。岛内页草稿只在内存，收起再开还在 |
| 岛收起、贴边 | `revealOnMessage` 开着（默认开）时，译文行会把岛从贴边整个放出来，回到收起条，不是只露一点；译文行在时不算闲置，不会自动贴回去 |
| 岛关掉 | 打开快捷键、托盘改开独立窗口。划词快捷键照样取字，但显示译文的监听在岛页面里，按代码看不到译文（真机没核实） |
| 独立窗口 | 宽 480，高 380–640 随屏幕；置顶、无边框、透明。Windows 放在前台窗口所在屏幕中央，Mac 放在鼠标所在屏幕中央；之后留在用户放的位置，不存盘。关闭 = 隐藏，空闲 3 分钟销毁，销毁后再开又居中。每次打开清空内容（有交接除外） |
| 小组件 | 最多取前 5000 字，点结果复制，打开翻译时带过去 |
| 截图原位翻译 | 译文盖在原图上，可切回原文；字多时分几次发，部分失败时译好的照样显示；选了插件的翻译引擎时也能用，贴图和剪贴板预览窗口不连插件宿主，经后台命令 `translate_with_plugin` 转一次；宿主没起来时说「翻译插件还没准备好」（`translation.pluginNotReady`） |
| 功能关掉 | 窗口、岛页、小组件、两个快捷键都撤掉；AI 服务不受影响 |

划词取字的时间上限：

| 步骤 | 上限 |
|---|---|
| 等 Ctrl 以外的修饰键松开（Windows） | 1000 毫秒，每 10 毫秒看一次；到时还没松，替用户发松开再继续 |
| 保存原剪贴板 | 读 400 毫秒；从开始保存到发出复制键共 800 毫秒，不含等修饰键的时间 |
| 等复制结果 | 450 毫秒，每 40 毫秒看一次；晚到的再等 1.75 秒 |
| 换回原剪贴板 | 重试 1.5 秒 |
| 暂停剪贴板历史 | 1.2 秒，晚到的 300 毫秒 |
| 整次给调用者 | 3 秒；第二次请求最多等 1 秒接手 |
| 记住「写入时留过所有者」的程序 | 64 个，只在内存，按完整路径、不分大小写 |

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 快捷键 | `RegisterHotKey`，隐藏消息窗口类 `FuyuTranslationHotkey`；开发版和正式版会互相让键 | `global-hotkey`；显示为 ⌃⇧F、⌃⌥T；没有让键 |
| 取选中文字 | 先发复制键，剪贴板存不全时改用 UI 自动化；终端先走 UI 自动化 | 先走辅助功能，读不到再发 ⌘C；没有发键权限时请求权限，这次按没选中处理 |
| 终端 | Ctrl+Insert：conemu、conemu64、conhost、kitty、mintty、mobaxterm、openconsole、putty、securecrt、windowsterminal、xshell，以及窗口类 `ConsoleWindowClass`。Ctrl+Shift+C：alacritty、ghostty、hyper、tabby、termius、warp、wezterm-gui。VS Code 内置终端认不出，仍发 Ctrl+C | 没有名单 |
| 只在 Windows 的判断 | 管理员窗口、浏览器隐身复制放行、剪贴板是谁写的、用户有没有动过键盘和窗口 | 分不出剪贴板是谁写的：发键后 450 毫秒内别的程序放进来的内容会当成选中文字去翻，再换回旧内容；晚到的复制不换回 |
| 独立窗口 | 普通置顶窗口 | 非激活 `NSPanel`，能浮在全屏应用上 |

### 必须保住的规则

**剪贴板和划词**

- 取完选中文字，原剪贴板的所有格式按原顺序整体换回，含文件、HTML、富文本、隐私标记（`fef027dfe`、`1165f05d3`）
- 原剪贴板存不全就不发复制键；窗口没变时改用辅助接口再读一次，读不到才告诉用户（`3fbcc3e7d`、`9f52a1beb`）
- 只存到附加信息不算存好（`97dfce439`）；Outlook 邮件只存到文字也算存不全，浏览器链接例外（`fb706fb5a`）
- 嵌入对象之类的附加格式读得慢，不算失败（`9f52a1beb`）
- 期间别的程序或用户放进的新内容不被旧内容盖掉，也不拿旧文字去翻，只在 Windows 上做得到（`bf6412a9d`、`2f790e2f4`）
- 写入者认不出时：这个程序以前留过所有者，就当是别人的内容，保留；没留过，就当是它自己的复制（`81487dc1f`、`2aebf8dd0`）
- 程序先清空再放内容时继续等（`7fdd8fa77`）；.NET 清空留下的空对象也算清空，之后划词照常（`76ccb6b14`、`828766c3d`）
- 晚到的复制也要换回原内容，只在 Windows 上做得到（`9a8c3e96a`）；两次请求撞上晚到的复制也不丢（`02ed71f24`、`ada53c75c`、`146dfd901`）
- 发键前窗口已切走、变成管理员窗口或敏感应用、超过 800 毫秒，就不发；取字途中再按直接忽略，不排队（`0c39029a1`）
- 等 Alt、Shift、Win 松开再发复制键（`1023f82b1`）
- 对名单里的终端绝不发 Ctrl+C（`202f58b81`）
- 管理员窗口说明读不到，不去翻旧剪贴板（`2268d4d4b`）
- 复制出来的选中文字不进剪贴板历史，存得慢或第二个快捷键还按着也一样（`67a103302`、`1cc08cca6`）

**隐私**

- 读不到隐私标记就当私密（`36347840b`）；标记名不分大小写（`4fca2ea10`）
- 前台是密码管理器这类应用时不读；带隐私标记的复制结果不用（`bf04009d5`）
- 浏览器隐身窗口里「只是不进历史」的内容照常翻（`bb6e1362e`）
- 私密的原内容已被清空，就不再放回去（`998ca4e1d`）
- 打开翻译时不自动填带隐私标记的内容（`2c7e7c13e`）

**译文和窗口**

- 收起条显示哪条，点开就是哪条，晚到的旧结果不覆盖（`c4c24a968`）
- 从岛打开翻译窗口不能卡死；快速双击只建一个窗口（`8c5c1588d`）
- 长文不在 30 秒被截断（`793ad077d`）
- 改写、问 AI 的流断在半路要报没写完（`0e813dd08`）；服务已说完成后才断线，仍算完整（`d0be021f9`）
- 零星几个汉字不改变自动方向（`71702a91b`）；混合文字逐段判定（`c031ab806`）；段间空行保留（`e45cec1a9`）
- 文字没拆段时，插件引擎收到的方向就是 `auto`（`fadae0f6e`）
- 截图原位翻译能用插件引擎（`e61b9a024`）
- 重新翻译后「已复制」清掉（`01cbf13cc`）；监听重启后收起条那行不会一直留着（`b8f8842be`）；引擎恢复后错误清掉（`2b6402572`）
- 打开时聚焦输入框，不带着页面滚动（`9851320ff`、`0eaac9b78`）
- 语言列表是浮屿自己画的菜单，放在岛面板或翻译窗口里面，太长就滚动；鼠标移到下面的选项岛不会收起（`aeb55aad0`）
- 独立窗口的 Tab 只有在空的原文框里、有剪贴板预览时才粘贴，其他时候照常移动焦点（`67c95d316`）
- 设置里录快捷键时，Windows 上 Alt+Space 也录得到，不弹系统菜单（`20c4174b6`）
- Mac 上全屏应用里也能打开（`1c778dbd2`）

### 数据和对外接口

| 类 | 名字 |
|---|---|
| 存储键 | `fuyu-translation-settings`；`fuyu-translation-handoff`：`{source, output, requestedAt, openRequestedAt}`，点击后 5 秒内打开才带入，结果超过 60 秒丢掉，取用后删除 |
| 窗口 | label `translation`，`?window=translation`；岛页 `translation`；岛内小组件 `translate` |
| 窗口命令 | `toggle_translation_window`、`hide_translation_window`、`present_translation_window`、`set_translation_target` |
| 文字命令 | `translate_text`（`text, direction, provider, baseUrl, model, reasoningEffort`，不流式）、`rewrite_text`、`read_translation_clipboard`、`copy_translation_result` |
| 快捷键命令 | `set_translation_shortcut`、`set_translation_selection_shortcut`；失败回 `shortcut.taken` / `shortcut.invalid`，并退回原快捷键；另有 `shortcut.notReady`、`.busy`、`.timeout`、`.update` |
| 密钥命令 | `has_translation_secret`、`save_translation_secret`、`delete_translation_secret`、`save_translation_custom_address` |
| 事件 | `translation-window-opened`、`translation-selection`（字符串）、`translation-selection-blocked`（`elevated` / `unsaved`）、`translation-island-shortcut`；截图侧 `screenshot-translate` |
| 宿主方法 | `translator.translate`、`translator.rewrite`（各 120 秒）、`translator.engines`、`translator.defaultEngine` |
| 插件服务 | `translator/v1`：translate、rewrite、engines，事件 changed |

### 能直接搬的测试

**纯规则能直接搬**

- `tests/unit/translation/auto-direction.test.mjs`、`languages.test.mjs`
- `tests/unit/tools/translation.test.mjs`；`translation-host.test.mjs` 会起插件宿主
- `src/desktop/tauri/crates/fuyu-kernel/src/translation/` 里 `translate.rs`、`stream.rs`、`stops.rs`、`provider.rs`、`request.rs` 的内联测试
- `src/desktop/tauri/src/translation/selection_tests.rs`：49 条，假剪贴板加假时钟，划词规则几乎都在这里
- 同目录 `selection_target.rs`、`selection_lane.rs`、`selection_keys.rs` 的内联测试
- 同目录 `selection_clipboard_tests.rs`：哪些格式存、哪些算存不全（只看了测试名和辅助函数）
- 同目录 `tests.rs`：29 条，多数起一个本地假 HTTP 服务，协议、密钥和设置解析可搬

**绑在界面或系统上**

- `src/desktop/tauri/src/translation/window_tests.rs`、`selection_clipboard_macos.rs` 里的测试
- `tests/regression/tools/translation-panel.*`、`tests/regression/settings/plugin-translation-engine.*`

### 和文档对不上的

1. `docs/features/translation.md` 说独立窗口空闲 10 分钟销毁，代码是 3 分钟。
2. 同一份说旧设置没有 `translationTarget` 时按独立窗口读；前端是这样，Rust 后台按岛读。
3. 同一份没写「有内容时保持展开」（`keepOpenWithContent`）。

## 七、快问和 AI 服务

**一句话**：AI 服务统一管「用哪家、密钥、模型、代理、MCP 服务器」，翻译、快问、文字动作和插件都从它这里拿；快问是在岛上直接问一句、连着追问。

| 部件 | 是什么 | 默认 |
|---|---|---|
| `ai-services` | 内置插件，提供 `translator/v1`、`ai/v1`、`mcp.client/v1`；界面在设置 → AI 服务 | 开；后台只不让关 `kind: essential` 的插件，它不在内。界面上没有关它的开关：设置 → AI 服务只在它已经关着时出现一行「打开」 |
| `ask` | 内置插件，快问，岛页 `ask`，不进页头；`Alt+Shift+A`（Mac ⌥⇧A） | 关 |
| `text-actions` | 内置插件，选中文字后的动作条；`Alt+Shift+S`；数字键 1–9 直接执行；发给 AI 的文字 ≤ 12000 字，超出截掉并提示 | 关 |
| `@fuyu/selection-ask` | 官方插件：对选中文字解释、翻译、总结、提问；`Ctrl+Alt+D`；走 `selection/v1` 和 `ai/v1`，和内置 `ask` 互不依赖 | 另装 |
| `@fuyu/ecdict` | 官方插件：离线词典，向翻译注册引擎 `ecdict`；不要密钥，只能翻译，不能改写和问答 | 另装 |

### 设置项

存在 `fuyu-translation-settings`，下面这些都属于可选同步组 `translationProvider`，用户打开那一组才同步。

| 字段 | 默认 | 取值 |
|---|---|---|
| `provider` | 新装 `siliconflow`；已有设置但缺失或无效时 `deepseek`；Rust 和插件宿主读不到这一项时按 `deepseek` | deepseek、volcengine、dashscope、moonshot、siliconflow、openai、custom，或插件引擎 id（插件没启动也保留） |
| `models` | `{}` | 每家一个模型名，≤ 200 字；只有 deepseek 自带默认 `deepseek-flash` |
| `customBaseUrl` | 空 | ≤ 500 字；必须 https，本机地址可 http；不许带用户名密码和查询参数 |
| `imageModels` | `[]` | 能看图的 `服务:模型`，≤ 64 个，每个 ≤ 300 字 |
| `reasoningEfforts` | `{}` | none / low / medium / high，≤ 64 个；没设就不发这个参数；旧字段 `reasoningEffort` 归到当时的服务和模型 |
| `overrides` | `{}` | 按用途另选：translate、ask、vision；ask 和 vision 只能选内置服务。改写跟 ask 走；ask 另选了、vision 没选时，带图的用默认服务，不用 ask 选的 |
| `customProfiles` | `[]` | ≤ 24 个；名 80、地址 500、模型 200 字；每项 `{id, name, baseUrl, model, enabled, images, reasoningEffort}` |
| `activeCustomProfileId` | `null` | 上面某个开着的 id，指向关掉的就变 `null` |
| `disabledProviders` | `[]` | 不含当前服务，至少留一个可用 |

| 不在这个键里的 | 默认 | 说明 |
|---|---|---|
| 网络代理 `network-proxy.json` | `mode: system` | system / manual / direct；手动可选 http（默认）或 socks5，加地址、端口、用户名、例外名单；本机，不同步 |
| MCP 服务器 `mcp-servers.json` | 空 | 服务器和逐插件授权；不同步（同步只有待办、片段、链接、设置、预设、剪贴板收藏、插件密钥七类，里面没有它） |

**密钥**（只看代码，没读任何凭据）：

| 密钥 | 放哪 | 同步 |
|---|---|---|
| 各家 API 密钥 | 系统凭据，服务 `com.tixxin.fuyu.translation`，条目是服务 id；≤ 2000 字 | 不同步 |
| 自定义地址的配套记录 | 同一服务下 `custom-address`、`custom-key-origins`（≤ 24 个来源） | 不同步 |
| 代理密码 | `com.tixxin.fuyu.network-proxy`，条目 `proxy` | 不同步 |
| MCP 里标成密钥的环境变量和请求头 | `com.tixxin.fuyu.mcp`，条目 `服务器/env 或 header/字段名`；没标的明文写在 `mcp-servers.json` | 不同步 |

密钥不进设置文件、备份和日志，也不回传给界面和插件。所有自定义档案共用一个 `custom` 密钥。开发版的服务名把 `com.tixxin.fuyu` 换成 `com.tixxin.fuyu.lane-<N>`，例如 `com.tixxin.fuyu.lane-1.translation`。

### 看得到的行为

**快问**

| 情形 | 表现 |
|---|---|
| 打开 | 按快捷键，岛先拿到焦点再展开；已打开时再按收起 |
| 长度 | 问题 ≤ 12000 字；带进来的选文太长时和问题分开放，一起裁到 12000。其他插件用 `ask/v1` 带入 ≤ 20000 字 |
| 历史 | 最多带 38 条（19 轮）、16000 字，超出从最早的丢并提示 |
| 回答中再问 | 排队，≤ 5 条，可改、可删；没有回答在进行时（例如上一条失败后）才能点「立即发」。正常答完自动发下一条，正在改的不会被发出去 |
| 时限 | 连接 10 秒，静默 30 秒（本机 120 秒），整次 300 秒 |
| 图片（内核上限） | 一次请求里共 4 张，每张的 data URL ≤ 8 MiB（按 base64 后的长度算），PNG / JPEG / WebP |
| 来源 | 标出本地还是云端；回环地址算本地 |
| 没配好 | 缺密钥、地址或模型名时给设置入口，不发请求 |
| 出错、断网 | 已到的内容留着并写明原因；失败的这轮不再发给模型 |
| 对结果 | 复制、存待办（标题 ≤ 120、备注 ≤ 1000）、存今日笔记；提示 2.6 秒 |
| 麦克风 | 语音输入开着且模型已装才出现；说的话接在已输入文字后面 |
| Esc | 先清空输入，再收起 |
| 岛收起 | 清空对话、停请求、停录音 |
| 岛关掉 | 按快捷键会临时把岛窗口开起来；没用上 60 秒后收回，用完 10 秒后收回（按代码，真机没核实） |

**AI 服务**

- 检测本机模型：Ollama 11434、LM Studio 1234 端口，各等 900 毫秒，≤ 100 个；名字含 `embed` 的不列。
- 列服务商模型：15 秒，≤ 300 个。插件引擎 3 秒内没答，只显示内置服务。
- 自定义地址停止输入 400 毫秒后保存。

**代理**

- 系统代理含 PAC 和自动发现；本机地址永远不走代理。Windows 上网络变了，或系统代理的注册表设置变了，静 2 秒后重查并通知插件宿主；Mac 上没有监听，插件宿主只在启动和保存代理设置时得到代理。
- 选「系统」时先看环境变量 `HTTPS_PROXY`、`HTTP_PROXY`、`ALL_PROXY`（例外名单 `NO_PROXY`），没有才看系统设置；系统里的先后是 PAC 脚本 → 手动代理 → 自动发现。
- 插件宿主照用户的样子继承 `NODE_USE_ENV_PROXY`：浮屿发的 `proxy` 消息只管宿主主线程，插件 worker 和动作起的 Node 程序用 Node 自己的 `fetch`、`WebSocket`，靠它走代理。只有 `HTTP_PROXY` / `HTTPS_PROXY`（含小写）里有一个不是 `http://` 或 `https://` 开头的完整地址时才去掉它，不然 Node 在宿主脚本运行前就退出，插件全都起不来。
- PAC 限 5 秒，自动发现限 3 秒且只在后台；结果缓存 5 分钟，过期后最多再用到 1 小时；脚本失败记 30 秒，自动发现失败记 30 分钟。
- 「测试连接」依次试 4 个地址，每次请求限 6 秒，第一个回 500 以下的就算通；都不通回 `net.proxyTestFailed`。

**MCP 客户端**

- 支持命令行和 HTTP 两种；≤ 64 台，字段 ≤ 32，参数 ≤ 64，名字 ≤ 64 字；协议版本 `2025-06-18`。
- 插件要声明 `mcp:client`、用户逐台授权、服务器启用，三样齐了才能用；受限插件一律拒绝；只有设置窗口能改。
- 列工具 20 秒（最多 10 页），调用 290 秒，单个请求 60 秒；空闲 5 分钟断开。
- 可导入 `~/.claude.json`、`~/.codex/config.toml`、`~/.cursor/mcp.json`，重复的和 `sse` 类型的跳过；导入的默认关着，非空的环境变量和请求头都当密钥存。
- 调用记录留最近 200 条，只在内存，不记参数。HTTP 不跟随重定向。

**`@fuyu/selection-ask`**：问题 ≤ 500 字，请求 120 秒，闲置 15 分钟卸载；挂起时留选文 8000 字、回答 16000 字。

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 密钥 | 凭据管理器 | 钥匙串；查「有没有 AI 密钥」时不读内容，免得弹密码框 |
| 系统代理 | 调 `WinHttpGetIEProxyConfigForCurrentUser`，失败才读注册表 `Software\Microsoft\Windows\CurrentVersion\Internet Settings` | 用 `scutil --proxy` 读 |
| 代理变了通知插件宿主 | 有 | 没有监听，只在启动和保存设置时 |
| MCP 命令 | 裸命令（如 `npx`）解析成 `.cmd`，经 `cmd.exe` 启动 | 直接启动 |
| 取选中文字 | 同上一节 | 同上一节 |

### 必须保住的规则

**密钥和去向**

- 自定义服务的密钥只发往保存时的那个来源（协议 + 主机 + 端口），换了要重填；本机地址除外（`2945ae40f`）
- 插件不能指定密钥发往哪里（`490798884`）
- Mac 查密钥在不在时不弹钥匙串密码框（`3dfded3f1`）
- 读写系统凭据不占主线程，钥匙串授权框弹着时界面不卡（`07cec2aad`）
- 本机的引擎不走系统代理（`322e5f26b`）；本机免密钥地址也能测试连接（`178bce241`）
- 测试、保存、删除的结果只算在当时那家服务上（`ea9c95409`）

**回答**

- 没人要的回答立刻断开：收起、改问题、清结果（`20b3fba61`）
- 断在半路，已到的内容留着（`c28be281f`），并说明没答完（`0e813dd08`）；说完后才断线仍算完整（`d0be021f9`）
- 没填模型名算没配好，给设置入口（`55c8efaf0`）
- 选文太长时和问题分开放（`293d07c2c`），不从 emoji 或旗帜中间切断（`f0403a650`）
- 问题太长留在输入框并提示；语音不覆盖正在打的字（`ae8e4b314`）
- 重新开始对话后重新查一次服务（`26af99e43`）
- 关掉快问一定放开麦克风，包括麦克风还在打开、岛被隐藏、页面没了（`f1f383834`、`a91d66560`、`ae1f8f897`、`d74a0118a`）
- selection-ask 出新回答时「已复制」复位（`1508b860c`）
- 文字动作里按住数字键只执行一次，不重复添加待办（`6fac592b3`）
- `ecdict` 把弯撇号当直撇号查（`ce064f1fe`）；变形词先找带 e 的原形，using 查到 use，不是 us（`d24447e28`）

**选哪家**

- 默认是插件引擎时，问答用按用途选的服务（`b47b5333d`）
- 插件引擎出现在列表里，插件没启动也不被换掉（`e976e3686`）
- 旧版本换掉的插件引擎能放回来：只在当前服务正好是 `deepseek` 时放回，缺的模型和停用状态也补上；真在旧版里选了 DeepSeek 的分不出来，也会换回（`e840c3607`）。没有启用的插件提供引擎时什么都不放回，也不提醒（`faa6b5480`）
- 一个引擎查密钥失败，不拖垮整个列表（`87d3039b8`）
- 插件宿主用的是用户保存的服务、模型、看图和思考深度（`9834d836c`）

**代理和 MCP**

- 代理变了要通知插件宿主，现在只有 Windows 会跟着系统变（`119972b4f`）；注册表键重建后继续盯（`3fd1a9f9e`）；以最后一次变化为准重查（`b2d2c2719`）
- 例外名单在应用和插件宿主里是同一套规则（`36a2075d0`、`740cabdb1`）
- PAC 和自动发现不卡请求线程（`f40bc3ee9`）
- 经上级代理也校验证书，并信任系统信任的根证书；只在 Node 自带名单认不出签发者时才去读，请求最多等 15 秒（`ff08eb659`）
- 代理给出 198.18.0.0/15 假 IP 时，插件已声明的主机照常能连（`6f811aa76`）
- Windows 上的 MCP 命令按 Windows 路径规则解析（`d4cb1c4e9`）

### 数据和对外接口

| 类 | 名字 |
|---|---|
| 文件（家目录） | `network-proxy.json`：`{mode, scheme, host, port, username, bypass}`，`bypass` 是一个逗号分隔的字符串；`mcp-servers.json`：`{version: 1, servers: [{id, name, enabled, transport, command?, args, cwd?, env: [{name, value?, secret}], url?, headers, source?}], grants: {插件: [服务器]}}`；插件宿主从 `settings.json` 读 `fuyu-translation-settings` |
| AI 命令 | `ask_ai`、`stop_ai_request`、`ai_status`、`rewrite_text`（summarize / polish / grammar / translate / custom；文字 ≤ 5000，自定义要求 ≤ 2000）、`detect_local_models`、`list_provider_models` |
| 翻译转接 | `translate_with_plugin`（`text`、`direction`、`engine`、`model`）：替不连插件宿主的窗口调一次 `translator/v1` 的 `translate`，最多等 125 秒 |
| 代理命令 | `get_network_proxy`、`save_network_proxy`、`test_network_proxy` |
| MCP 命令 | `get_mcp_servers`、`save_mcp_server`、`delete_mcp_server`、`import_mcp_servers`、`set_mcp_server_grant`、`revoke_mcp_server_grants`、`get_mcp_audit` |
| 宿主方法 | `translator.ask`（300 秒）、`translator.askStatus`、`mcpClient.servers`、`mcpClient.connect`（30 秒）、`mcpClient.record`；事件 `mcpClient.changed` |
| `ai/v1` | `ask`（300 秒，带进度）、`status` |
| `ask/v1` | `open`，事件 `open` |
| `mcp.client/v1` | `servers`（60 秒）、`call`（300 秒，带进度），事件 `changed`；错误 forbidden、permission-undeclared、not-granted、bad-params、connect-failed、mcp-error、timeout、canceled |
| 其他服务 | `text-actions/v1`（岛页文字 ≤ 20000）、`selection/v1`（≤ 100000 字） |
| `ask_ai` 上限 | 40 条消息、20000 字、系统提示 4000 字 |
| 错误码 | `ai.` 下 empty、messages、tooLong、image、noAnswer、cutOff、stopped；`translation.` 下 noKey、noAddress、urlEmpty、noModel、keyAddressChanged、status、keyRejected、rateLimited、inputTooLong、serviceDown、refused、cutOff、unfinished；`net.unreachable`、`net.timeout`、`net.interrupted`、`net.unreadable`、`net.proxyTestFailed`；这里只列常见的。`ai/v1` 和 `translator/v1` 给插件的是换过的名字：`no-secret`、`no-address`、`empty-text`、`bad-params`、`engine-failed` 等，原码在 `data.reason` |

停止比请求先到也算数，最多记 32 个。

### 能直接搬的测试

**纯规则能直接搬**

- `tests/unit/agent/ask-conversation.test.mjs`、`ask-host.test.mjs`
- `tests/unit/tools/` 下 `ai-services-profiles`、`ai-services-host`、`text-actions`、`text-actions-host`、`mcp-client-host`（都是 `.test.mjs`）
- `tests/unit/plugin/ecdict-plugin.test.mjs`
- `packages/plugin-base/test/proxy.test.mjs`，用例在 `packages/plugin-base/test/fixtures/proxy-bypass.json`，JS 和 Rust 共用
- `src/desktop/tauri/crates/fuyu-kernel/src/` 下 `translation/ask.rs`（5）、`mcp_client/tests.rs`（8）、`system/proxy/tests.rs`（14）、`system/proxy/pac_tests.rs`（21）

**绑在界面或宿主上**

- `tests/regression/agent/ask-panel.*`、`tests/regression/tools/text-actions.*`
- `tests/regression/settings/` 下 `ai-service-secret`、`settings-ai-overrides`、`settings-mcp`
- `tests/unit/plugin/selection-ask-window.test.mjs`、`host-services-proxy.test.mjs`

### 和文档对不上的

1. `docs/architecture/contracts/ai-search-actions.md`（C191.2）说 `ask/v1` 的 `open` 超过 4000 字截断，代码是 20000。
2. 同一份（C221、C232）说 `ai-services` 只提供 `translator/v1` 和 `ai/v1`，代码还有 `mcp.client/v1`。
3. `docs/features/ask.md` 没写回答中追问的排队（≤ 5 条）；改旧问题重发只在「不做的事」里提到一句。

## 八、语音输入

**一句话**：按快捷键说话，在本机识别成文字，再存成待办、笔记或复制。入口：快捷键、快问里的麦克风按钮；模型在设置 → 语音输入里下载。

### 设置项

| 字段 | 默认 | 取值 | 同步 |
|---|---|---|---|
| `fuyu-voice-input.enabled` | `false` | 布尔，内置插件 `voice-input` 开关的镜像 | 首次 |
| `fuyu-voice-input.shortcut` | `Ctrl+Shift+Space` | ≤ 64 字；空串 = 不注册 | 本机 |
| 模型文件 | 没有 | 家目录 `models/voice-input/` | 本机 |

`builtins.json` 里这个插件没标默认关，是靠 `enabled` 缺省为 `false`，在首次迁移时把它关掉的。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 收起条依次是：正在听（计时、结束、取消）→ 识别中 → 可改的草稿 |
| 草稿 | Enter 存待办，开头的 `#项目` 会认成项目；也可存进今天的笔记（只追加一行，笔记末尾已换行或全是空行时不多空一行；不回写整篇，同时在别处写的字不会丢）或复制；Esc 关闭 |
| 时长 | 一次最多 120 秒，到时自动识别；不足 0.3 秒显示「没听清」；因为麦克风没了才结束的，不足 0.3 秒显示麦克风错误 `voiceInput.micFailed` |
| 提示多久 | 普通 2.6 秒，错误 12 秒；保存草稿失败的提示过后回到草稿 |
| 没模型 | 提示并给「打开设置」 |
| 麦克风没权限、打不开 | 提示并给「打开隐私设置」 |
| 麦克风拔掉 | 结束，识别已经说的；Windows 立即，Mac 等 1 秒确认它没回来 |
| 电脑睡眠 | 结束，醒来不续录 |
| 待办关着 | 提示，草稿留着 |
| 断网 | 识别照常；只有下载模型要联网 |
| 下载 | 先试第一个来源（缺省 GitHub，测过速的按结果排），2 秒没动静再加一个，最多 3 个同时；谁先收到 64 KB 就留谁；留下的每 15 秒算一次平均速度，低于 100 KB/秒又还有没试过的来源就换（GitHub 优先，多等到 6 秒），已下好的接着下，试过一圈都慢就用最快的那个下完，最近 5 秒一点数据都没来的算断网、不算慢，交给 30 秒读超时（C344）。镜像关掉时只用 GitHub，固定镜像时逐个试；进度每 250 毫秒更新；总限 60 分钟；校验 SHA-256，超过预期大小 2 倍就拒绝；下载中不能删 |
| 大小 | 模型 163,002,883 字节；运行库 Mac arm64 8,455,084、Mac x64 9,632,197、Windows x64 7,655,517、Windows arm64 7,310,187 字节 |
| 内存 | 闲 120 秒卸下模型；识别最多用 4 个线程 |
| 岛隐藏 | 快捷键开始的录音继续；快问的录音取消 |
| 岛关掉 | 快捷键仍会开始录音，但提示画在岛上，没看到替代显示。最后的状态留在后台，岛再打开时会读它，有识别结果就显示成草稿（按代码，真机没核实） |
| 功能关掉、删模型 | 取消录音，卸下模型 |

和其他提示抢位置时，收起条只显示排在最前的一个：录屏（10）→ 延时倒数（15）→ 语音（20）→ 计时到点（30）→ 动作（35）→ 截图（40）→ 复制（50）→ 提醒（60）。

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 录音 | WASAPI，48 kHz 混成单声道 | AVAudioEngine，首次弹权限 |
| 没声音 | — | 打开后 4 秒没声音就结束；中断最多等 12 秒 |
| 耳机换格式 | — | 重建引擎，接着录 |
| 快捷键 | `RegisterHotKey`，开发版和正式版让键 | `global-hotkey` |
| 运行库 | dll | dylib |

### 必须保住的规则

- 麦克风没了就结束并识别已说的；打开麦克风途中取消或关功能，也要放开（`2eb2491e0`）
- 睡眠后结束；120 秒按真实时间算（`88c0ffec7`）
- Mac 音频引擎停了或换了格式：原来的麦克风还在，就重建引擎接着录，两次重建至少隔 200 毫秒；麦克风不在满 1 秒、重建后 4 秒没声音、一次中断满 12 秒，才结束并识别已说的（`183478420`，改掉了 `684b49fa9` 的「停了就结束」）
- 每次录音有编号，取消只管自己那一次（`a91d66560`、`ae1f8f897`）
- 快问的录音随岛隐藏或页面消失而停（`d74a0118a`）
- 保存失败草稿还在，同一份只存一次（`0550e125d`）
- 保存时草稿锁住；草稿关掉之后才失败，也要告诉用户（`033cb6663`）
- 旧草稿保存完，不动后来的新提示（`7d60893bd`）
- 输入法组合中按 Esc 归输入法（`51a78ade3`）
- 新录音没结果，回到之前没存的草稿（`3548ca32b`）
- 服务器不出声时也能取消下载（`402052b89`）
- 开发版和正式版的优先级变了，快捷键重新登记（`b80d98b70`）

### 数据和对外接口

| 类 | 名字 |
|---|---|
| 目录 | `models/voice-input/sherpa-onnx-2.0.1/`（运行库）、`models/voice-input/sense-voice-int8/`（`model.int8.onnx`、`tokens.txt`）；下载中 `<目录>.tar.bz2.part`，解压中模型是 `sense-voice-int8.partial`，运行库是 `sherpa-onnx-2.0.partial`（末尾的 `.1` 被当成扩展名换掉） |
| 录音命令 | `voice_input_state`、`voice_input_shortcut_problem`、`voice_input_toggle`（可带 `purpose`，回录音编号或 `null`）、`voice_input_cancel`（可带 `purpose`、`recording`） |
| 模型命令 | `voice_input_model_status`、`voice_input_download_model`、`voice_input_cancel_download`、`voice_input_delete_model` |
| 事件 `voice-input-state` | `phase` 为 idle、recording（`startedAtMs`、`limitSeconds`）、transcribing、result（`text`）、failed（`error`）；快问的带 `purpose: "ask"` |
| 其他事件 | `voice-input-shortcut-status`（invalid / taken / null）、`voice-input-model-progress`（`{stage, downloaded, total, source}`，`stage` 为 download / unpack / done） |
| 错误码 | `voiceInput.` 下 noModel、micDenied、micFailed、modelBroken、downloadBusy、downloadFailed、downloadCancelled、unpackFailed、deleteFailed、noDataDir |

运行库每次启动后首次加载前核对 SHA-256。

### 能直接搬的测试

**纯规则能直接搬**

- `tests/unit/tools/voice-input.test.mjs`
- `src/desktop/tauri/crates/fuyu-kernel/src/voice_input/tests.rs`：27 条，除了 `records_the_microphone_and_recognizes_it`
- `src/desktop/tauri/crates/fuyu-platform/src/microphone_recovery_tests.rs`：6 条，Mac 上引擎停了、换格式、拔麦克风、睡眠醒来；用假时钟，不碰系统

**绑在界面或系统上**

- `records_the_microphone_and_recognizes_it`：要真麦克风和模型
- `tests/regression/tools/voice-notice.*`

### 和文档对不上的

1. `docs/architecture/contracts/clipboard-media.md` 还列着命令 `voice_input_configure`，代码里已经没有；`docs/architecture/contracts/builtin-plugins.md` 写了它已删掉。

## 九、音乐和歌词

### 一句话

岛上看和控制系统正在播放的音乐，显示同步歌词；Win11 任务栏另有一条歌词，另可切换音频输出。换歌弹提示由官方插件 `@fuyu/now-playing` 做。

入口：岛「音乐」页、收起条波形按钮和歌词行、悬停卡、托盘卡、侧边栏、桌面组件 `music` / `lyrics`、任务栏歌词、设置 → 音乐。

### 设置项

存在 `fuyu-settings`。「缺字段」指以前存过设置、但没有这一项。

| 键 | 默认 | 范围 / 说明 | 同步 |
|---|---|---|---|
| `musicEnabled` | 开 | 总开关 | 只在首次合并时 |
| `musicWheelReverse` | 关 | 进度条滚轮方向反过来 | 是 |
| `autoTuckHoldMusic` | 关 | 播放中不自动贴边 | 是 |
| `sideMusicCover` | 关 | 侧边栏显示封面 | 是 |
| `lyricsFolder` | 空 | 本地歌词文件夹 | 否 |
| `lyricsOnline` | 新装开；缺字段按关 | 联网查歌词 | 是 |
| `lyricsChinese` | 系统语言是中文时开 | 加用酷狗、QQ、网易云 | 是 |
| `lyricsAppleMusic` | 关 | Apple Music 官方歌词，要令牌 | 是 |
| `lyricsAdaptiveLead` | 开 | 按播放器自动补偿 | 是 |
| `lyricsOffsetMs` | 0 | ±3000，步 100 | 是 |
| `lyricsOnIsland` | 新装开；缺字段按关 | 收起条显示歌词 | 是 |
| `lyricsIslandCenter` | 关 | 歌词居中 | 是 |
| `lyricsIslandPriority` | `lyrics` | `lyrics` / `agent` | 是 |
| `lyricsIntro` | `todo` | 前奏时显示 `todo` / `song` / `note` | 是 |
| `lyricsKaraoke` | 开 | 逐字高亮 | 是 |
| `lyricsKaraokeFallback` | `line` | `line` / `none` | 是 |
| `lyricsKaraokeFill` | `smooth` | `smooth` / `word` | 是 |
| `lyricsKaraokeColor` | `ink` | `ink` / `accent` / `custom` | 是 |
| `lyricsKaraokeCustomColor` | `#ff8fab` | 颜色值 | 是 |
| `lyricsKaraokeDim` | 45 | 15–80，步 5 | 是 |
| `lyricsKaraokeGlow` | 关 | 光晕 | 是 |
| `lyricsKaraokeFollow` | 开 | 长句跟着滚动 | 是 |
| `lyricsCoverColor` | 关 | 从封面取色 | 是 |
| `lyricsTaskbar` | 关 | 任务栏歌词（Win11） | 否 |
| `lyricsTaskbarContent` | `both` | `both` / `lyrics` / `song` | 是 |
| `lyricsTaskbarIdle` | `hide` | `hide` / `icon` | 是 |

`now-playing` 插件的设置（插件数据目录 `config.json`，`version: 3`）：

| 键 | 默认 | 范围 |
|---|---|---|
| `autoNotify` | 开 | 换歌时提示 |
| `durationSec` | 3 | 3 / 6 / 10 / 15 秒 |
| `content` | `title-artist` | `title` / `title-artist` / `title-artist-album` |
| `showControls` | 开 | 提示里带播放按钮 |
| `lastOnly` | 开 | 连续切歌只提示最后一首，等 1.2 秒 |
| `skipFrontmost` | 关 | 播放器在最前面时不提示 |
| `browsers` | 关 | 浏览器里的声音也提示 |
| `appMode` / `apps` | `all` / 空 | `all` / `some`，最多 50 个 |
| `seenApps` | 空 | 见过的播放器，最多 12 个 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 封面、歌名、歌手、进度、上一首/播放/下一首、切换音频输出；歌词跟着进度滚动。随机、循环、音量只有后端命令，界面上没有控件 |
| 选哪个播放器 | 优先级表里正在放的 → 任意正在放的 → 最后播放过且还在的 → 优先级表里在场的 → 第一个 |
| 拖进度 | 拖动、方向键、滚轮每格 5 秒；一次滚轮最多 15 秒；停手 260ms 后才提交 |
| 按下按钮 | 界面先变：播放/暂停保持 1.2 秒、切歌保持 1.8 秒，等播放器跟上 |
| 前奏、间奏 | 显示音符 ♪；开头按 `lyricsIntro` |
| 没有播放器 | 显示「没有播放」；没有歌名时显示来源名 |
| 没找到歌词 | 写明没找到；歌词优先时收起条改显示「歌名 - 歌手」；中文歌且没开中文来源时提示去开 |
| 查询出错、断网 | 5 秒、15 秒后各自动重试一次，也可手动重试；换歌就取消；失败不写缓存 |
| 命令失败 | 页面上一行错误文字 |
| 播放器不报进度 | 岛自己计时，点一句歌词可对齐；网易云另给 InfLink 安装入口 |
| 播放器不支持控制 | 按钮置灰 |
| 收起 | 有声音才有波形按钮；音量电平每 0.5 秒读一次，门槛 0.002，安静满 1 秒波形停下 |
| 收起条歌词 | 要音乐开、`lyricsOnIsland` 开、岛收起且没贴边、有文字；不显示时设置里写明原因 |
| 贴边 | 不显示歌词行；`autoTuckHoldMusic` 开时播放中不自动贴边 |
| 换歌提示 | 岛展开、贴边、安静、正显示别的提示时不弹；刚启动时不为当前这首歌弹 |
| 音乐关掉 | 状态为空，不监听播放器，命令返回 `Music is switched off in Fuyu.` |
| 岛关掉 | 后台照常。任务栏歌词是独立窗口，只看音乐和 `lyricsTaskbar` 两个开关，自己读状态、查歌词，按代码照常显示；点它打开音乐页要靠岛 |

任务栏歌词（只 Win11）：宽 280，内容是封面、歌词、歌名-歌手、上一首/播放/下一首。空闲时隐藏，或缩成 40 宽的图标。点它打开岛的音乐页。全屏、那条任务栏被最大化窗口盖住、放不下、任务栏自动隐藏时，它隐藏。

歌词来源顺序：

1. 本地文件夹里的 `.lrc` / `.ttml`（单个最多 512KB）。
2. `lyricsOnline` 和 `lyricsChinese` 都开时，酷狗客户端的本机缓存（只 Windows）。
3. 岛自己的在线缓存。
4. 在线。Apple Music 只在开关开、有令牌、播放器就是 Apple Music 时排最先；其余见下表。

| 情形 | 在线顺序 |
|---|---|
| 中文来源关 | lrclib |
| 中文来源开，有网易云曲目 ID | 网易云 → 酷狗 → QQ → lrclib |
| 中文来源开，歌名或歌手含汉字 | 酷狗 → QQ → 网易云 → lrclib |
| 中文来源开，其他 | lrclib → 酷狗 → QQ → 网易云 |

插件登记的歌词来源：`beforeBuiltin` 或 `order` 小于 50 的排在所有内置来源前面，其余排在最后。

中文来源开时先要逐字歌词，逐行的留作备用。匹配要求同歌手且时长差 ≤3 秒，放宽时 ≤6 秒。

时间补偿 = 全局 + 自动 + 播放器 + 单曲。自动部分：浏览器 −380ms，原生播放器 −280ms，岛自己计时时为 0。

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 读播放器 | 系统媒体会话（SMTC），单次调用超时 3 秒；没有会话时按出声进程 + 窗口标题认 | 随包 MediaRemoteAdapter 子进程（`/usr/bin/perl`）；没有会话时也按出声进程 + 窗口标题认，认不准的标成未确认 |
| 断线 | 1、2、4……最长 60 秒重连，稳定 30 秒后重新从 1 秒算；事件监听连续重试 8 次不成就停，只剩 60 秒一次的兜底读取 | 2 秒起、最长 60 秒；连续 3 次启动后没收到数据、5 秒内就退出，不再启动它，改用 AppleScript（没有随机、循环） |
| 控制哪个播放器 | 可以指定 | 只有系统给出的当前这一个，指定的来源被忽略 |
| 认不准播放器 | — | 不发任何控制，按钮置灰 |
| 任务栏歌词 | 有，只 Win11 | 没有；**代码里也没有菜单栏歌词** |
| 繁体歌词转简体 | 有 | 没有 |
| 酷狗本机缓存 | 有（`%APPDATA%\KuGou8\KuGou.ini` 里写的文件夹，加系统盘的 `KuGou\Lyric`） | 没有 |
| InfLink 一键安装 | 有 | 没有 |
| 切换音频输出 | 三个默认角色一起切，通信角色切不成不算失败 | 切系统默认输出 |
| Apple Music 令牌 | 凭据管理器 | 钥匙串 |

允许的播放器：没有白名单，系统报出来的都显示。另有一张 78 项的名字表，两个平台共用，用来显示名字、无会话时认窗口：网易云、QQ 音乐、酷狗、酷我、汽水、洛雪、飞牛、音流、Feishin、Spotify、Apple Music、iTunes、TIDAL、Deezer、Qobuz、Amazon Music、YouTube Music、foobar2000、MusicBee、AIMP、Winamp、VLC、PotPlayer、mpv、MPC、WMP、Groove，以及 Chrome、Edge、Firefox、Brave、Opera、Vivaldi、Arc 等浏览器。用户可以再加自定义播放器。

### 必须保住的规则

播放器和控制

- 全部暂停时停在最后播放的播放器；读到空列表后又出现播放器才忘记它，读失败或关音乐不忘；各窗口一致（434660235、e37f697f4、05cec4bbc、838bfe4d3）。
- Mac 认不准是哪个播放器时不发任何控制，按钮置灰（5de5838da）。
- Windows 上指定了播放器就只控制它：不在了或不接受就报错，不改去控制别的播放器；没指定时才自动选，最后才发媒体键（be08cefbf）。
- 找播放器的进程时看进程名，不看「哪个进程名里含这个词」：两边相等，或一方是另一方的开头且短的那个至少 5 个字符（d916527ce）。没有会话、按出声进程认播放器时，用的是名字表里的关键词包含。
- 设置、提示、页面三处名字一致（2d4060b10、d8fabb073）。
- Mac 报「暂停」但同一播放器在出声时，沿用原来的曲目信息（eedf28a94）。
- 系统媒体服务断开后要自己退避重连（5053079d9）。
- 刷新途中切换来源，要补读一次（1fa47a8ff）。
- 岛自己的提示音不能占用系统「正在播放」（495a156f6、ef5d5ee73）。
- 按媒体键后没有曲目了，托盘里的音乐块要清空（26aed7b1a）。
- Apple Music（Windows）歌手栏里混进的专辑名要去掉（097499b29）。
- Mac 的适配器子进程随岛退出（bf74e330b）。

进度

- 拖动后 2 秒内，和目标差 1.5 秒以上的旧位置不能把进度拉回（11534ac1f）。
- 每个会话一个时钟：回退 ≤1.5 秒忽略，暂停时用岛自己的估计（7df20d529）。
- Mac 播放器跳位超过 1.5 秒立即通知（13381f298）。
- 进度和歌词按播放速度走；改速度时先按旧速度结算（d705588aa、a48aaec0f）。
- 不报进度的播放器由岛计时（45ded924f、f94342282）。

封面和波形

- 封面晚到、换图、只有封面到，都要更新（269e7eaea、f2936a55d）。
- 封面类型看文件内容，不信播放器报的类型（d2c86eb4a）。
- 封面色光晕不溢出音乐页（ea4a7cdbb）。
- 用户自定义的高亮色优先于封面色（917bcc206）。
- 近乎无声满 1 秒就停波形动画（291799b4e）。
- 歌词出现时波形保留（a487a3cc4）。

歌词

- 查询失败要重试、能手动刷新；「没找到」不自动重试（f8149c79d）。
- 任何一个来源报错时，不缓存「没有歌词」（79a62099a）。
- 只按歌名兜底时两边时长都要知道且差 ≤3 秒；Mac 暂停时时钟不走（471172f60）。
- 缓存按版本分开（Live、Remix、伴奏等）。匹配只挡一个方向：找到的带 Remix、伴奏、DJ、纯音乐、童声、变速等标记、而正在放的没有，就不用；Live、现场、Remaster 不挡，可以用原版歌词。feat. 只影响歌手部分（f1d06c37e、e9348ab3b、f482934f1、56e0d9c59、b6a67fe53、cee01c670）。
- 网易云标记为纯音乐就停止查找，显示「纯音乐，请欣赏」；前面的来源已经给出逐行歌词时用那份；只按歌名兜底查到的标记不算（18edbb093）。
- 本地歌词要认 UTF-8、UTF-16、GBK、Big5、Windows-1252；个别坏字节不改变整篇的编码判断（aa387fbeb、5694b0d60、f6230ec75、f25033ce2、b221327c9）。
- 歌名是简体而歌词是繁体时转成简体（32c066dbe，只 Windows）。
- 前奏和间奏放音符，不留着上一句（ca6ab72e6）。
- 关掉逐字高亮，长歌词仍要滚动（596595910）。

收起条、组件、任务栏

- 消息、等待、会议提醒过后，歌词按真实时间接上；「等待用户」插播 4 秒（03307d771）。
- 已结束、只是「轮到你」的 AI 会话不占住歌词位置（728131700）。
- 居中项和歌词并存；岛窄于 440px 时居中项移到右边（07318add9）。
- 歌词组件在前奏和暂停时仍有内容；桌面组件窗口也要能拿到媒体数据（9150aae62、9f86d5367）。
- 点任务栏歌词后岛要拿到焦点，这样点外面能收起（b8d260c9b）。
- 无标题栏窗口最大化不算全屏，但它盖住的那条任务栏上的部件要隐藏（8e9823e56、77b51a0d0）。
- 换到不提示的来源时，取消还没弹的换歌提示（682d7bcda）。
- InfLink 下载走国内镜像；失败要说清原因（fa8656bfd）。

### 数据和对外接口

| 类别 | 内容 |
|---|---|
| 本机存储（同步） | `fuyu-lyrics-offsets`：单曲偏移，±10 秒，存的值取整到 100ms，界面每次调 500ms，最多 500 首 |
| 本机存储（不同步） | `fuyu-music-sources`：播放器优先级，60 天没见到就删；`fuyu-music-last-played`；`fuyu-lyrics-source-offsets`：播放器偏移，±10 秒，最多 64 个 |
| 文件 | `media-custom-players.json`（`[{id,label}]`）；`lyrics-cache/<16 位哈希>.json`，最多 2000 个，「没找到」记 24 小时，匹配版本 5，旧版本当没有 |
| 凭据 | `com.tixxin.fuyu.apple-music` / `media-user-token` |
| 媒体命令 | `get_media_state`、`get_audio_level`、`media_play_pause`、`media_next`、`media_previous`、`media_toggle_shuffle`、`media_cycle_repeat`、`media_seek`、`media_set_volume` |
| 播放器命令 | `get_custom_media_players`、`add_custom_media_player`、`remove_custom_media_player`、`list_media_player_candidates`、`get_media_source_app`、`is_media_source_frontmost` |
| 歌词命令 | `get_lyrics`、`get_inflink_state`、`install_inflink`、`has_apple_music_token`、`save_apple_music_token`、`delete_apple_music_token` |
| 任务栏、输出命令 | `show_taskbar_lyrics`、`get_taskbar_layout`、`taskbar_dock`、`taskbar_undock`、`get_audio_outputs`、`set_default_audio_output` |
| 事件 | `media-session-changed`、`apple-music-token-changed`、`taskbar-lyrics-request`、`taskbar-lyrics-align`、`taskbar-dock-changed`、`audio-outputs-changed` |
| 插件服务 | `media/v1`：nowPlaying、sessions、playPause、next、previous、seek、changed；`lyrics/v1`：lookup、sources、changed。宿主方法 `media.*` 和 `lyrics.lookup`（2be6b1a4b）。给插件的封面 ≤512KB 时原样给，超过才缩到最大边 256px、JPEG 质量 75，仍超过就不给 |
| 窗口 | `taskbar-lyrics`（`?window=taskbar-lyrics`，280×48，置顶，不抢焦点） |
| `get_media_state` 等返回的状态 | `{available, audioActive, audioPeak, playbackStatus, title, artist, album, thumbnail, trackId, positionMs, durationMs, playbackRate, canSeek, canNext, canPrevious, canPlayPause, shuffleActive, canShuffle, repeatMode, canRepeat, volume, sourceApp, activeSessionId, sessions, updatedAt}`；`volume` 是系统音量 0–1，读不到为 -1 |
| `media-session-changed` 的内容 | `{kind, at, sessionId}`，`kind` 为 `track` / `playback` |

刷新：靠事件，另有 60 秒兜底。`now-playing` 有事件时 15 秒兜底，没有事件时 2.5 秒一次，读失败后等 30 秒。

外部地址：

| 用途 | 地址 |
|---|---|
| lrclib | `lrclib.net/api`（超时 8 秒） |
| 网易云 | `music.163.com/api/cloudsearch/pc`、`/api/search/get/web`、`/api/song/lyric/v1`、`/api/song/lyric` |
| 酷狗 | `mobilecdn.kugou.com/api/v3/search/song`（http）、`lyrics.kugou.com/search`、`/download` |
| QQ 音乐 | `c.y.qq.com`（`smartbox_new.fcg`）、`u.y.qq.com/cgi-bin/musicu.fcg` |
| AMLL 逐字库 | `raw.githubusercontent.com/amll-dev/amll-ttml-db/main/ncm-lyrics`（超时 4 秒，≤1MB） |
| Apple Music | `music.apple.com/us/browse`、`amp-api.music.apple.com/v1` |
| InfLink | `api.github.com/repos/apoint123/InfLink-rs/releases/latest`；下载走全应用共用的镜像表（`github-mirrors.json` 管开关和顺序）：`gh-proxy.org`、`gh-proxy.com`、`hk.gh-proxy.org`、`ghproxy.net`；校验 sha256，≤32MB；不能接着下，所以选定来源后不因为慢换（C344） |

### 能直接搬的测试

只看了文件开头的引用和用例名，没有逐条读断言。

| 分类 | 文件 |
|---|---|
| 纯规则（JS，`tests/unit/music/`） | `audio-outputs`、`island-lyrics-note`、`lyrics-intro`、`lyrics-lookup`、`lyrics-source-offsets`、`lyrics-translation-offsets`、`media-seek`、`media-source-label`、`media`、`music-source-priority`、`song-line`（都是 `.test.mjs`） |
| 纯规则（Rust，`src/desktop/tauri/crates/fuyu-kernel/src/`） | `media_control/` 的 `cache_tests.rs`、`players_tests.rs`、`reconnect_tests.rs`、`timeline_clock_tests.rs`；`lyrics/` 的 `local_tests.rs`，以及 `mod`、`kugou_cache`、`matching`、`krc`、`qrc`、`ttml`、`netease`、`qq`、`kugou`、`applemusic`、`amll`、`found` 各 `.rs` 里的内联测试 |
| 一部分能搬 | `lyrics.test.mjs`、`taskbar-lyrics.test.mjs`（规则之外还读源码文本）；`lyrics-karaoke.test.mjs`（规则之外还渲染 React） |
| 绑在界面或系统上 | `media-host.test.mjs`、`play-sound.test.mjs`、`tests/unit/plugin/e66-now-playing.test.mjs`、`media_control/service_macos_tests.rs`、回归页 `tests/regression/music/` |

### 和文档对不上的

| 文档 | 文档说 | 代码 |
|---|---|---|
| `docs/features/music-and-lyrics.md` | 在线歌词默认关闭 | 新装默认开，只有老设置缺字段时按关 |
| 同上，`docs/architecture/platforms.md` 也这样写 | 任务栏歌词的数据由岛窗口推送，按钮转回岛执行 | 任务栏窗口自己读状态、查歌词、发命令；只有打开音乐页和对齐走岛 |
| `docs/features/music-players.md` | 30 秒兜底刷新 | 60 秒 |

## 十、设备和电量

### 一句话

耳机、键鼠、充电器插拔时在岛上提示一下；显示外设电量，低电时提醒；摄像头或麦克风在用时亮出标记。

对应三个内置插件：`device-events`、`peripheral-battery`、`device-use`，都默认开。

### 设置项

| 键 | 默认 | 范围 / 说明 | 同步 |
|---|---|---|---|
| `deviceAlerts` | 开 | 插拔提示，对应插件 `device-events` 的开关 | 只在首次合并时 |
| `deviceUseIndicator` | 开 | 摄像头、麦克风标记，对应插件 `device-use` 的开关 | 只在首次合并时 |
| `peripheralLowBatteryAlert` | 开 | 外设低电提醒 | 是 |
| `peripheralLowBatteryThreshold` | 20 | 5–50，步 5 | 是 |

外设电量放到面板或收起条，走 `fuyu-custom-panels` / `fuyu-collapsed-items`，两处默认都不放；这两项要用户开启对应的同步组才同步。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 插拔提示 | 耳机连上/断开、外设连上、插上/拔下电源；显示 3 秒，带电量；≤20% 用警告色 |
| 等电量 | 蓝牙音频设备连上后最多等 3 次读数，别的音频设备马上提示；键鼠最多等 2 次 |
| 刚启动 | 已经连着的设备不提示 |
| 外设断开 | 键鼠断开不提示 |
| 低电提醒 | 到阈值提醒一次，每条 3 秒，多个排队；回到阈值 +10 后才会再提醒（界面也认 `charging`，但后台现在不给这一项） |
| 收起条电量 | 显示最低的一个；60 分钟及以上没消息的不算；没有就不显示 |
| 电量组件 | 在线的排前面，久没消息的写「上次：…」；没有外设时有说明 |
| 读取出错 | 保留上次的列表，不当成全部断开 |
| Mac 没给蓝牙权限 | 组件里显示授权提示 |
| 摄像头、麦克风 | 收起条和侧边栏出现按钮，点开系统隐私设置；刘海光晕摄像头绿 `#30d158`、麦克风橙 `#ff9f0a` |
| 岛展开、贴边、安静 | 不弹插拔提示；低电提醒留到能显示时再报 |
| 岛关掉 | 不显示，也不改发系统通知 |
| 断网 | 无影响，不联网 |

后台读取间隔（秒）：

| 模式 | 输出设备 | 电源 | 外设 | 电量 |
|---|---|---|---|---|
| 正常 | 1 | 2 | 15 | 60 |
| 智能，岛收起 | 2 | 4 | 45 | 180 |
| 省电，岛展开 | 2 | 4 | 30 | 120 |
| 省电，岛收起 | 3 | 6 | 90 | 300 |

只开外设电量、又没有地方在看时，后台停下不读。

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 蓝牙电量 | 直接问低功耗蓝牙设备（每步最多 3 秒、整轮 10 秒），加系统设备属性 | 读 `system_profiler` 的蓝牙信息和 HID 电量；有蓝牙权限时再读经典蓝牙和低功耗蓝牙。有主电量用主电量，没有就取左右较低的一只，不看充电盒 |
| 触控板电量 | 只有接在罗技接收器上的；蓝牙那条路只认键盘和鼠标 | 有 |
| 蓝牙权限 | 不用 | 经典蓝牙和低功耗蓝牙这两路要；没权限时 `system_profiler` 和 HID 的电量照样有 |
| 罗技接收器 | 有 | 有；必须在主线程初始化，最多等 5 秒 |
| 摄像头 | 知道是哪个程序 | 只知道有人在用，名字为空 |
| 麦克风 | 知道是哪个程序 | 知道是哪个程序；读不到进程列表时名字为空 |
| 占用变化 | 注册表变化通知，60 秒复查；监视不上改 2 秒一次 | 每 2 秒读一次 |

罗技：厂商号 `046D`，接收器 `C52B`、`C532`、`C534`、`C539`、`C53A`、`C53F`、`C541`、`C545`、`C547`、`C548`、`C54D`，每个接收器 6 个位置；设备睡着后最后的电量保留 24 小时。

读不到的：别家 2.4G 接收器、有线设备、系统自己也看不到电量的设备（这条来自文档，没逐一核实）。

### 必须保住的规则

- 键鼠睡醒不算新连接：24 小时内回来的不提示，已提醒过的低电等级也保留（da9db49e6）。
- 罗技设备从接收器换到蓝牙后，只列一次（268b6c58b）。
- 旧电量要标明是上次的；1 小时以上没消息的不上收起条（5ac9c1375）。
- 没能显示出来的低电提醒，不算提醒过，以后要补报（cc3b3450b、2ac0e0e02）。
- 读失败不等于设备全断开；第一次读成功之前不做比较（f726554fc）。
- 没人看电量时，后台不为它醒来（718c22776）。
- Windows 上电量和系统设置里看到的一致；同一设备两种读法按地址合成一条，以系统的数字为准（741a83dad）。
- Mac 上读罗技设备要在主线程初始化，否则会闪退（505e3d38b）。
- 占用和插拔变化由后台推送，界面不自己轮询（8cab6a6ca）。外设电量不一样：界面每 60 / 180 / 120 / 300 秒取一次（平常 / 智能收起 / 省电展开 / 省电收起），后台靠这个知道有人在看，没人取就休眠。
- 电源读数还给「保持唤醒」用，不只是提示（现在的代码，`device_events/mod.rs`）。

### 数据和对外接口

| 类别 | 内容 |
|---|---|
| 命令 | `get_peripheral_batteries`（插件关着返回空）、`get_bluetooth_battery_access`、`request_bluetooth_battery_access`、`open_bluetooth_privacy_settings`、`get_device_use`、`watch_device_use`、`unwatch_device_use`、`open_device_privacy_settings` |
| 事件 | `device-alert`，kind 有 `audioConnected`、`audioDisconnected`、`peripheralConnected`、`batteryLow`、`powerConnected`、`powerDisconnected`；内容：连上 `{name, device, battery}`、音频断开 `{name, device}`、低电 `{name, battery}`、电源 `{battery}`；`peripheral-batteries`；`device-use-changed`（`{camera:[],microphone:[]}`） |
| 电量字段 | `id`、`name`、`kind`（headphones / headset / speaker / mouse / keyboard / trackpad）、`battery`、`lastSeenMinutes`（设备在线时没有这一项；一小时内按 5 分钟取整，之后按整小时） |
| 桌面组件 | `peripheral-battery` |
| Windows 注册表（只读） | `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore` |
| 系统隐私页 | `ms-settings:privacy-webcam`、`ms-settings:privacy-microphone`；Mac 为 `x-apple.systempreferences:com.apple.preference.security?Privacy_Camera` / `Privacy_Microphone` |

### 能直接搬的测试

只看了文件开头的引用和用例名，没有逐条读断言。

| 分类 | 文件 |
|---|---|
| 纯规则（JS） | `tests/unit/system/device-use.test.mjs`、`tests/unit/system/peripheral-low-battery.test.mjs` |
| 纯规则（Rust，`src/desktop/tauri/crates/fuyu-kernel/src/`） | `device_events/tests.rs`（插拔、等电量、低电分级、睡醒、合并、轮询间隔）、`device_use/mod.rs` 内联 |
| 纯规则（Rust，用例没细看） | `device_events/readers_macos_tests.rs`、`device_events/receivers.rs`、`crates/fuyu-platform` 的 `logitech/hidpp.rs` |
| 绑在线程上，规则可参考 | `device_use/watch.rs` 内联 |
| 绑在界面上 | `tests/regression/system/peripheral-battery.tsx` |

### 和文档对不上的

| 文档 | 文档说 | 代码 |
|---|---|---|
| `docs/features/system-alerts.md` | `device-events` 在低电量时提示 | 后台会发 `batteryLow`，但界面忽略它；低电提醒由 `peripheral-battery` 按用户阈值做 |
| 同上 | 关掉插件，对应后台线程立即停止 | `device-events` 和 `peripheral-battery` 共用一个后台，两个都关才停 |

## 十一、系统状态

### 一句话

调音量、亮度时在岛上提示；小组件和收起条看 CPU、内存、网速、电池、时钟；大写锁定提示；详细监控由官方插件 `@fuyu/system-monitor` 做。

### 设置项

| 位置 | 键 | 默认 | 范围 / 说明 | 同步 |
|---|---|---|---|---|
| `fuyu-settings` | `levelPopup` | 开 | 音量亮度提示，对应插件 `system-levels` 的开关 | 只在首次合并时 |
| `system-levels` 配置 | `hideNativeOsd` | 关 | 隐藏系统自带提示，只 Windows | 否 |
| 插件开关 | `caps-lock` | 关 | 大写锁定提示 | 否 |
| `caps-lock` 配置 | `mode` | `both` | `flash` / `badge` / `both` | 否 |
| `caps-lock` 配置 | `offAlert` | 开 | 关大写时也提示 | 否 |
| `caps-lock` 配置 | `badgeClick` | 开 | 点角标关掉大写 | 否 |
| `caps-lock` 配置 | `passwordWarn` | 开 | 密码框提醒，只 Windows | 否 |
| `caps-lock` 配置 | `numLock` | 关 | 数字锁定提示，只 Windows | 否 |
| `fuyu-battery-prefs` | `showCurve` | 开 | 电量曲线 | 是 |
| `fuyu-battery-prefs` | `collapsedMode` | `percent` | `percent` / `time` | 是 |
| `fuyu-clock-prefs` | `format` | `24h` | `system` / `24h` / `12h` | 是 |
| `fuyu-clock-prefs` | `showSeconds` | 关 | 显示秒 | 是 |
| `fuyu-clock-prefs` | `dateMode` | `none` | `none` / `short` / `weekday` / `dateWeekday` | 是 |
| `fuyu-clock-prefs` | `clickAction` | `calendar` | `calendar` / `none` | 是 |
| `fuyu-clock-prefs` | `periodSize` | `same` | `same` / `medium` / `small` | 是 |
| `fuyu-quick-launch` | 列表 | 终端、文件、计算器、设置 | 最多 16 个 | 否 |

`system-monitor` 插件的设置（插件数据目录 `config.json`）：

| 键 | 默认 | 范围 |
|---|---|---|
| `intervalMs` | 2000 | 界面给 1 / 2 / 5 / 10 秒，存的值限在 1000–10000 |
| `showOnBar`、`barCpu`、`barMemory` | 开 | 收起条显示、CPU、内存 |
| `barCpuTemperature`、`barGpuTemperature` | 关 | 只 Windows |
| `barVram`、`barNetwork`、`barDisk`、`barBattery` | 关 | 显存、网速、系统盘剩余、电池 |
| `backgroundHistory` | 关 | 关着页面也记网速和 GPU，只 Windows |
| `layout` | `auto` | `auto` / `single` / `double` |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 音量、亮度提示 | 1.5 秒；0% 或静音用静音图标，低于 50% 用小音量图标 |
| 收起条滚轮 | 默认什么都不做（`wheelUp`、`wheelDown` 都是 `none`）；用户设成调音量后，每格 5% |
| 拖滑块 | 立即生效；松手后短时间不理系统回报（音量 300ms、亮度 800ms） |
| 读不到亮度 | 写明原因，60 秒后再试 |
| CPU、内存、网速组件 | 面板打开时 2 秒一次（省电 5 秒），收起不读；没有值显示「–」；网速图 24 个点 |
| 占内存最多的程序 | 前 5 个；Windows 可以释放，受保护的（浮屿自己、系统、全屏、最前面的）不能 |
| 电池 | 分充电中、已充满、已接通电源、用电池；≤20% 且没插电时变色；收起条 60 秒更新（省电 120 / 300 秒） |
| 没有电池 | 收起条不显示，组件有说明 |
| 快捷方式指向网络位置 | 第一次打开要问；允许后记住那一个路径 |
| 大写锁定打开 / 关闭 | 提示 1.5 秒 / 0.9 秒；`badge` 或 `both` 时留角标 |
| 大写开着、焦点在别的程序的密码框 | 一直提示，直到离开或关掉大写（只 Windows） |
| 睡眠醒来后状态变了 | 只更新角标，不弹提示 |
| 岛展开 | 音量亮度不弹；大写用右上角小胶囊 |
| 岛贴边 | 音量亮度不弹；大写提示时岛滑出来，结束再收回 |
| 安静 | 音量亮度、大写都不弹 |
| 岛关掉 | 不显示，也不改发系统通知；系统自带的音量提示要恢复 |
| 断网 | 网速为 0，其余无影响 |

系统监控插件：

- 页面开着：主要读数 1 秒、GPU 2 秒、程序 3 秒、电池 10 秒。系统盘只在勾了 `barDisk` 且收起条正在显示时读，30 秒一次。
- 页面关着：CPU 每 5 秒记一次；Mac 上网速也每 5 秒、GPU 每 15 秒；开了 `backgroundHistory` 时网速和 GPU 都是每 5 秒。
- 曲线是最近 5 分钟；程序最多列 10 个；宽于 600px 排两栏。
- 读不到的块整块不显示。
- 岛、侧边栏等窗口全关时停止采样，15 秒后退掉 Windows 的 PowerShell 助手；开了 `backgroundHistory` 时照旧记录。

| 读数 | 变黄 | 变红 |
|---|---|---|
| CPU、GPU 占用 | 70% | 90% |
| 内存、显存 | 80% | 92% |
| CPU 温度 | 75°C | 90°C |
| GPU 温度 | 75°C | 87°C |
| 系统盘已用 | 85% | 95% |
| 电池（没充电时） | ≤20% | ≤10% |

### Windows 和 Mac 的不同

| 项 | Windows | Mac |
|---|---|---|
| 亮度 | 内建屏和外接屏 | 只有内建屏 |
| 隐藏系统自带提示 | 有 | 没有，开关不显示 |
| 释放内存 | 有 | 没有 |
| 网速算哪些网卡 | 按接口编号 | 只算 `en*`、`awdl*`、`llw*` |
| 密码框提醒、数字锁定 | 有 | 没有 |
| 大写键只用来切输入法 | — | 状态不变，不提示 |
| 监控：CPU 温度、GPU 各引擎、GPU 温度和功耗、程序图标 | 有（GPU 温度和功耗要 NVIDIA 显卡） | 没有 |
| 监控：显存 | 有 | 显示共享内存 |
| 监控用到的程序 | `powershell.exe`（空闲 60 秒退出）、`nvidia-smi` | `vm_stat`、`ps`、`ioreg`、`osascript`；`netstat`、`pmset` 只在旧版浮屿上用 |

### 必须保住的规则

音量和亮度

- 静音时，只有比拖动开始前更响（或拉到 100%）才取消静音；所有入口一样；不知道原音量就保持静音（4698f878c、0e34062ec、cbc8a8f84、d862f0223）。
- 拖动中系统回报不能拉回滑块；拖动被打断时保留最后的值；静音状态照常更新（6e4c23748、c37e2f078）。
- 收起条滚轮设成调音量时，每格 5%（9c2d7a0e1）。
- 隐藏的系统自带提示必须能恢复：关开关、关插件、安静模式、关岛、退出、崩溃后重启都要（d4c34a633）。

系统信息

- 插着电但没在充，显示插头和「已接通电源」；收起条电池每分钟更新（3de34dfa5、f68061d3b）。
- Mac 网速不把 VPN、代理隧道重复算进去（8a2b69659）。
- 网卡重新计数时，网速不能冒出一个尖峰（eb8af4b23、805bf1539）。
- 浮屿自己的进程合成一组；别的程序的 WebView2、node 不算进来（5ecf2853b）。
- 快捷方式指向网络位置时，第一次打开要问；快捷方式里的位置信息长度不对时也不能漏掉网络标记（b21e23145）。
- 没有电池的电脑，默认页面不放电池（1e92670ac、a11094094）。
- 时钟每个数字占一样的宽，走秒时不左右晃（75fcf7403）。

大写锁定

- 打开提示 1.5 秒，关闭提示 0.9 秒（dce7b8d2d）。

系统监控插件

- 收起条看不见时（展开、贴边、隐藏、显示器睡着）停止为它采样（8931c18ce）。
- 显示器是否睡着按本会话判断；重新出现时网速先显示上次的值，约 0.6 秒后更新（b08d74452）。
- 刚有输入时不能算成空闲了几周。只有以为屏幕已熄灭时才问系统，鼠标移动引起的最多每 500ms 一次，点击、按键、切换应用时马上问（144c9f52b）。
- 网速和电池由浮屿提供，不为它们常驻 PowerShell（76d057ded）。
- 关页面后立即补读一次 GPU（0d00a5d74）。
- 关页面不清曲线（3d8aec134）。
- 两个样本时间相同，留后一个（68d862def）。
- Windows 显示程序图标（5efb72c9c）。

### 数据和对外接口

| 类别 | 内容 |
|---|---|
| 音量亮度命令 | `get_system_levels`、`set_system_volume`、`set_system_brightness`、`set_hide_native_osd`、`get_audio_outputs`、`set_default_audio_output` |
| 系统信息命令 | `get_system_stats`、`get_top_memory_apps`、`trim_memory_apps`、`launch_quick_app`、`launch_quick_app_path`、`quick_app_info` |
| 其他命令 | `get_caps_lock_state`、`turn_off_caps_lock`、`get_displays_awake` |
| 事件 | `system-level-changed`（`{kind: "volume", level, muted}` 或 `{kind: "brightness", level}`，`level` 为 0–1）、`audio-outputs-changed`、`caps-lock-changed`、`num-lock-changed`（`{on, source}`，source 为 key 或 wake）、`caps-lock-password-field-changed`、`caps-lock-demo`、`displays-awake-changed` |
| 同窗口事件 | `fuyu-battery-prefs-changed`、`fuyu-clock-prefs-changed` |
| 本机存储（不同步） | `fuyu-battery-history`（72 点、24 小时）、`fuyu-quick-launch`、`fuyu-caps-lock-demo`（5 秒内有效） |
| 文件 | `native-osd-state.json`、`quick-launch-network.json`（`version: 1`，坏了就当没允许过）；监控插件的 `config.json`、`thermal-zone.json` |
| 桌面组件 | `system-status`、`battery`、`launcher`（小、中），`network`、`levels`（小） |
| 插件服务 | 监控插件提供 `fuyu.system-monitor/v1`，可选用 `system-control/v1` |

读取间隔：音量能订阅就靠事件，每 1 秒检查一次默认输出设备变没变，变了才重取；没有可用的音量设备，或订阅不到设备变化时，每 5 秒重取；音量订阅不上时 100ms 读一次；亮度 400ms，20 秒没变后 1 秒；大写锁定 150ms，密码框 300ms。

### 能直接搬的测试

只看了文件开头的引用和用例名，没有逐条读断言。

| 分类 | 文件 |
|---|---|
| 纯规则（JS，`tests/unit/system/`） | `battery-details`、`clock-prefs`、`level-hold`、`system-levels-osd`、`system-memory-top`、`system-monitor-bar`、`system-monitor-parse`、`system-monitor-thermal` |
| 纯规则（JS，`tests/unit/settings/`） | `caps-lock-config`、`caps-lock` |
| 调度规则，用假的数据源 | `system-monitor-scheduler`、`system-monitor-native`、`system-monitor-disk-battery`、`system-monitor-mac-cost` |
| 纯规则（Rust，`src/desktop/tauri/crates/fuyu-kernel/src/`） | `system_widgets/stats.rs`、`memory_apps_tests.rs`、`network_apps.rs`（用临时文件）、`shortcut_file.rs`、`network_place.rs`；`caps_lock/mod.rs`；`system_levels/mod.rs`、`native_osd_tests.rs`、`outputs.rs` |
| 纯规则（Rust，壳） | `src/desktop/tauri/src/system_levels/mod.rs` 里的静音规则 |
| 绑在界面或插件宿主上 | `system-monitor-idle`、`system-control-host`、`visibility-interval`；回归页 `tests/regression/system/` 的 `battery-chip`、`level-slider` |

监控插件的样例数据在插件自己的 `test/fixtures`。

### 和文档对不上的

| 文档 | 文档说 | 代码 |
|---|---|---|
| `docs/architecture/platforms.md` 音量行 | Mac 每 100ms 读音量，每 2 秒重取默认设备 | 能订阅时靠事件，1 秒检查一次，默认设备变了才重取；订阅不上才 100ms |
| 同一行 | Mac 上没有亮度提示 | 有，限内建屏；同一文档的「亮度」行写的是「部分支持」 |

## 十二、桌面组件

**一句话**：把待办、日历、音乐、系统状态等小卡片贴在桌面上，每个显示器一层透明画布。入口：设置 → 外观；设置 → 通用 → 桌面上显示什么；插件页的「放到桌面」。

### 设置项

存在键 `fuyu-desktop-widgets`（整块一个 JSON），以家目录 `settings.json` 为准，各窗口的 `localStorage` 是镜像。**不同步**（白名单里是 `local`）；进设置备份。

| 字段 | 默认 | 取值 |
|---|---|---|
| `enabled` | `false` | 布尔 |
| `widgets[].id`、`widgetId`、`pluginId` | — | 卡片编号、组件编号、组件所属插件 |
| `monitorKey` | `null`（主屏） | `"x,y:宽x高"`，物理像素 |
| `locked` | `false` | 布尔；锁定后不能拖、缩放、移除 |
| `opacity` | 84 | 0–100 |
| `widgets[].size` | 按组件，缺省 `m` | `s` 208×144、`m` 320×176、`l` 320×272、`w` 480×160、`xl` 480×304 |
| `widgets[].x / y / width / height` | — | 对齐 16 px 网格；宽 128–960，高 96–720 |
| `widgets[].monitorKey` | 省略 = 跟全局 | 同上 |
| `widgets[].hidden`、`fresh` | 省略 | 只在为真时写 |
| `appearance.material` | 省略 | `solid` / `liquid-glass` / `image` / `frameless` |
| `appearance.preset` | 省略 | `ios-solid`（配 `solid`）/ `ios-glass`（配 `liquid-glass`）；和材质对不上就丢掉 |
| `appearance.opacity / blur` | 省略 | 0–100 / 0–48 |
| `appearance.image` | 省略 | `grantId`（16 位十六进制，缺了整项丢掉）、`mode`、`label`；`fit` cover/contain/fill；`intervalSec` 10–86400，默认 300；`order` sequential/shuffle；`scrim` 0–80，默认 28；`blur` 0–24，默认 0 |
| `widgets[].config` | 省略 | 组件自己的设置，单个最大 16 KB |

- 起始布局两张：待办（`m`）、系统状态（`s`），靠右边。
- 上限：一个插件的设置合计 32 KB，布局 256 KB，总存储 1 MB，一个插件最多 8 张卡。
- 「日常」组件（喝水、习惯、便签、番茄钟、倒数日、城市）的数据在 `fuyu-daily-widgets`（`version: 1`，版本不对按空的算），不在布局里。番茄钟 25 / 45 / 15 / 60 分钟；喝水目标 8 / 10 / 12 / 6；习惯最多 4 个、名字 16 字；倒数日最多 8 个、名字 24 字；世界时钟 3 个城市。`water`、`habits`、`focus` 留 70 天，`checkins` 全留，便签最多 2000 字。跟着设置同步（按天、按字段合并，番茄钟和当前倒数日序号留在本机）；升级时本机早就有的内容按「从没改过」算，不能盖掉别的设备改过的；两边都没改过时杯数和专注取大、习惯取并集，各台结果一样。同步抢在本机交出旧数据之前送来别处的数据时，两边合起来，不能整份换掉本机的记录。

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 卡片在桌面图标之上、所有程序窗口之下；空白处点击穿透到桌面 |
| 鼠标移到卡片 | 卡片上沿外出现工具条；上面没地方就放下沿外 |
| 拖动 | 8 px 内吸附画布边、别的卡片的边和隔一个间距的位置，都不沾就落到 16 px 网格；中线不吸附，只在正好对齐时显示参考线。卡片互不重叠，被占就推到最近空位，没空位退回原处 |
| 缩放 | 按 16 px 网格取整，不吸附别的卡片 |
| 移除 | 5 秒内可撤销 |
| 组件所属插件关着 | 卡片还在，写「〈组件名〉」暂未加载，写名字不写编号 |
| 拔掉显示器 | 它的卡片去主屏显示，存的归属不改；插回来自动回去 |
| 桌面被窗口盖住 ≥ 92% | 暂停刷新；露出来再读 |
| 灵动岛收起 / 展开 / 贴边 | 不受影响 |
| 灵动岛关掉 | 照常显示，两个开关互相独立 |
| 断网 | 本地数据的组件不受影响；联网组件由各自插件处理 |

### Windows 和 Mac 的不同

| | Windows | Mac |
|---|---|---|
| 窗口层 | 归属承载桌面图标的 `Progman` / `WorkerW`；每 2 秒巡检，掉了自动挂回 | 非激活面板，层级 = 桌面图标层 + 1；所有空间都在，不进调度中心 |
| 盖住 30 秒后 | 网页休眠 | 只停刷新，不休眠 |
| 玻璃卡片的壁纸 | 读得到，按物理像素对位 | 读不到；「iOS 玻璃」按最坏的壁纸算防看不清的底色 |
| 询问「允许插件加卡片」超时（10 分钟） | 关掉询问框 | 只关本次弹的那个，不碰别的面板（7151c6302） |

两边在支持表里都还写「待真机实测」（2026-12-07）。

### 必须保住的规则

1. 画布空白处的点击必须落到桌面图标上（d848a5be8）。
2. Mac 上画布要高过访达的图标层，否则卡片收不到点击；定层级要放在最后一步，别被面板设置冲掉（4dda5f8dd、163dd98f6）。
3. Win+D 之后卡片还在，拖动它也不能掉到桌面后面（ddb275754、892ad7f76）。
4. 插件自己开的桌面层窗口享受同样的巡检；用户**明确关过**总开关才隐藏，从没设置过不算关（1846e4ba6、4c9b928f5）。
5. 不同缩放的多屏之间拖动，卡片不离开鼠标；可以直接拖到另一个屏（ac689aa88、0bd27286f）。
6. 插件窗口跨缩放不同的屏，逻辑尺寸不变（92e1753de、e9cb23b4b）；只在屏幕之间的缝里夹位置，屏幕外的坐标照原样换算（1ea24b62f）。
7. 显示器改了分辨率，先按完整键找，再按同一原点找；只有唯一一个匹配才用，否则显示在主屏。存的键不改写，换回原分辨率就回原位（ea04b3327）。
8. 新加的卡片按那块屏的真实大小摆，并避开那块屏上所有卡片，包括键是旧分辨率的（76e4570d9、36d12bb9b）。
9. 打开总开关可以挪动没人动过的起始卡片，但不能丢它的外观、设置和隐藏状态（6d3188e39）。
10. 从插件页放到桌面，存插件登记的组件编号，不是包名；老数据里的包名等插件登记后补正（f8ecb6d45）。
11. 没加载的组件显示名字，不显示编号（a20491fec）。
12. 几个窗口同时改布局：按卡片、按字段合并，不整份覆盖（921f5aafe、1747f8313）。
13. 别的窗口改了「日常」数据，从第一次读取起就要跟上，不能用旧副本盖掉（6ee7aa46e、adbc644a6）。
14. 连续打卡不能因为只留 70 天而断（77770e0b9）。
15. 番茄钟从 25:00 开始，按自己的秒走，不出现 25:01（f7658b284）。
16. 输入法选字时按 Esc 不关编辑框（7e48eb37a）。
17. 音乐、歌词、剪贴板、文件中转组件要自己取数，不依赖岛开着；但快捷键和点歌词的请求只由岛响应（9f86d5367、a9fe7ba01）。
18. 歌词组件：前奏显示下一句或歌手，暂停留在当前句，真没有才说没有（9150aae62）。
19. 开着「共享屏幕时隐藏」时，剪贴板组件只显示类型和时间；一个屏被盖住不影响别的屏（9e16b1188）。
20. 工具条不能盖住卡片自己的按钮；藏着时不接点击（59d719303）。
21. 插件的菜单、弹层可以伸出卡片并能点（e6f329b9f）。
22. 换壁纸时留着上一张，读好再换；不用的壁纸从内存丢掉（bb911e906、7c840108c）。
23. 系统缩放不是 100% 时，玻璃里的壁纸要和真壁纸对齐（cc09df03e）。
24. 玻璃卡片在亮底、壁纸黑边、读不到壁纸时字仍看得清；这条防护只管「iOS 玻璃」样式。系统关了透明效果时，「iOS 玻璃」用不透明底，普通液态玻璃不变（6f4ca1b4c、cf729885b）。
25. 官方布局插件保存时不能丢掉它不认识的外观样式（6ecc2f1ee）。
26. 插件替用户加卡片要先问：不能堵住别的请求；同一插件不叠弹；拒绝后 5 分钟内不再问；名字里的怪字符要清掉（7ba672418、921f5aafe）。
27. 组件里的操作成功不能闪「失败」（b79d8d2f0）。
28. Mac 上设完画布位置和大小，报告的是刚设的值，不是马上读回来的旧值，否则卡片会画错位置（1dfd2ac82）。
29. Windows 自带的壁纸轮播换图时，玻璃卡片和岛也要跟上：盯着系统的 `Themes` 文件夹，500 毫秒内的多次变化合成一次（63a3dd8ab）。
30. 休息提醒关着时，正在走的番茄钟照样到点（4c89872c9）。
31. 恢复只含设置的更新备份时，「日常」数据和快速启动留着不清（a43c3548e）。

### 数据和对外接口

- 窗口：`desktop-widgets-<n>`，地址 `?window=desktop-widgets&monitor=<键>`。
- 命令：`set_desktop_widgets_enabled`、`get_desktop_widgets_status`、`list_desktop_widget_monitors`、`set_desktop_widget_rects`、`get_/set_desktop_widget_frame`、`get_desktop_widget_cursor_target`、`set_desktop_widgets_interactive`、`open_desktop_widget_island_page`（500 毫秒内只认一次）、`pick_/list_/remove_desktop_widget_media`、`load_/save_desktop_widgets_settings`（带版本号，冲突时回最新）、`get_/set_plugin_desktop_widget_grant(s)`、`revoke_plugin_desktop_widget_grants`。
- 事件：`desktop-widgets-visibility`、`-frame`、`-monitors-changed`、`-settings-changed`、`desktop-widgets-plugin-grants-changed`。
- 插件服务 `fuyu.desktop-widgets/v1`：`status / list / add / update / remove`，事件 `instanceAdded / instanceRemoved / instanceChanged`。插件只管自己的卡片；挪动自己每张卡 10 秒最多 10 次。`add` 要先问用户：插件最多等 60 秒，没答就得到 `denied`，询问框最多留 10 分钟；浮屿没有窗口在最前时回 `not-foreground`；上一次还没答完再请求报 `pending-confirmation`；最多排 16 个，2 分钟过期。
- 插槽：`island.widget/v1`（岛上组件直接复用）、`desktop.widget/v1`。
- 文件（家目录）：`desktop-widgets-plugin-grants.json`、`desktop-widget-media.json`、`desktop-widget-media.key`、`desktop-widget-media-cache/`。图片单张 20 MB，文件夹最多 500 张；缓存里最长边 1280 px，6 MB 以内的 GIF 原样留；插件选图 10 秒最多 3 次；只认 png、jpg、jpeg、webp、gif、bmp。

### 能直接搬的测试

- 纯规则（`tests/unit/timer/`）：`desktop-widgets.test.mjs`、`-arrange`、`-bounds`、`-displays`、`-frame`、`-overlay`、`-plugin-ids`、`-presets`、`-storage-sync`、`daily-widgets-format`、`daily-widgets-store`、`daily-countdown`、`daily-countdown-lunar`、`pomodoro-rounds`。
- 纯规则（Rust）：`src/desktop/tauri/src/desktop_widgets/tests.rs`（几何、层级、巡检）、`media_tests.rs`。
- 绑在插件宿主上，只能搬场景：`desktop-widgets-service`、`-review-fixes`、`-review-round2`、`-review-round3`、`-e2e`、`-config-and-backdrop`。
- 绑在界面上：`tests/regression` 里的 `desktop-widget*`、`desktop-media-widgets`。

### 和文档对不上的

- `contracts/app-system.md` 把 `desktop-widgets` 也列成窗口 label；代码只建 `desktop-widgets-<n>`，不带编号的只是在权限判断里还认。
- `platforms.md` 写复用的组件只有待办、会议、月历、天气、计时器、系统监控；代码里音乐、歌词、剪贴板、文件中转等也能放。

## 十三、宠物

**一句话**：收起的岛正中间放一个会动的图案或像素宠物，跟着 AI 代理、计时、音乐变样子。入口：设置 → 插件 → 中心图案（内置插件 `center-pattern`，**默认关**）。

### 设置项

存在 `plugins-v3/plugins.yml` 里 `center-pattern` 的 `config`；和默认相同的不写。不同步（插件名单只收带 `@` 包名的插件）。

| 键 | 默认 | 取值 |
|---|---|---|
| `pattern` | `eyes` | `eyes` / `bird` / `orb` / `cat` / `mark` / `pet` |
| `pet` | `xiaoba` | 宠物编号；空字符串 = 没选，显示眼睛 |
| `size` | 24 | 16–30，取整 |
| `jellyfishNightDoze`（在 `fuyu-settings`） | `false` | 开着时 23 点到 6 点打瞌睡 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 没有事 | 空闲动作 |
| 有事 | 按优先级取一个：代理等你 100 > 在跑 90 > 压缩 85 > 失败 82 > 可能停了 78 > 刚完成 75（留 3 秒）> 计时 60 > 音乐 45 > 插件（最高 40，默认 30）> 睡觉 10 |
| 画宠物时 | 只有五个动作：空闲、忙、等待、失败、完成。压缩、音乐、计时都算忙；可能停了算失败；睡觉算空闲 |
| 宠物读取中 | 中间留空 |
| 找不到或文件坏 | 退回眼睛，不报错；设置里注明找不到 |
| 岛收起 | 显示；左右内容挤到 4 px 内就藏起来，位置仍留着 |
| 窗口看不见 | 动画停 |
| 岛关掉 | 不显示 |

图片规格：PNG 或 WebP，8 列，9 行或 11 行，每格 192:208；宽不超过 3072，文件不超过 4 MB；`pet.json` 不超过 64 KB。

### Windows 和 Mac 的不同

同一套代码。支持表里 Mac 写「未开始」，但代码没有按系统关掉；Mac 真机没核实。

### 必须保住的规则

1. 音乐或计时插件关掉时，对应的「忙」马上清掉（22baa3478）。
2. `pet.json` 和插件 `package.json` 带 UTF-8 BOM 也能读（96fd3fbb8）。
3. 图案是装饰，永远让位给真内容；藏起来不改岛宽，免得来回跳（be1d1c537）。
4. 图案对准岛的中线，不是剩余空间的中间（c8c979205）。
5. 编号和清单里的路径不能指到宠物文件夹外面，只读普通文件（代码与 `pets/tests.rs`，没有对应的修复提交）。
6. 中心图案关着时，左边的水母状态灯照样显示（`agentLightStyle` 为 `mark` 时），两者互不依赖（5077961c9）。

### 数据和对外接口

- 命令：`list_pets`、`get_pet_spritesheet`（`id`；回 data URL）。
- 查找顺序：家目录 `pets/<编号>/` → `~/.codex/pets/<编号>/` → 已启用插件清单里的 `fuyu.mascots`（每个插件最多 8 只，编号 `plugin.<包名>.<编号>`，包名转小写、去掉 `@`、`/` 换成 `.`）。重名时先找到的赢，不分大小写。
- 编号 1–64 个字母、数字、`-_.`，不能以点开头。图片默认名 `spritesheet.webp`、`spritesheet.png`，可用 `spritesheetPath` 指定同文件夹里的别的名字。
- 插件经 `appearance/v1` 送心情；中心位置的插槽是 `island.collapsed-center/v1`。

### 能直接搬的测试

- 纯规则：`tests/unit/island/center-pattern.test.mjs`、`src/desktop/tauri/crates/fuyu-kernel/src/pets/tests.rs`。
- 半绑定（用假的服务对象）：`tests/unit/plugin/pet-mood-sources.test.mjs`。
- 绑在界面上：`tests/regression/island/center-pattern.html`。

### 和文档对不上的

- 设置页文案写宠物包放「应用数据目录的 pets 文件夹」；代码读的是家目录（默认 `~/.fuyu/pets`）。
- `platforms.md` 的 Mac 一栏写「未开始」；代码两个系统都编译、都注册了命令。
- 默认宠物 `xiaoba` 不随程序附带（仓库里没找到它的图片）；没装就显示眼睛。

## 十四、本地接口

**一句话**：给脚本和 AI 工具用的本机 HTTP 接口，外加命令行 `fuyu` 和它的 MCP 服务器。入口：设置 → 本机接口（内置插件 `local-api`，**默认关**）。

### 设置项

开关和权限存在 `plugins-v3/plugins.yml` 的 `local-api`；端口、令牌和一份权限副本写在家目录 `local-api.json`：`{enabled, allowWrite, allowNotify, allowActivities, port, token}`。都不同步。

| 键 | 默认 | 说明 |
|---|---|---|
| 插件开关 | 关 | 关了就停止监听 |
| `allowWrite` | `false` | 改待办、笔记、代理状态 |
| `allowNotify` | `false` | 弹消息 |
| `allowActivities` | `false` | 实时活动；关掉时岛上已有的立即清掉 |
| `toolsOn` / `toolsOff` | 空 | 插件工具：官方插件默认开，别的默认关；只有设置窗口能改 |
| `port`（文件） | 39271 | 被占就换空闲端口并写回 |
| `token`（文件） | 随机 | 64 位十六进制；只在用户点「重新生成」时换。文件不在、读不懂或令牌格式不对时，会生成新的；文件读不懂时，里面的端口和权限也回默认 |
| 剪贴板的 `localApiRead` | `false` | 读历史的单独开关，不在这一页 |
| `fuyu-plugin-notice-mutes` | 空 | 静音的来源；**同步** |
| `fuyu-agent-ask-callers` | 空 | 「总是允许」提问的调用方；不同步 |

### 看得到的行为

| 情形 | 表现 |
|---|---|
| 接口关着 | 设置页只有一张带开关的卡片；端口不监听；命令行提示去哪里打开 |
| 某个功能的插件关着 | 对应路由回 503，写明关了哪个 |
| 弹消息 | 停 1–30 秒，默认 5 秒；不进消息页；免打扰或来源静音时回 200、`shown: false` |
| 实时活动 | 收起的岛占一行，带进度条；带按钮或等待中的弹一条提示；完成后留 10 秒，1 小时没更新也清掉 |
| 提问 | 岛上出一张卡，默认等 300 秒；没人答回 `unanswered`，**不替用户选** |
| 改剪贴板 | 每次都在岛上问，等 120 秒 |
| 岛收起 / 贴边 | 提问自动展开到代理页，答完收回；用户正在打字时每 1 秒再试；`agentAlertQuestion` 关着时不自动展开 |
| 岛关掉 | 弹消息、提问、改剪贴板、等按钮立即回 503；待办、笔记、代理状态、活动的增删查照常 |
| 断网 | 不受影响，只监听 `127.0.0.1` |

### Windows 和 Mac 的不同

| | Windows | Mac |
|---|---|---|
| 命令行位置 | 安装目录 `bin\fuyu.exe`；和主程序一样静态带上 VC 运行库，不要求装 VC++ 运行库 | `Fuyu.app/Contents/MacOS/fuyu-cli` |
| 旧路径副本 | `%APPDATA%\com.tixxin.fuyu\local-api.json` | `~/Library/Application Support/com.tixxin.fuyu/local-api.json` |
| 复制令牌 | 标记为不进剪贴板历史 | 标记为隐藏内容 |

### 必须保住的规则

1. 新令牌先存好再生效；存不进去旧的照用。副本没写成要告诉用户是哪个文件（3b1ac808a）。
2. 令牌好好的时候从不自动更换（3b1ac808a）。
3. 一个活动有几个等待时，点击只给最后来的；被顶替的不再拿点击，只听结束或超时（134b26991、289092ba2）。
4. 没人等时点的按钮要排队，留给下一次等待，最多 8 次（289092ba2）。
5. 没有地方能问用户时马上回 503，不让程序干等 2 分钟（f6ad56965）。
6. 查询参数里的 `+` 当空格，真加号写 `%2B`（d8aa2b135）。
7. 命令行的剩余等待秒数向上取整（d7d0da8d8）。
8. 活动按钮的字要显示全，放不下用省略号；插件名跟界面语言走（b198df05f）。
9. 收起的岛要看得见活动的细进度条（05bbcbd99）。
10. 插件的活动只看「消息」开没开，和本地接口开关无关（e4abca6ae）。
11. 带 `Origin` 头的请求一律 403；`Host` 只认 `127.0.0.1:端口` 和 `localhost:端口`（`routes.rs`）。
12. 不认识的字段回 400，不悄悄忽略（`notify.rs`、`activity_parse.rs`、`ask_store.rs`）。
13. 插件工具名是 `<插件>__<工具>`，最长 64 字；非官方插件在插件名后加 `-` 和编号哈希的 12 位十六进制，不会和官方的重名。一个工具有问题只去掉它自己，参数说明最多 32 层、6000 字（657cded09）。

### 数据和对外接口

请求头 `Authorization: Bearer <令牌>`；请求体最大 64 KB；回 `{ ok, data }` 或 `{ ok: false, error }`。

| 路由 | 需要 |
|---|---|
| `GET /v1/health` | 只要令牌 |
| `GET /v1/todos`（`date` / `source` / `externalId`）、`/v1/todos/days`（`from` / `to`）、`/v1/todos/{id}`、`/v1/note`（`date`） | 待办开着 |
| `POST /v1/todos`、`PATCH` / `DELETE /v1/todos/{id}`、`PUT /v1/note` | 再加 `allowWrite` |
| `PUT` / `DELETE /v1/agent-status/{source}` | `allowWrite`；最多 16 个来源 |
| `GET /v1/clipboard`（`limit` 默认 20，最多 50，每条 4000 字） | 剪贴板的开关 |
| `POST /v1/clipboard/{id}`（`copy` / `pin` / `unpin` / `delete`） | 同上，再加用户当场允许 |
| `POST /v1/notify` | `allowNotify`；每来源每分钟 10 条，最多 16 个来源 |
| `GET /v1/activities`、`PUT` / `DELETE /v1/activities/{id}`、`GET /v1/activities/{id}/wait` | `allowActivities`；最多 16 项（插件每个 8 项），每个来源每分钟 300 次更新，按钮最多 3 个，等待默认 60 秒、最长 300 秒、最多 32 个 |
| `POST /v1/ask` | 代理插件开着；最多排 8 个，最长 600 秒；选项 2–4 个，不给就是 yes / no；手写回答最多 2000 字 |
| `GET /v1/mcp/tools`、`POST /v1/mcp/tools/call`、`/cancel` | 插件宿主在跑；调用最长 120 秒 |

- 除了表里的权限，对应的内置插件关着就回 503：待办和笔记看 `todos`，代理状态、提问看 `agents`，剪贴板看 `clipboard`（改剪贴板还看 `agents`），弹消息和活动看 `messages`。
- 状态码：400、401、403、404、405、409、413、429、500、502（插件工具出错）、503、504（岛 5 秒没答）。
- 命令行：`fuyu mcp`、`fuyu health`、`fuyu activity start|update|end|wait|list`。退出码：1 出错，2 参数不对，3 活动先结束，4 超时。
- 找配置的顺序：`--config` → `FUYU_HOME`（要绝对路径）→ 便携版 `data` → 系统应用数据目录 → `~/.fuyu`；前两个给了就用，后三个取第一个文件存在的。
- MCP 工具：`notify`、`list_todos`、`add_todo`、`update_todo`、`delete_todo`、`append_note`、`read_clipboard`、`change_clipboard`、`ask_user`、`activity`，加上插件的 `<插件>__<工具>`。
- 一键配置写三家：`~/.claude.json`、`~/.codex/config.toml`、`~/.cursor/mcp.json`，只动 `fuyu` 那一条，改前备份成 `<原文件名>.fuyu-backup`；各工具自己改过配置目录的（如 `CLAUDE_CONFIG_DIR`）跟着走。
- Tauri 命令：`answer_local_api_request`、`get_local_api_activities`、`press_local_api_activity`、`get_local_api_asks`、`answer_local_api_ask`、`close_local_api_ask`、`get_local_api_plugin_tools`、`get_local_api_info`、`reset_local_api_token`、`copy_local_api_token`。
- 事件（发给岛）：`local-api-request`、`local-api-activities`、`local-api-asks`。

### 能直接搬的测试

- 纯规则（Rust，`src/desktop/tauri/crates/fuyu-kernel/src/local_api/`）：`tests.rs`、`activity_tests.rs`、`ask_tests.rs`、`plugin_tools_tests.rs`；`src/desktop/tauri/crates/fuyu-kernel/tests/` 的 `headless_local_api.rs`、`local_api_token_copy.rs` 真的起服务。
- 命令行（`src/desktop/tauri/crates/fuyu-cli/src/`）：`activity_tests.rs`、`tools_tests.rs`，以及 `mcp.rs`、`config.rs`、`http.rs`、`api.rs` 里的内联测试，全部不依赖界面。
- JS：`tests/unit/plugin/local-api.test.mjs`、`local-api-activities.test.mjs`、`local-api-plugin-tools.test.mjs`。
- 绑在界面上：`tests/regression/plugin/local-api-activities.html`、`tests/regression/agent/agent-asks.html`。

### 和文档对不上的

- `local-api.md` 说 409 只有「活动属于别的来源」；剪贴板历史关着时读剪贴板也回 409。
- 接口表没列 `POST /v1/mcp/tools/cancel`，只在后面的正文里提到；状态码一段没写 500 和 502。
