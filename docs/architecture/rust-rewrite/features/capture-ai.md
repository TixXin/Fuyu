---
status: accepted
last_reviewed: 2026-12-23
---

# 截图和 AI 怎么拆

> 状态：2026-12-23 已点头。是 [PRD](../prd.md) 的细节。只读代码得出，没有编译，也没有跑过。
>
> 对着 2026-12-23 的 `1493e86c2` 核过。全部插件的总表在 [features.md](../features.md)；能力和组件的完整清单在 [system-capabilities.md](../system-capabilities.md) 和 [view-components.md](../view-components.md)；验收看[行为清单](../capture-ai-media.md)（下面叫「清单」）。

路径简写：

- `T/` = `src/desktop/tauri/src/`
- `K/` = `src/desktop/tauri/crates/fuyu-kernel/src/`
- `P/` = `src/desktop/tauri/crates/fuyu-platform/src/`
- `F/` = `src/desktop/ui/features/`
- `W/` = `src/desktop/ui/windows/`
- `O/` = `plugins/v3/official/`
- `G/` = GPUI 0.3.0 的源码（本机 cargo 缓存里 `gpui-0.3.0/src/`）

行数怎么数的：`git ls-files` 里的 `.rs .ts .tsx .css .mjs`，数换行符。单独的测试文件不算；写在 Rust 文件里面的测试没有去掉。每个文件只归一个插件。

## 1. 一页结论

1. **6 个内置功能和 5 个官方插件，重新分成 13 条**：12 条做成插件，MCP 客户端第一版不带。截图最大，拆成截图、贴图、录屏三个。官方的「选中文字问 AI」和内置的划词是一回事，合成一个。
2. **像素一律不进插件。** 一块 4K 屏的画面 33 MB，两块屏实测 92 MB（`docs/investigations/performance/screenshot-memory-leak.md:7`），一个插件的内存默认只有 64 MB。插件只拿编号、范围、文字和标注清单。
3. **最重的界面活是两个组件**：在屏幕上选 `screen-pick`，图上画标注 `image-annotate`。都没有业务词，录屏、翻译、剪贴板也要用，所以归主程序，M2 就做。现在对应的代码是界面约 3,600 行、Rust 1,033 行。
4. **能搬的 Rust 很多。** 这一块归系统能力的约 14,200 行，其中 11,865 行所在的文件没有出现 Tauri 的类型。
5. **录屏、剪视频、识字、语音识别放进助手进程。** 主程序崩了，录像也能收尾；识字和识音的内存用完就还。
6. **授权那一层不重写**：选中文字、截屏、识字、摆窗口外面的授权、审计、限次和转接，共 10 个文件 1,526 行。
7. **截图插件不依赖别的插件。** 反过来，问 AI、翻译、贴图、录屏、图床、待办、文件中转、AI 会话都往截图的接入点里加按钮。关掉谁，谁的按钮就没了。

## 2. 怎么拆

「量」是插件这边重写的工作量：S 几百行，M 一两千，L 三千到八千。主程序的能力和组件不算在里面。第 2 批在 M3 做，第 3、4 批在 M4 做，第 5 批不做或以后再说。

| 插件 | 来自 | 现有 Rust / JS / 界面 | 其中 Rust 归主程序 | 量 | 批 |
|---|---|---|---|---|---|
| ai-services | 内置 ai-services | 2696 / 503 / 2113 | 只有联网那一层 | L | 2 |
| translation | 内置 translation | 1391 / 3 / 2739 | 754 | M | 2，图上原位翻译第 3 批 |
| screenshot | 内置 screenshot | 6301 / 355 / 8328 | 4133 | L | 2，长截图第 3 批 |
| pins | 截图里的贴图 | 1177 / 0 / 864 | 807 | M | 2，旋转、翻转第 3 批 |
| ecdict | 官方 | 0 / 478 / 0 | 0 | S | 3 |
| ask | 内置 ask，加截图问 AI | 0 / 27 / 2095 | 0 | M | 3 |
| text-actions | 内置 text-actions，加官方 selection-ask | 0 / 400 / 1022 | 0 | M | 3 |
| recorder | 截图里的录屏 | 2717 / 0 / 1083 | 1823 | M | 4 |
| voice-input | 内置 voice-input | 1484 / 3 / 1039 | 706 | M | 4 |
| image-host | 官方 | 0 / 851 / 425 | 0 | S | 4 |
| teleprompter | 官方 | 0 / 916 / 2239 | 0 | M | 4 |
| window-snap | 官方 | 0 / 283 / 0 | 0 | S | 4 |
| mcp-client | ai-services 里的 MCP | 1252 / 599 / 673 | 0 | M | 5 |

- 「归主程序」按整个文件算。截图的 4,133 行是：抓屏、长截图、图片、排字、二维码、快捷键 2,975，选区窗口和 Esc 1,033，写剪贴板和认前台窗口 125。
- 这些目录外面还有 9,764 行（Rust 9,323，JS 441），是抓屏、识字、录音、取选中文字、摆窗口，本来就是系统能力，没算进上表。
- 截图目录里还有 253 行是给待办和笔记存图的（`T/screenshot/kept.rs`），界面里只有待办在用。这段归待办插件，用 `image` 做，没算进上表。
- 服务的契约放 `sdk/contracts/ai/` 和 `sdk/contracts/capture/`，插件之间只认契约，不互相引用。

