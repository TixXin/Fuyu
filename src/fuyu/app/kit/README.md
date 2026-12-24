# 界面组件

所有界面用的基础件和主题值，只认识 GPUI，不认识插件、核心和 `sdk/view`。把插件的界面描述变成这些组件的是 `app/render`。画法的规矩见 [组件清单](../../../../docs/architecture/rust-rewrite/view-components.md)。

## 怎么用

- 程序启动时调一次 `install(Theme::new(&Spec { … }), cx)`，换外观、皮肤、语言、字号时再调一次。
- 每个窗口最外面包一层 `stage(theme, …)`，Tab 键和字体从这里来。窗口里某一块要用另一套颜色，包 `scope(theme, …)`。
- 颜色、圆角、间距、动效时长只从 `Theme` 拿。别处不写颜色值和毫秒数，`pnpm check` 会查。
- 图标写 lucide 的名字，全部都在 `app/assets/icons/lucide.tsv` 里；不认识的名字画成虚线框。
- 收到的回调都在主线程上，里面不做慢活。

`Button`、`Text` 这类每次重画都新建；`Input`、`Form`、`List` 自己记着光标、草稿、滚动位置，用 `cx.new` 建一次，以后只调 `respec`。

弹出来的东西（下拉、菜单、弹层）不会超出最外面那层 `stage` 的范围，岛比窗口小也一样，所以 `stage` 要正好包住岛。弹层里面还能再开下拉和菜单，点里面那层不会关掉外面那层。

## 组件