合并和拆分的理由：

| 旧的 | 新的 | 为什么 |
|---|---|---|
| 截图 | 截图、贴图、录屏 | 三样各用各的；录屏出问题不该连累截图。默认三个一起装，不要的能单独卸 |
| 官方 selection-ask 和内置 text-actions | text-actions | 同一件事做了两遍 |
| 截图里的「问 AI」 | ask | 都是聊天 |
| 截图里的「翻译」 | translation | 翻译的事归翻译，截图不用依赖它 |
| ai-services 里的 MCP | mcp-client | 没有共用代码，也没找到谁在用 |
| 网络代理的设置 | `net` 和设置窗口 | 所有插件联网都要走代理 |

## 3. 主程序要新做的能力

### 系统能力

每个能力的方法、现有行数和两个系统的接口，见 [system-capabilities.md](../system-capabilities.md)。那边的行数去掉了文件里的测试，所以比这份小。下表只写截图和 AI 要它们会什么。

| 能力 | 要会什么 | 现在的代码 | 谁用 |
|---|---|---|---|
| `screen` 抓屏 | 抓每块屏、一块区域、一个窗口；HDR 不过曝；报出窗口和控件的边框 | `T/screenshot/capture.rs`、`T/screenshot/hdr.rs`、`T/screenshot/targets.rs` | 选区、截图、翻译 |
| `screen` 边滚边拼 | 给区域和方向，自己滚、自己拼，报进度和小预览，最后给图片编号 | `T/screenshot/long.rs`、`K/screenshot/stitch.rs` | 截图 |
| `screen` 录屏 | 给区域、帧数、声音来源；暂停、停止；出事自己收尾 | `K/recording/`、`P/win32/video_writer.rs`、`P/macos/screen_stream.rs` | 录屏 |
| `video` | 剪头尾、转 GIF、取某一刻的一帧、读时长 | `P/win32/video_trim.rs`、`K/recording/gif.rs` | 录屏 |
| `audio` | 录麦克风和系统声音，换设备自动接上，混音；录音留在主程序，只给编号 | `K/recording/mixer.rs`、`K/voice_input/capture.rs` | 录屏、语音 |
| `image` | 按编号裁剪、缩放、旋转、圆角、边距、阴影、编码、缩略图 | `K/screenshot/picture.rs`、`K/screenshot/beautify.rs` | 几乎都用 |
| `ocr` | 给编号加范围，还字、位置、排好的段落；读二维码 | `T/win32/ocr_worker.rs`、`P/macos/ocr_worker.rs`、`T/screenshot/ocr_layout.rs` | 截图、翻译、剪贴板、待办 |
| `speech` | 一次调用从录到出字：`audio` 在主程序里录，助手进程只管识别；也能给现成的录音编号；能先加载好等着 | `K/voice_input/engine.rs`、`src/desktop/tauri/crates/sherpa-runtime/src/lib.rs` | 语音 |
| `selection` | 读前台程序里选中的字，再把剪贴板放回去 | `T/translation/selection.rs` | 划词、翻译 |
| `windows` | 列窗口和屏幕，摆位置 | `T/win32/managed_windows.rs`、`T/macos/managed_windows.rs` | 分屏、截图 |
| `hotkey` | 登记、报占用；认小键盘数字和单按 PrintScreen；选区开着时临时占住 Esc | 11 份，见下 | 都用 |
| `net` | 按行往回给；分开设连接、静默、总时限；取消就断开；请求体能由文字、图片编号、文件拼成；几个来源抢着下大文件 | `K/translation/request.rs`、`K/voice_input/download.rs` | AI、语音、图床 |
| `crypto` | 按文件算 SHA-256 | 没有公共的一层 | 图床 |
| `db` | 只读打开插件包里自带的 SQLite | 没有公共的一层 | 词典 |
| `archive` | 解 tar.bz2，只取名单里的文件 | `K/voice_input/model.rs:85` | 语音 |
| `dialog` | 选截图保存到哪个文件夹 | `F/screenshot/api.ts:286` | 截图 |

快捷键现在写了 11 份：审批、日历、剪贴板、展开岛、岛的层级、插件、截图、计时、待办、翻译、语音，在 `T/` 下 21 个文件里调用 `hotkey::register` 或 `hotkeys::register`。新版只有一份。