| 名字 | 做什么 | 要知道的 |
|---|---|---|
| `stack` | 横排、竖排、折叠段、能整块点、能有悬停提示的卡片 | `narrow(280)`：比 280 窄就从横排变竖排 |
| `text` | 一段文字，可以分成几截，有加粗、标亮、链接 | `lines(3)` 超出就省略，再加 `expands` 才有「展开」 |
| `time_text` | 倒计时、正计时、几点、多久以前 | 自己走字，不用每秒重画外面；停着的用 `Clock::Held` |
| `icon` | 图标、表情、图片、文件类型、色块 | 单独出现、又有意思的，用 `name` 起个名字给读屏 |
| `badge` | 小标签、数字、小点、快捷键 | 数字超过 99 写成 99+ |
| `empty` | 没内容、没搜到、加载中、出错、没权限 | 标题留空就用现成的话；`rows(3)` 画三行骨架 |
| `button` | 按钮、只有图标的按钮 | `confirm` 要再点一次；连点两下只算一次，除非 `repeats`；`shortcut` 见下 |
| `toggle` | 开关 | 整行能点；`bare` 只画开关本身 |
| `choice` | 几个里选一个或几个 | 选项多于六七个就换 `select` |
| `select` | 下拉选择 | `search(true)` 在里面加搜索框；打字也能跳到对应的项 |
| `slider` | 滑条 | 拖的时候走 `on_move`，松手才走 `on_change`；能滚动的页面里关掉 `wheel`；点过之后方向键能接着调 |
| `input` | 一行输入：文字、数字、时间、密码 | 框里有字时，← → ↑ 不往外传，免得外面当成翻页；空着时照传（`textarea` 一样）。拼音没选完不算输入；失焦、停手或回车才发，由 `send` 定 |
| `form` | 一组设置项，带搜索、改过的标记、恢复默认 | 给了 `default` 才有标记；正在打字的那一格不会被新值盖掉；拖滑条时每一步另发 `FormMoved`；打了还没交的字另发 `FormTyped`（`None` 是已经交了或没写完），要抢在别的动作前先交就用它；快捷键行开始听和听完各发一次 `FormListening`，用的人在这段时间先停掉全局快捷键（或同时用 `hotkey/v1` 的录制，录到了直接 `respec` 新值），占用、冲突的话写在 `trouble` 里 |
| `list` | 长列表，能分组、展开、单选；`set_ways` 打开多选、拖动排序、数字键、右键菜单、改名、按住空格看、往外拖文件 | 只画看得见的；缺行时发 `ListEvent::Need(范围)`，用 `put_rows` 交回来。选了哪些、挪到哪由 `ListDone` 报。鼠标停在上面时不换行的位置，最多压 10 秒，用户刚点过就不压；移开以后滑过去。焦点在搜索框里时，用 `steer` 把方向键和回车转给它（在外层 `capture_key_down` 里转，框里有字时它自己会拦方向键）。组头的数默认是 `count`，`set_badges` 可以按组换成别的字，空字符串不画。`sorts` 只在组里挪，再加 `crosses` 才能挪到别的组（拖到收起的组头上就放进那组最后）；`takes` 接拖进来的文件，由 `ListDone::Files` 报 |
| `grid` | 一格一格的长列表：图片格子（`Look::Picture`）或图标、按键（`Look::Tile`） | 格子用 `list` 的 `Row`，事件也是同一套 `ListEvent`、`ListDone`，`set_ways` 的开关一样，只是没有改名和展开。`Columns::Least(140)` 按宽度算几列，每列至少 140；`Columns::Count` 定死几列。方向键上下左右走，上下走时记住在第几列 |
| `table` | 表格：表头不动、点表头排序、拖表头的边改列宽、放不下就横着滚 | 行整份给，只画看得见的。格子用 `Cell::words`、`Cell::number`（显示的字和排序用的数分开）；排序它自己做，换了新数据顺序还在，`Key::None` 的永远排最后。列宽是 `Width::Fixed` 或按比例分剩下的 `Width::Share`，都不小于 `least`；拖过的宽度由 `TableEvent::Width` 报，要记住就存下来再用 `set_widths` 给回来。最底下一行合计用 `total` |
| `timeline` | 时间线：时刻、圆点、内容，能按天分组，有一条「现在」的线 | 顺序它自己排，全天的排在那天最前面；过去的变淡，正在进行的有底色。「现在」那条线自己走，第一次画时滚到它那里，再滚回去用 `show_now` |
| `tabs` | 标签页 | 放不下的收进「…」，选中的那个总看得见 |
| `metric` | 一个大数字，带单位、说明、涨跌 | 放不下时单位和涨跌先换行，再放不下才省略 |
| `progress` | 条、圈、格子 | 不知道多久用 `Amount::Unknown`；按时间走的用 `Amount::Span`，不用一直喂数 |
| `image` | 图片：编号或现成的画面，比例、圆角、铺满还是放全 | 按画多大去要多大的缩略图，同一张只要一次，动图自己走。先用 `serve_pictures` 交进来取图的办法和缓存上限；没人画的图过 20 秒放掉，超了上限马上放 |
| `image_annotate` | 在图上画标注：12 种工具、选中和改动、撤销重做、额外按钮、出图 | `ImageAnnotate::new(Picture, Setup)` 建一次；改动、按钮、完成、离开由 `Annotated` 报，`export` 出图。预览和出图走同一份 CPU 画法。打码的格子不小于框里字高的一半；`Mark::redaction` 给自动打码用。有没保存的标注时 Esc 要按两次 |
| `screen_pick` | 冻住的屏幕上选一块或点一个窗口：拖框、改大小、放大镜、量距离、取色、画标注 | 每块屏一个 `ScreenPick`，共用一个 `PickSession`；完成、按钮、取消、取色从会话发出（`PickEvent`），完成时带着裁好画好的 `Picture`。窗口和控件的框由外面给（`PickWindow`，屏幕像素，最上面的排前）。Esc 是热键时外面调 `PickSession::escape`；做失败了调 `retry` 和 `notice` |
| `context_menu` | 菜单：分组、勾选、危险、停用、快捷键、子页、搜索 | `ContextMenu` 包住一块，管右键、Shift+F10 和里面的快捷键；`MenuButton` 是「更多」按钮；`Menu` 给自己定位置的用 |
| `popover` | 弹层：点开、鼠标停一会儿开、按住才开，挂在旁边或放在正中 | 开关自己管，要从外面管就给 `open`，关掉的时候走 `on_open(false)`。点外面、按 Esc 都会关，焦点回原处；停和按住开的不抢焦点 |
| `toast` | 底下冒出来的一句话，可以带「撤销」 | `cx.new(Toasts::new)` 建一个放在岛里，用 `push` 加；同时最多三条，其余排队；鼠标停在上面不计时；Ctrl+Z 撤最新的一条。结果由 `ToastEvent` 报，`Gone` 之后才真的删 |
| `image_viewer` | 看大图：缩放、拖着看、旋转，上面能盖文字块 | `cx.new` 建一次，撑满给它的地方。先用手边任意大小的缩略图，放大到不够清楚时才要原图（`Wanted.longest` 为空）。滚轮缩放，触控板两指挪；双击在放全和原大之间换；键盘是 + - 0 1 R 和方向键。文字块的位置按原图像素写，字号自己算 |
| `textarea` | 多行输入：跟着字长高，到 `most` 行开始滚 | `send` 同 `input`；`SendWhen::Enter` 时回车就发、Shift+回车换行，别的时候 Ctrl+回车发。`pictures` 是最多收几张图，贴进来、拖进来都行，先用 `keep_pictures` 交进来存图的办法；图没存完时按了发送，存完再发 |
| `code` | 一段代码或命令，带高亮和复制 | `lines(8)` 超出就收起，写明还有几行；展开最多画 1000 行，复制拿到的总是全部。看不见的字符（改变方向的、零宽的）写成 `[U+202E]` 这样，免得藏东西 |
| `diff` | 改了哪些行，加的绿、删的红，带行号 | 给旧和新它自己比（`Diff::new`），或直接给现成的行（`Diff::rows`）；没变的只留前后 3 行；一行里只改了一小段时，那一段颜色更深。只有换行符变了也会写明。一次最多画 400 行 |
| `markdown` | 按 Markdown 排版，能选中复制，代码块有高亮和复制 | 还在写的给 `writing(true)`：前面排好的不再动，只重排最后一段，没写完的加粗、链接先按写完画。不认 HTML，照原样显示；链接只放行 http、https、mailto，点了走 `on_link`；图片走 `serve_pictures`，编号就是图片地址，让不让加载由那边定 |
| `calendar_month` | 月历：一屏 42 天，每天能带小字、休或班、几个圆点；翻月、周数、今天、周一或周日开头 | 日子用 `Day`、`Month`；自己翻月，翻了发 `on_turn`，新的小字晚一点给也行，先画日子。点了邻月的日子是选中加翻月。`compact` 不画小字，放进弹层用；`between` 以外的日子不能选。键盘：方向键、Home、End、PageUp、PageDown（加 Shift 翻一年）、回车 |