还有一件归插件内核：**命令能写明「按下后先取选中文字」和「先让岛拿到焦点」**，先后由主程序保证，理由见 [text-actions](#text-actions划词)。

### 界面组件

| 组件 | 这一块要它做什么 | 为什么非要主程序做 |
|---|---|---|
| `screen-pick` | 定住所有屏幕，拖框、点窗口、认控件、放大镜、量距离、取色、Esc | 指针一动就要跟上，还要读像素 |
| `image-annotate` | 12 种标注工具，改动已画的，撤销，出图 | 同上；导出也要算像素 |
| `image-viewer` | 贴图小窗里的一张图：滚轮缩放、拖动、调透明度 | 一秒几十次，停手后才告诉插件 |
| `video` 的起止两端 | 一排抽出来的画面，加两个把手 | 拖把手要跟手，画面不进插件 |
| `stack` 的自动滚动 | 提词器匀速滚 | 每一帧都要挪一点 |
| `chat` | 快问的一问一答，逐字往后加，跟着滚到底 | 一边写一边排版，不能每次重发整篇 |

选区的覆盖窗口和贴图的小窗由外壳开，见 [shell-framework.md](../shell-framework.md)。

### 每一批之前要先有什么

| 什么时候 | 能力 | 组件 |
|---|---|---|
| M2 | `screen` 抓屏、`image`、`blob`、`hotkey`、`clipboard`、`ocr`（剪贴板靠它给图里的密钥打码） | `screen-pick`、`image-annotate`、`image-viewer` |
| 第 2 批：ai-services、translation、screenshot、pins | 第 1 批做好的 `net`、`secrets`、`selection`、`db`、`fs`、`windows` 的列表、`apps`；再加 `accessibility` 读地址栏、`dialog` 选文件夹 | `grid`；外壳的贴图小窗 |
| 第 3 批：ecdict、ask、text-actions，加长截图、贴图的旋转翻转、图上原位翻译 | 再加 `screen` 边滚边拼、`db` 只读打开包里的库 | `chat`；`image-annotate` 补裁剪、旋转、盖字和自动底色 |
| 第 4 批：recorder、voice-input、image-host、teleprompter、window-snap | 再加助手进程里的录屏、`video`、`audio`、`speech`、`crypto` 按文件算、`archive`、`windows` 的摆放部分 | `video`、`stack` 的自动滚动 |

## 4. 五件要说清的事

### 4.1 选区、标注、贴图、长截图、识字各归哪边

| 东西 | 主程序做 | 插件做 |
|---|---|---|
| 选区 | 整个过程：定住画面、拖框、点窗口、认控件、放大镜、量距离、取色、Esc | 开始前给配置，结束收结果 |
| 标注 | 画、选中、改、撤销、合成 | 说要哪些工具和按钮；能加能删标注（打码、盖译文） |
| 贴图 | 图片小窗：置顶、拖、缩放、透明、穿透 | 记贴了哪些、最多 20 张、菜单、重启放回 |
| 长截图 | 整个循环：滚、抓、拼、判断到底 | 画控制条，收进度，收最后的图片编号 |
| 识字 | 认字、排段落、读二维码 | 拿到字以后干什么；打码的规则 |

- 插件开始前说清楚：拖框还是点窗口、要不要认控件、松手就完成还是出工具条、工具条放哪些按钮、上次的区域。
- 收回来的只有几百字节：图片编号、哪块屏、范围、点中的窗口、标注清单、按了哪个按钮。
- 放大镜、量距离、取色都要读像素（`F/screenshot/picture.ts:10`、`F/screenshot/measure.ts:15`），所以跟着选区走。原位翻译要采原文边上的底色（`F/screenshot/translateInPlace.ts:74`），改成在标注里写「底色自动」，由主程序去取。
- **Esc 不等插件。** 有没有没保存的标注，组件自己知道。清单「一、截图」里「取消和按键」的规则 1 到 8 全由主程序保证。
- 别的插件的按钮（问 AI、翻译、贴住、录这块、图床）出现在工具条上，点了才去叫那个插件。它慢了，只是那个按钮在转圈，选区照样能动、能关。
- 长截图每 45 毫秒抓一次（`T/screenshot/long.rs:17`）。1200×800 的一块，一帧 3.8 MB，一秒约 85 MB，还要逐行算哈希来比对（`K/screenshot/stitch.rs:28`）。所以整个循环都在主程序里。
- 长图最高 20,000 像素（`T/screenshot/long.rs:25`），GPUI 在 Mac 上一张图最大 16,384（`gpui_platform_apple-0.3.0` 的 `metal_atlas.rs:21`）。显示时要切块或缩小，存文件不受影响。
- **速度**：目标是从按下快捷键到选区出现 100 毫秒以内。红线是旧版现在的水平：第一次 283 毫秒，之后 100 毫秒，比这慢就不算过（[PRD「目标」](../prd.md#目标)）。这是 Windows 上的中位数（`docs/investigations/performance/screenshot-latency.md`），其中抓屏只占约 35 毫秒；「之后」指 3 分钟内再截，那时窗口还藏着没销毁。

### 4.2 图上画标注能做成通用组件

- 现在已经有三处共用同一套代码：选区窗口、贴图、剪贴板图片编辑（`W/clipboard/useImageEditor.ts:5-6`）。
- 12 种工具（`F/screenshot/annotations.ts:5`）加一种「盖字」，都是形状、颜色、粗细，没有业务词。
- 插件给：图片编号、开放哪些工具、默认样式、额外按钮、要不要裁剪和旋转。插件收：标注清单，和合成后的新图片编号。
- **难点一是导出。** GPUI 只在测试版里有「把画面存成图」的方法，默认实现还直接报错（`G/platform.rs:1551-1553`）。所以合成要自己用 CPU 画，代码放 `app/kit`。屏幕上的预览也用同一份代码画，免得看到的和导出的不一样；每次只重画变了的那一小块。
- **难点二是马赛克、模糊、放大镜。** GPUI 不能把一块画面弄糊，这三样也要自己算成小图再贴上去。
- 打码的规则留在插件里。原来的规则用了「前后不能是数字」这种写法（`F/screenshot/redact.ts:12-15`），Rust 常用的 `regex` 库不支持，要换 `fancy-regex`，或者匹配完自己看前后一个字。

### 4.3 本机语音识别放在哪、怎么下载

- **识别放助手进程。** 现在引擎在主进程里，闲 120 秒只卸模型，动态库一直留着（`K/voice_input/engine.rs:14`、`K/voice_input/engine.rs:29`）。放进助手进程，闲 2 分钟整个退掉，内存全还；识别库崩了也不连累主程序。
- **录音在主程序里，识别在助手进程里。** 插件只调一次 `speech` 的「直接听写」。主程序用 `audio` 录成一个编号，说完再交给助手进程。插件只收「正在听」「识别中」和识别出的字。一次最多 120 秒（`K/voice_input/session.rs:20`），48 kHz 单声道约 23 MB，不进插件。
- 录音不放进助手进程，有三个原因：
  1. 按下就能录，不用等助手进程起来。
  2. 现在用的是整段识别（`src/desktop/tauri/crates/sherpa-runtime/src/lib.rs:74`），说完才开始算，录音放在一起也不会更快。
  3. Mac 上助手进程用麦克风，授权算在谁头上还没核实。现在就是主程序在录（`K/voice_input/capture_macos.rs`），照旧最稳。
- 开始录音就同时叫 `speech` 加载模型。实测加载要 1 到 3 秒，识别 0.1 到 1 秒（`docs/tasks/0-archive/C/C80.md`）；现在是说完才加载，白等一次。
- **识别库归主程序管**：地址、校验值，版本锁死 2.0.1（`src/desktop/tauri/crates/sherpa-runtime/src/lib.rs:17`）。调用它的数据结构是照那一版写死的，换版本必须跟主程序一起更新。
- **模型归插件管**：地址、大小（163,002,883 字节）、校验值写在插件里（`K/voice_input/packs.rs:25-31`），以后换模型只更新插件。
- 下载用 `net` 的下大文件：几个来源抢着下、能取消、报进度、大过说好的两倍就停、下完核对 SHA-256（现有 `K/voice_input/download.rs`）。解压用 `archive`，只取名单里的文件。
- Mac 要留着「能加载别人签名的库」这一项签名设置（`src/desktop/tauri/Entitlements.plist:7`），不然识别库加载不了。
- 识别库是 C++ 写的，能不能留见 [PRD「你定的」](../prd.md#你定的)。

### 4.4 AI 的流式回答和取消

一次提问的路线：界面交给 `ask` 插件，它转给 `ai-services` 插件，再由主程序的 `net` 发给 AI 服务。

- **往回走**：`net` 切好一行行给 `ai-services`；它拆出文字，一段段给 `ask`；`ask` 只把新增的字交给 `chat`。后台变化每秒最多重画 10 次（[插件方案](../../plugins/v4-rust-plugins.md)），字来得再快也不会多画。跨一次进程约 80 微秒，多转一手没有感觉。
- **取消**：用户点停、收起岛、关掉插件，都变成「这次调用不要了」，由平台沿路传下去，`net` 收到就断开连接。旧版要自己给请求编号，还要应付「停」比「开始」先到，最多记 32 个（`K/translation/stops.rs:10`）。新契约自带取消，这段不用再写。
- **断在半路**：没收到结束标记就算没答完（`K/translation/stream.rs:16-34`）。这是纯文字处理，原样搬进 `ai-services`。
- **时限**做成 `net` 的参数：连接 10 秒；静默 30 秒，本机模型 120 秒；整次 120 秒，对话 300 秒（`K/translation/request.rs:122-132`）。
- **带图提问**：一次最多 4 张，每张编码后最多 8 MB（`K/translation/ask.rs:15-16`），一共 32 MB，解析时再多一两份就碰到 64 MB 上限。所以请求体分段写：文字、图片编号、文字；主程序发的时候再编码拼进去。
- **密钥**由 `ai-services` 直接读 `secrets`，旧条目在 `com.tixxin.fuyu.translation` 下。「自定义地址变了，就不把旧密钥发过去」留在它里面（`K/translation/request.rs:37-51`）。

### 4.5 图床怎么算 S3 签名

- 签名要算的只有几百字节：一次 SHA-256，五次 HMAC（`O/image-host/src/s3.ts:54-59`）。在插件里用纯 Rust 的库算就行，估计不到 1 毫秒，没测。
- 密钥由插件自己读，不用主程序代签。钥匙串里的旧名字是 `com.tixxin.fuyu.plugin.` 加插件名（`K/plugin_kernel/secrets.rs:12`），搬家时照这个名字找。
- **要改的是图。** 现在整张图读进插件再发（`O/image-host/src/host.ts:164`）。改成 `crypto` 按文件算 SHA-256，`net` 上传时请求体直接指向文件，图不进插件。

## 5. 每个插件的依据和难点

### ai-services：AI 服务

- 依据：六家服务加一个自定义地址，只有 DeepSeek 自带默认模型（`K/translation/provider.rs:11`）；找本机模型时问 11434 和 1234 两个端口，各等 900 毫秒（`K/translation/local_models.rs:9-21`）；翻译、问答、看图可以各选一家。
- 除了联网和钥匙串，全是文字处理，放进沙箱没有难处。先做它：翻译、快问、划词、词典都等它。
- 接入点 `translator.engines/v1` 要留，词典靠它。
- 「自动判断译成哪种语言」现在 JS 写了一份（`src/desktop/ui/utils/translationDirection.mjs`，192 行），Rust 又写了一份（`K/translation/translate.rs:35`），合成一份。

### translation：快捷翻译

- 依据：独立窗口闲 3 分钟销毁（`T/translation/background.rs:19`）；剪贴板里是图，就先认字再翻（`T/translation/mod.rs:230-261`）。
- 第 2 批做打字翻译、选中文字翻译、选一块屏幕来翻译。选屏幕用 M2 做好的 `screen-pick`。
- **图上原位翻译第 3 批做**，截图工具条上的「翻译」按钮也是。截图第 2 批就有，但 `image-annotate` 的盖字和自动底色要到第 3 批才补上。
- 选中文字翻出来的那一行，放岛下浮条，停 8 秒，点开带着它进翻译页或窗口（清单「六、翻译」的「划词」）。
- 「选一块来翻译」的快捷键 Ctrl+Shift+4 从截图搬过来，由它自己叫起选区。
- 剪贴板标了「私密」就不自动读，这条要留（`T/translation/mod.rs:219-228`）。
- 难点是取选中文字，见 [text-actions](#text-actions划词)。

### ecdict：离线词典

- 依据：1,047,503 字节的词表整份读进内存再解析（`O/ecdict/src/dictionary.ts:234-238`），用中文查时再建一份反查表（`O/ecdict/src/dictionary.ts:203`）。
- 改成随包带的 SQLite，英文和中文都建好索引，查一个词只读几行。
- 变形词还原（`O/ecdict/src/lemmatize.ts`，165 行）照搬。它只登记引擎、没有界面，适合拿来先验接入点。

### ask：快问

- 依据：最多排队 5 条，问题 12,000 字，历史带 38 条或 16,000 字（`F/ask/conversation.ts:3-6`）。
- 截图问 AI（750 行）并进来，它也是聊天，只多一张图。它往选区工具条加一个「问 AI」按钮；图长边缩到 1600 像素、存成 JPEG（`F/screenshot/ask.ts:6`、`F/screenshot/askImage.ts:6`），由 `image` 按编号做。
- 第一次把图发给云端服务前先问一句，要留（`F/screenshot/ask.ts:59`）。这是告诉用户图要离开这台电脑，不是给插件授权。
- 语音提问改用语音插件的 `dictation/v1`，不再直接碰录音。语音排在第 4 批，在那之前没有麦克风按钮。

### text-actions：划词

- 三样本来是一回事：内置划词条（Alt+Shift+S）、官方「选中文字问 AI」（Ctrl+Alt+D）、取选中文字的服务。都是取到字、挑一个动作、看结果。
- 官方那个并进来，加一项设置「按下后直接做哪个动作」，Ctrl+Alt+D 留作直接解释。接着追问交给快问。旧 id `@fuyu/selection-ask` 留作别名。
- **难点是先后**：先取到字，再让岛拿焦点（`T/plugin_kernel/keybindings.rs:113-129`），反了复制键就发给了岛。所以写进命令的声明，由主程序保证。
- 取字整套留在主程序：每 40 毫秒看一次剪贴板，最多等 450 毫秒，1.75 秒内晚到的复制也管，最后原样放回（`T/translation/selection.rs:25-36`）。它有 49 条测试（`T/translation/selection_tests.rs`），一起搬。
- 别的插件加动作，走公用的接入点 `text.action/v1`，剪贴板历史也读它。旧版借剪贴板的登记处（`F/text-actions/host/index.mjs:46`），剪贴板插件一关，这些动作就没了。
- 插件收到的是五种结果之一：有字、没选中、对方是管理员窗口、原来的剪贴板存不全所以没取、上一次还没完（`T/translation/selection.rs:83-89`）。密码框不读（`P/win32/uia_selection.rs:23`）。

### screenshot：截图

- **第 2 批做**：框选、标注、复制保存、识字、历史，清单「一、截图」里的打码、美化、卡片、延时也在内。**第 3 批补**：长截图、图上原位翻译。裁剪和旋转也是第 3 批，用的是贴图和剪贴板改图，旧版的选区里没有这两样。
- 别家的按钮跟着各自的批次来：贴图、待办、文件中转、AI 会话是第 2 批，问 AI 第 3 批，录屏和图床第 4 批。
- 依据：抓屏分三条路，普通、独占全屏的游戏、HDR（`T/screenshot/capture.rs:97-109`）；认控件最多 8 个窗口、每个 4,000 个、2.5 秒（`T/screenshot/targets.rs:11-13`）；选完能做七种事（`T/screenshot/mod.rs:256-264`）。
- 留给插件的约 7,250 行：配置、文件名、保存位置、历史、卡片、打码规则、美化、长截图控制条。
- 归 `screen-pick` 和 `image-annotate` 的界面约 3,600 行：`W/screenshot/` 里选区、工具条、标注、量距离的 26 个文件，加 `F/screenshot/` 里 10 个放大镜、选区和标注规则的文件。
- 历史最多 100 张（`T/screenshot/output.rs:20`）。图存文件；缩略图由 `image` 按路径缓存；认出的字存插件自己的 SQLite，搜的时候不用逐个读文件。
- 「放进暂存」「发给 Agent」现在写死在截图里（`F/screenshot/useScreenshotNotice.ts:12-13`），改成文件中转和 AI 会话两个插件自己来加按钮。「建成待办」同理。
- 接入点 `screenshot.actions/v1` 多一个能放的地方：选区工具条。旧版只有卡片和历史两处。
- 截的是哪个程序、标题和网址，现在最多等 600 毫秒（`T/screenshot/source.rs:15`）。程序名和标题问 `windows`、`apps`，浏览器的网址用 `accessibility` 读地址栏。
- 从历史和卡片往外拖文件：GPUI 0.3.0 在 Mac 上有，Windows 上没有，用现有的系统代码补（`P/win32/ole.rs:95`）。

### pins：贴图

- 依据：最多 20 张，缩放 0.1 到 8 倍，收起后 56 像素见方（`T/screenshot/pin.rs:26-34`）；停手 800 毫秒后存盘（`T/screenshot/pin_store.rs:20`）。
- **难点是内存**：现在每张同时留着原始画面和 PNG（`T/screenshot/pin.rs:36-47`），20 张 4K 光原始画面就有约 660 MB。改成只留文件，显示多大就解多大，收起来的不留。
- GPUI 多开一个 380×560 的窗口平均约 4 MB（`docs/investigations/performance/gpui-spike.md:46`），窗口本身不再是负担。
- 第 2 批做贴住、缩放、拖动、调透明、穿透、收起、标注、识字、美化、重启放回；旋转、翻转、原位翻译第 3 批补。
- 旋转、翻转、加边距走 `image`；画标注走 `image-annotate`。

### recorder：录屏

- 依据：4K 60 帧一秒约 2 GB，画面全程留在显卡里；声音 10 毫秒一拍（`K/recording/session.rs:27`）；GIF 15 帧、最宽 960（`K/recording/gif.rs:13-14`）。
- 助手进程自己管这几件事：磁盘不到 200 MB、屏幕拔了、电脑睡眠、麦克风没了。插件停掉、崩了、被更新，录像都照常收尾。
- 主程序退出时最多等 10 秒，让视频写完（`T/recording/control.rs:21`），这条要留。
- **Windows 上没有现成的放视频元件**：GPUI 的 `surface` 只有 Mac 和 iOS（`G/elements/surface.rs:11-17`）。剪头尾先看一排抽出来的画面，播放交给系统播放器。
- Mac 剪辑现在要用户自己装 ffmpeg（`K/recording/trim_macos.rs:10-22`），改用系统自带的接口重写。
- Mac 现在按自己的进程号排除浮屿的窗口（`P/macos/screen_stream.rs:141`），声音那一项只认当前进程（`P/macos/screen_stream.rs:163`）。搬进助手进程后，窗口要改成传主程序的进程号，声音要另想办法。

### voice-input：语音输入

- 难点见 [4.3](#43-本机语音识别放在哪怎么下载)。插件留下快捷键、识别出来还没存的那段字、存待办或笔记、模型的下载和删除、设置。
- 没存的那段字有几条规则（保存时锁住、保存失败还留着、旧的不动新的），都是记状态，适合放插件。`K/voice_input/tests.rs` 里有 27 条测试，除了要真麦克风的那条，都能对着搬。
- 对外给 `dictation/v1`：开始、停、取消、出字。每次录音有编号，谁开的谁取消。旧版只认得语音输入和快问两家，别的插件用不了。

### image-host：截图图床

- 难点见 [4.5](#45-图床怎么算-s3-签名)。插件里是签名、地址、错误码、设置页，纯文字处理。
- 按钮靠 `screenshot.actions/v1` 加到截图卡片和历史上，所以排在截图后面。
- 上传最多等 45 秒（`O/image-host/src/upload.ts:56`），做成 `net` 的参数。

### teleprompter：提词器

- **难点是滚动**：现在每一帧都由网页算一次位置，每 800 毫秒报一次进度（`O/teleprompter/src/prompterView.tsx:117-143`）。改用 `stack` 的自动滚动，插件只给文字、速度和起点。
- 鼠标移上去暂停、循环、阅读线，要做成自动滚动的选项，由组件自己判断，不来问插件。倒数用 `time-text`。
- 左右镜像第一版没有，见第 6 节。

### window-snap：窗口分屏

- 12 个命令：10 种位置，加搬到下一块、上一块屏幕（`O/window-snap/package.json`）。
- 摆放的算法现在有两份，插件里一份，内核里一份（`K/plugin_kernel/windows_manage_layout.rs`，343 行）。系统能力只留「列出来」和「摆到这里」，算法只在插件里。
- 窗口看不见的边、最大化要先还原，都由主程序处理（`T/win32/managed_windows.rs:208-227`）。

### mcp-client：MCP 客户端

- 第一版不带，见 [PRD「不带过去的功能」](../prd.md#不带过去的功能)。现有 2,524 行，但仓库里的内置功能和官方插件**没有一个在用它**。
- 12-23 的市场索引里也没有插件用它。用户自己写的「动作」文件理论上能调到它，有没有人这么用，查不到。
- 它和 AI 服务没有共用代码，以后想做随时能单独做。
- 要做的话，`process` 要能长期开着一个程序、按行收发，一行最多 16 MB（`F/ai-services/host/mcp/stdio.mjs:9`），太大的存成文件只给编号；Windows 上要认得 `npx` 这类 `.cmd`。

## 6. 不带过去的旧行为

| 旧行为 | 出处 | 为什么不要 |
|---|---|---|
| 选区窗口用完藏 3 分钟等下次 | `T/screenshot/capture.rs:13` | 网页窗口新建太慢才这么做，藏着多占 80–120 MB。原生窗口用完就关；要是过不了 4.1 的红线再说 |
| 画面按 8 MB 一块块传给页面，或走共享内存 | `T/screenshot/session.rs:508` | 没有网页了 |
| 每 8 毫秒查一次 Esc | `T/screenshot/early_escape.rs:12` | 改成选区开着时用 `hotkey` 占住 Esc。「Esc 一定能关」这条规则不变 |
| 缩略图存成文本文件，认出的字每张图一个文件 | `K/screenshot/history.rs:23-24`、`K/screenshot/history_text.rs:21` | 换成图片缓存和 SQLite，旧文件搬家时读一次 |
| 岛和翻译窗口交接译文靠 5 秒、60 秒两个时间窗 | `src/desktop/ui/lib/translation-handoff/storage.ts:2-3` | 改成带着文字直接打开 |
| 贴图和剪贴板里的原位翻译只能用内置服务 | `docs/features/translation.md:27` | 那两个窗口连不上插件才这样。新版都走 `translator/v1` |
| Windows 剪视频时码率固定按 1080p、30 帧算 | `K/recording/trim.rs:18` | 4K 30 帧的录像剪完，按公式从约 25 Mbps 降到约 6 Mbps。改成按原片算 |
| 没动头尾也另存一整份 | `K/recording/delivery.rs:196-198` | 白占一份空间，直接用原文件 |
| 岛关着时没有录屏的停止按钮，也没有截图和语音的提示 | 清单「一、截图」「三、录屏」「八、语音输入」里「岛关掉」那几行 | 提示由主程序决定放哪，岛关着就改发系统通知 |
| 提词器的左右镜像 | `O/teleprompter/src/prompterView.tsx:212` | GPUI 0.3.0 的变换只有 SVG 能用（`G/elements/svg.rs:69`），翻不了字 |
| 选中文字、截屏等能力的授权、审计、限次 | 第 1 节第 6 条 | 新版没有权限 |

有三样看着像权限，其实是替用户着想，**要留**：密码框不读；标了私密的剪贴板不自动读；第一次把图发给云端前先问。

## 7. 验收时清单要改的地方

**和「没有权限」冲突的**，划掉或改写：

| 清单里的 | 新版 |
|---|---|
| `capture/v1` 要用户授权，受限插件一律拒绝，10 秒内最多 10 次，有记录，锁屏时拒绝（「一、截图」的「给插件的服务」） | 划掉 |
| `ocr/v1` 要 `ocr:read` 权限，受限插件只能传图片数据，每 10 秒最多 20 次（同上） | 划掉。图片大小的上限留着，防的是撑爆内存 |
| MCP 要插件声明、用户逐台授权、服务器启用三样齐了才能用，只有设置窗口能改（「七、快问和 AI 服务」） | 跟着 MCP 客户端一起不带 |
| 插件不能指定密钥发往哪里（`490798884`） | 改写：`ai/v1`、`translator/v1` 照旧不收地址；但插件写明全名就能读到别人的密钥，这条不再是防线 |
| 代理给出假 IP 时，插件已声明的主机照常能连（`6f811aa76`） | 改写：不用声明主机，都能连 |

**清单写完以后代码又改过的**，以代码为准：

- 「一、截图」说同一次运行里再打开截图，不恢复贴图。`b8e1f2241` 之后会恢复。
- 「三、录屏」说 Mac 空间不足不会提前停。`1b9bb9c7b` 之后会停；屏幕没了仍只有 Windows 会停。
- 「三、录屏」说 Mac 录制自己中断时不收尾。现在两个系统共用同一段收尾（`T/recording/control.rs:135`）。

**没有行为清单的**：图床、提词器、分屏。五份清单都没写到它们，开工前先照旧插件的 README 和代码各补一份。

## 8. 没核实的

- GPUI 在几块缩放不同的屏幕上同时开整屏覆盖窗口，会不会闪、按键焦点对不对。这是 `screen-pick` 最大的未知，[M0 要试](../m0-spikes.md)。
- 新版从按下快捷键到选区出现要多久。插件刚被放掉时，还要先起它。
- CPU 画的文字和屏幕上的一不一样，尤其是中文字体。M0 要试。
- Windows 版 GPUI 一张图最大多少。本机只有 Mac 的源码。
- Mac 上助手进程录屏，系统把屏幕录制和麦克风的授权算在谁头上。要是不算主程序的，就由主程序录，再传给助手进程。
- 新程序签名不同，读旧版存的钥匙串条目会不会弹框。M0 要试。
- 真实插件编成 `.wasm` 有多大，放掉以后再起来要几毫秒。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| AI 服务<br>`ai-services` | 2 | capture-ai-media.md「七、快问和 AI 服务」里 AI 服务那几条，翻译提示词和自动判方向见「六、翻译」 | `net`、`secrets`、`image` | `ai/v1`、`translator/v1`、`translator.engines/v1` | — | `settings` | `form`、`select`、`input`、`toggle`、`button` |
| 快捷翻译<br>`translation` | 2 | capture-ai-media.md「六、翻译」；图上原位翻译第 3 批验收 | `selection`、`clipboard`、`screen`、`ocr`、`hotkey`、`timer` | `translation/v1` | `translator/v1`、`screenshot.actions/v1` | `island.page`、`island.header`、`island.line`、`banner`、`widget`、`window`、`settings`、`command` | `textarea`、`select`、`button`、`text`、`form`、`screen-pick`、`image-annotate` |
| 截图<br>`screenshot` | 2 | capture-ai-media.md「一、截图」「四、识字（OCR）」；「五、长截图」和图上原位翻译第 3 批验收 | `screen`、`image`、`blob`、`ocr`、`clipboard`、`windows`、`apps`、`accessibility`、`hotkey`、`fs`、`dialog`、`db`、`timer`、`os-permission` | `screenshot/v1`、`screenshot.actions/v1` | — | `island.page`、`island.header`、`banner`、`widget`、`settings`、`command` | `screen-pick`、`image-annotate`、`image`、`grid`、`input`、`form`、`button`、`popover`、`progress`、`toast`、`time-text` |
| 贴图<br>`pins` | 2 | capture-ai-media.md「二、贴图」；旋转、翻转和原位翻译第 3 批验收 | `image`、`blob`、`ocr`、`clipboard`、`hotkey`、`fs` | `pins/v1` | `screenshot.actions/v1` | `window`、`settings`、`command` | `image-viewer`、`image-annotate`、`context-menu`、`toast`、`form` |
| 离线词典<br>`ecdict` | 3 | capture-ai-media.md「七、快问和 AI 服务」里 ecdict 那两条规则 | `db` | — | `translator.engines/v1` | — | — |
| 快问<br>`ask` | 3 | capture-ai-media.md「七、快问和 AI 服务」里快问那几条；截图问 AI 见「一、截图」 | `image`、`ocr`、`clipboard`、`hotkey` | `ask/v1` | `ai/v1`、`dictation/v1`、`todos/v1`、`notes/v1`、`screenshot.actions/v1` | `island.page`、`settings`、`command` | `chat`、`markdown`、`textarea`、`button`、`list`、`image`、`form` |
| 划词<br>`text-actions` | 3 | capture-ai-media.md「七、快问和 AI 服务」里 text-actions 和 selection-ask 那几条 | `selection`、`clipboard`、`hotkey` | `text-actions/v1`、`text.action/v1` | `translator/v1`、`ai/v1`、`ask/v1`、`todos/v1`、`search/v1` | `island.page`、`settings`、`command` | `button`、`markdown`、`text`、`form` |
| 录屏<br>`recorder` | 4 | capture-ai-media.md「三、录屏」 | `screen`、`audio`、`video`、`clipboard`、`hotkey`、`fs`、`timer`、`shell-integration`、`os-permission` | `recorder/v1` | `screenshot.actions/v1`、`file-shelf/v1` | `trail`、`banner`、`settings`、`command` | `screen-pick`、`video`、`button`、`form`、`time-text` |
| 语音输入<br>`voice-input` | 4 | capture-ai-media.md「八、语音输入」 | `audio`、`speech`、`net`、`archive`、`fs`、`clipboard`、`hotkey`、`os-permission` | `dictation/v1` | `todos/v1`、`notes/v1` | `banner`、`settings`、`command` | `input`、`button`、`progress`、`form`、`time-text`、`waveform` |
| 截图图床<br>`image-host` | 4 | — | `net`、`crypto`、`secrets`、`fs`、`clipboard` | — | `screenshot.actions/v1` | `settings` | `form` |
| 提词器<br>`teleprompter` | 4 | — | `hotkey`、`fs` | — | — | `island.page`、`trail`、`window`、`settings`、`command` | `stack`、`list`、`textarea`、`form`、`button`、`time-text` |
| 窗口分屏<br>`window-snap` | 4 | — | `windows`、`hotkey` | — | — | `command` | — |