## 按钮的快捷键

写了 `shortcut("Ctrl+Enter")` 就会绑上，和点一下完全一样：要确认的照样先问，没到时间、停用、正忙的不理。`Ctrl` 在 Mac 上是 ⌘。

- 按钮不在画面上了，快捷键就没了。
- 按住不放只算一次。
- 在输入框里打字时，不带 Ctrl、Alt 的键和 Ctrl+C 这类编辑键归输入框；拼音没选完时都不触发。
- 同一个窗口里两个按钮写了一样的键，都不触发。所以列表每一行里的按钮别写快捷键。

## 预览程序

在 `src/fuyu/app` 里：

```powershell
pnpm heavy -- cargo run -p app-kit --example gallery -- button
```

开一个窗口，左边选组件，上面换深浅、皮肤、语言、字号和宽度。不写组件名就从第一个开始。

```powershell
pnpm heavy -- cargo run -p app-kit --example gallery -- --shoot <文件夹> button form
```

不开看得见的窗口，把组件的各种状态画成图片，四列分别是：深色中文、浅色英文、纯黑窄栏英文、浅色窄栏中文大字。不写组件名就全画。改了组件先看图，再提交。

```powershell
pnpm heavy -- cargo run -p app-kit --example gallery --release -- --scroll
```

把 1000 行的列表从头滚到尾，报每一帧花了多久。2026-12-24 在 Windows 上：一半在 1.75 毫秒内，95% 在 2.44 毫秒内，最长 8.54 毫秒。

## 加一个组件

在 `src/<名字>/` 放 `mod.rs`（类型和画法）和 `tests.rs`，在 `examples/gallery/pages/<名字>.rs` 写假数据和各种状态，在上面的表里加一行。少一样 `tests/complete.rs` 就报错。
