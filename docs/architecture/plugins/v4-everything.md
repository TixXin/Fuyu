# 浮屿插件能放在哪，Rust 和 Node 怎么接

先看谁管位置。自己画一整条，用窗口。想让用户摆好几份，用组件。想进浮屿已有的界面，选页、按钮或设置项。

| 想做什么 | 选什么 | Rust 插件起点 | Node 插件起点 | 能做到哪 |
|---|---|---|---|---|
| [屏幕底边的 Dock](#dock-和整条侧栏) | `plugin-window/v1`，`small` 加 `edge` | [底边条](../../../src/fuyu/sdk/examples/edge-bar/rust/Cargo.toml#L25-L31) | [把 side 改成 bottom](../../../src/fuyu/sdk/examples/edge-bar/node/package.json#L19-L31) | 两端接通覆盖式贴边。系统不会为它留空 |
| [整条左右侧栏](#dock-和整条侧栏) | 同上，`left` 或 `right`，省略 `length` | [改贴边方向](../../../src/fuyu/sdk/examples/edge-bar/README.md#L7-L16) | [整条右栏](../../../src/fuyu/sdk/examples/edge-bar/node/src/index.ts#L1) | 两端接通。自己管内容，不能接管宿主侧翼 |
| [现有侧翼里的一块](#固定侧翼) | `island.page/v2` 或 `side-dock.action/v2` | [页和命令](../../../src/fuyu/sdk/templates/command/lib.rs.tmpl#L1) | [从计数页开始](../../../src/fuyu/sdk/node/examples/counter/src/index.ts#L1) | 两端接通页和按钮。页放哪由用户选 |
| [桌面或首页摆多份](#桌面和首页摆多份) | `widget/v2` | [按份重画](../../../src/fuyu/sdk/examples/widget-redraw/README.md#L1-L11) | [按份改配置](../../../src/fuyu/sdk/node/examples/widget-instances/src/index.ts#L5-L27) | 两端接通。每份有自己的实例号和配置 |
| [开关、下拉框等设置](#设置项和自画页) | `settings`，可分组 | [设置模板](../../../src/fuyu/sdk/templates/settings/metadata.toml.tmpl#L1) | [读字段](../../../src/fuyu/sdk/node/GUIDE.md#L46) | 两端普通字段接通。复杂控件要分窗口看 |
| [在设置里自画一页](#设置项和自画页) | `settings.page/v2`、`settings_blocks` | [Point::Settings](../../../src/fuyu/sdk/api/src/surface.rs#L38) | [points.Settings](../../../src/fuyu/sdk/node/generated/services.mjs#L1) | 部分支持。没查到完整挂载。要交互可先用普通页 |
| [Windows 任务栏小条](#windows-任务栏) | `plugin-window/v1`，`taskbar` | [选屏清单](../../../src/fuyu/sdk/examples/taskbar-screen/rust/Cargo.toml#L24-L34) | [选屏和显隐](../../../src/fuyu/sdk/examples/taskbar-screen/node/src/index.ts#L10-L43) | 横向任务栏有空才显示。所有屏幕共一处，Mac 不支持 |
| [Mac 菜单栏独立项目](#mac-菜单栏) | `commands[].mac_menu_item` | [计数](../../../src/fuyu/sdk/examples/menu-item/rust/Cargo.toml#L24-L44) | [便签](../../../src/fuyu/sdk/examples/menu-item/node/package.json#L20-L37) | Mac 接通短标题、图标、左键点击和弹窗。Windows 用托盘 |

**选写法**　熟悉 Rust 就把插件编成 Wasm。想用 JavaScript、TypeScript 或已有的纯 JS 依赖就选 Node。两种写法共用节点树和窗口服务。第一次动手可直接看[从新建到卸载](#从新建到卸载)。还可以查[其他位置和系统能力](#其他位置和系统能力)、[跨插件扩展](#跨插件扩展)。

**读表方法**　「接通」表示能从公开入口追到宿主处理。「部分支持」会写出断在哪。「只声明」表示有类型或校验，没找到展示。「缺口」表示没查到对应的作者入口。示例只教写法。下文的「两端」指 Windows 和 Mac。

两种写法都正式支持。清单和市场各版本的 `runtime` 都写小写的 `rust` 或 `node`，省略按 `rust`，其他值会报错。界面叫「Rust 插件」「Node 插件」。主程序管窗口、系统能力和路由。具体功能交给另装的插件。安装包不带官方插件，不设插件权限。操作系统的授权和用户操作条件仍有效。[决定](v4-node-plugins.md#L8-L10) · [清单类型](../../../src/fuyu/sdk/api/src/manifest.rs#L207-L245) · [市场版本](../../../src/fuyu/app/market/src/market/index.rs#L41-L55) · [随包插件入口](../../../src/fuyu/app/fuyu/src/bundled.rs#L73-L75)

## 先接一张能点的页面

Rust 把字段放在 `Cargo.toml` 的 `[package.metadata.fuyu]` 下。Node 把同名字段放在 `package.json` 的 `fuyu` 里。模板里的插件 id、双语名称和简介、图标和分类都要保留或换成自己的。下文只列相关字段。每个 `points[]` 都要填 `kind`、`id`、`title`。每条 `commands[]` 要填 `id`、`title`。标题写 `zh` 和 `en`。[必填项](../../../src/fuyu/sdk/cli/src/manifest.rs#L62-L78) · [字段](../../../src/fuyu/sdk/api/src/manifest.rs#L28-L93) · [接入点和实例](../../../src/fuyu/sdk/api/src/surface.rs#L24-L62)

| 走一步 | Rust 插件 | Node 插件 |
|---|---|---|
| 声明一页 | `points = [{ kind = "island.page/v2", id = "main", title = { zh = "计数", en = "Count" } }]` | `"points": [{"kind":"island.page/v2","id":"main","title":{"zh":"计数","en":"Count"}}]` |
| 画按钮 | `Plugin::view` 看 `surface.point == Point::IslandPage`，返回 `view::button(env.t("add")).on(Act::Add).into()` | `definePlugin` 的 `view(state, surface, env)` 看 `points.IslandPage`，返回 `view.button(env.text('add'), 'add')` |
| 收输入 | `act` 处理枚举，`cx.surface()`、`cx.row()`、`cx.value()` 读来源 | `act(state, action, cx)` 读 `cx.surface`、`cx.row`、`cx.value` |
| 收命令 | `command(id, cx)`，输入从 `cx.value()` 取 | `command(state, id, cx)`，输入从 `cx.value` 取 |
| 显示、隐藏、取行 | `visible`、`rows(RowsRequest)`。在 `stop` 里用 `cx.unwatch` | `visible`、`rows`。用 `cx.onDispose(off)` 收回订阅，`stop` 同步收尾 |

两份文案都要有 `add`。Rust 从 `fuyu_plugin` 引入 `view` 和 `Point`，Node 从 `@fuyu/plugin` 引入 `view` 和 `points`。插件交节点树，浮屿画控件。宿主在显示时请求画面，按原目标送回点击和列表请求。隐藏时撤下刷新和绑定。隐藏一页不会停掉整个插件。[Rust 回调](../../../src/fuyu/sdk/plugin/src/lib.rs#L83-L138) · [Rust 输入](../../../src/fuyu/sdk/plugin/src/cx.rs#L337-L357) · [Node 回调](../../../src/fuyu/sdk/node/index.d.ts#L61-L98) · [Node 分发](../../../src/fuyu/sdk/node/runtime.mjs#L266-L301) · [请求画面](../../../src/fuyu/app/fuyu/src/plugins/refresh.rs#L104-L123) · [宿主输入](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L187-L220) · [显隐](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L280-L294)

同一插件同类接入点的 id 不能重复。命令的 `view` 按 id 找第一项，跨种类也建议用不同 id。每插件可声明岛页 2 个、页头 1 个、组件和窗口各 8 个、侧翼动作和设置页各 4 个。这些数管声明。实例、可见数另算。[校验](../../../src/fuyu/app/kernel/src/package.rs#L161-L194) · [配额](../../../src/fuyu/app/kernel/src/board.rs#L39-L47) · [命令找目标](../../../src/fuyu/app/kernel/src/opening.rs#L146-L173)

## 自己开窗口

### 先分清谁在开窗

给窗口 `bar` 配一条托盘命令，填 `view = "bar", in_tray = true`。用户按托盘命令或快捷键时，宿主先查 `window_for`。命中窗口就交给 `press_popup`，这条路径不会再发 `command`。通过 `commands/v1` 的 `run` 则走 `Kernel::command`，它先调 `open_for`，再把命令送给插件。[按键分发](../../../src/fuyu/app/fuyu/src/engine.rs#L157-L173) · [按窗处理](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L428-L445) · [服务调用](../../../src/fuyu/app/system/all/src/plugins.rs#L97-L108) · [内核命令](../../../src/fuyu/app/kernel/src/opening.rs#L219-L236)

要知道开窗结果，或想开第二份，在用户点击的动作里调 `island/v1`。把服务名写进 `uses`。Rust 从 `fuyu_contracts_island` 引入类型，取 `cx.service::<IslandV1>()`。Node 从 `@fuyu/plugin` 导入 `IslandV1`，取 `cx.service(IslandV1)`。下面省去 Rust 的首参 `Caller::default()`。异步结果交给 `cx.run`。

| 需要 | Rust 插件 | Node 插件 |
|---|---|---|
| 默认窗 | `open_window(OpenWindow::new("doc".into()))` | `open_window({ window: 'doc' })` |
| 第二份 | `open_instance(OpenInstance { window: "doc".into(), instance: Some("two".into()), at: None })` | `open_window({ window: 'doc', instance: 'two' })` |
| 隐藏、查询、监听 | `update_window(UpdateWindow { id, visible: Some(false), ..Default::default() })`、`windows(())`、`cx.watch(IslandV1::window_changed(), (), …)` | `update_window({ id, visible: false })`、`windows()`、`cx.watch(IslandV1.events.window_changed, null, …)` |
| 关第二份 | `close_window(CloseWindow::new("doc#two".into()))` | `close_window({ window: 'doc#two' })` |

Rust 的 `open_instance` 在消息里也叫 `open_window`。Rust 匹配 `Point::Window`，Node 匹配 `points.Window`。绘制和输入都看 `surface.id`。实例名只用英文字母、数字、短横线和下划线，最多 64 字节。省略时复用默认窗。窗口用 `doc#two` 这样的 id 区分，组件才用 `surface.instance`。更新用 `id`，关闭用 `window`。[Rust 转发](../../../src/fuyu/sdk/contracts/island/src/protocol.rs#L134-L159) · [Node 方法表](../../../src/fuyu/sdk/node/generated/services.d.ts#L81-L84) · [实例名](../../../src/fuyu/sdk/contracts/island/src/windows.rs#L25-L44) · [两窗示例，需套用模板](../../../src/fuyu/sdk/examples/window-control/README.md#L1) · [Rust 动作](../../../src/fuyu/sdk/examples/window-control/src/lib.rs#L57-L78) · [Node 动作](../../../src/fuyu/sdk/examples/window-control/src/index.ts#L26-L55)

- 桌面入口先[接入窗口位置存储](../../../src/fuyu/app/fuyu/src/beside.rs#L10-L15)，在 [feed](../../../src/fuyu/app/fuyu/src/app.rs#L675-L690) 里[接窗口管理器](../../../src/fuyu/app/fuyu/src/plugins/bridge.rs#L212-L217)，再[注册服务](../../../src/fuyu/app/fuyu/src/engine.rs#L305)。有管理器时，打开要等窗口可见才成功。查询和订阅只看自己开的窗。没有管理器时，默认窗可走旧的消息入口，只确认请求已交出。命名实例、更新和查询可能回 `unsupported`。[服务分支](../../../src/fuyu/sdk/contracts/island/src/protocol.rs#L55-L76) · [旧入口](../../../src/fuyu/app/kernel/src/opening.rs#L190-L209) · [请求处理](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L89-L136) · [可见才应答](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L220-L257)
- 每个插件同时最多 8 扇，全部插件最多 24 扇。开窗、重新显示和开启点穿要由用户触发。隐藏仍占名额。关窗撤掉画面和侧预览，`window_changed` 报 `closed = true`。停用、失效时宿主清理。更新期间可能保留原窗。[准入](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L507-L541) · [更新条件](../../../src/fuyu/sdk/contracts/island/src/windows.rs#L152-L189) · [状态同步](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L378-L387) · [销毁](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L654-L695)
- **移动请求成功只表示宿主受理。** 可见窗改 `bounds` 后，宿主先保留原坐标。看后续 `window_changed` 的 `bounds` 并用 `windows` 复查。没收到新位置时，实际落位待核。位置在 Win 用物理像素，在 Mac 用点。宽高用逻辑像素。[坐标单位](../../../src/fuyu/sdk/contracts/island/src/windows.rs#L75-L86) · [受理](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L566-L627) · [窗口回报](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L241-L277) · [移动请求](../../../src/fuyu/app/shell/ui/src/popup/managed.rs#L38-L53) · [读取原生窗位置](../../../src/fuyu/app/shell/ui/src/popup/managed.rs#L152-L178)

### Dock 和整条侧栏

两端都用 `kind = "plugin-window/v1"`，`window = "small"`。把 `edge` 和 `window` 写在同一层。

| 想要的样子 | 清单片段 | 宿主怎么放 |
|---|---|---|
| 底边短 Dock | `edge = { side = "bottom", thickness = 56, length = 328 }` | 沿工作区底边居中。换成 `top` 就在上边 |
| 右侧整栏 | `"edge": {"side":"right","thickness":112}` | 省略长度就沿边铺满。换成 `left` 就在左边 |
| 移开鼠标后收起 | `edge = { side = "bottom", thickness = 56, length = 328, auto_hide = true }` | 先用命令打开。移开鼠标后暂收，回到同屏原来那一段边上停一会儿再展开 |
| 指定屏幕 | `edge.display` 填 `screen/v1` 的显示器 id | 默认 `primary`。屏幕变化或唤醒时重算，找不到目标时优先主屏 |

厚度为 1–1024，长度为 1–16384，单位是逻辑像素。`edge.auto_hide` 只收布尔值，默认 `false`。只给 `small` 用。不能并填 `at`、`at_setting`、`x`、`y`、`width`、`height`、`beside`。`remember` 省略或写 `false`。声明写错报 `bad-params`。临时 `at` 和运行中改 `bounds` 会报 `unsupported`。[声明校验](../../../src/fuyu/sdk/contracts/island/src/edge.rs#L47-L90) · [建窗](../../../src/fuyu/app/fuyu/src/plugins/popups/edge.rs#L18-L82) · [改位置](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L566-L572) · [监听屏幕](../../../src/fuyu/app/fuyu/src/plugins/popups/edge.rs#L142-L173) · [选工作区](../../../src/fuyu/app/shell/ui/src/popup/edge.rs#L19-L81)

暂收时仍算打开，仍占名额。再从托盘按同一命令，暂收时先展开，点穿时先恢复操作，正常显示时关闭。拖动、输入或打开菜单时会等用户用完。[Rust 清单](../../../src/fuyu/sdk/examples/edge-bar/rust/Cargo.toml#L27) · [Node 清单](../../../src/fuyu/sdk/examples/edge-bar/node/package.json#L26) · [暂收和主动隐藏的区别](../../../src/fuyu/sdk/examples/edge-bar/README.md#L56-L69) · [收起条件](../../../src/fuyu/app/shell/ui/src/popup/reveal.rs#L206-L253) · [重复点击](../../../src/fuyu/app/shell/ui/src/popup/mod.rs#L182-L195)

内容由插件画。用按钮收输入，用点击所属的完整 id 关闭。[Rust 按钮](../../../src/fuyu/sdk/examples/edge-bar/rust/src/lib.rs#L29-L43)和 [Node 按钮](../../../src/fuyu/sdk/examples/edge-bar/node/src/index.ts#L8-L24)都有例子。贴边窗覆盖现有工作区。没查到让其他应用最大化时给它留空、接管系统 Dock 或同边自动排队的公开入口。多条可能重叠。[贴边约定](../../../src/fuyu/sdk/contracts/island/src/edge.rs#L19-L33)

### Windows 任务栏

要的是托盘旁的小条，就在 `plugin-window/v1` 里写 `window = "taskbar", width = 168, screen = "primary"`。只做 Windows 时加 `systems = ["windows"]`。普通贴边窗只能靠近任务栏。任务栏条会探测系统任务栏的空位，另开窗口贴上去。没查到能插进系统按钮队列或挤开其他图标的接口。[Win 任务栏](../../../src/fuyu/app/shell/native/src/win/taskbar.rs#L148) · [空位计算](../../../src/fuyu/app/shell/core/src/taskbar/strip.rs#L67-L105) · [Mac 无此栏](../../../src/fuyu/app/shell/native/src/mac/taskbar.rs#L6)

1. 用 `ScreenV1` 的 `displays` 查屏。可写 `screen_setting = "display"`，把 `display` 声明成字符串设置。该键有值就优先用它，缺键才看 `screen`。填 `primary` 或原样填 Windows 显示器 id。可见时改设置，发只含 `id` 的 `update_window` 触发重读。[选屏规则](../../../src/fuyu/app/fuyu/src/plugins/popups/taskbar.rs#L18-L85) · [刷新](../../../src/fuyu/app/fuyu/src/plugins/popups/taskbar.rs#L110-L123)
2. 从用户点击发起 `open_window`。同一插件只认第一条任务栏声明，不能指定 `instance` 或临时 `at`。所有屏幕共用一个位置。默认先开的占用，已占用回 `busy`。代码能读 `off` 和 `picked`，没查到设置窗口把用户选项接到 `set_taskbar`。[全局限制](../../../src/fuyu/app/shell/core/src/popup/managed.rs#L14-L39) · [选择](../../../src/fuyu/app/shell/core/src/taskbar/strip.rs#L14-L38) · [宿主筛选](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L365-L418) · [打开限制](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L454-L466)
3. 显示后按帧里的宽高和深浅色画。按钮照常回 `act`。改大小时先读最近的 `bounds`，只改宽度，范围 40–480。不能改位置、高度、置顶或点穿。[显示回调](../../../src/fuyu/app/fuyu/src/plugins/popups/taskbar.rs#L184-L209) · [更新校验](../../../src/fuyu/sdk/contracts/island/src/windows.rs#L167-L185) · [Rust 示例](../../../src/fuyu/sdk/examples/taskbar-screen/rust/src/lib.rs#L35-L70) · [Node 示例](../../../src/fuyu/sdk/examples/taskbar-screen/node/src/index.ts#L10-L37)
4. 首次找不到任务栏或遇到竖栏可回 `unsupported`，没空位可回 `busy`。自动隐藏或被遮挡时可能已占位却不可见。先查 `windows`。主动隐藏停止探测，重新显示会再找位置。要让给别人就 `close_window`。[状态处理](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L286-L300) · [遮挡处理](../../../src/fuyu/app/fuyu/src/plugins/popups/taskbar.rs#L184-L191) · [隐藏和恢复](../../../src/fuyu/app/shell/ui/src/taskbar/mod.rs#L121-L158)

### Mac 菜单栏

[Rust 插件](../../../src/fuyu/sdk/examples/menu-item/rust/Cargo.toml#L24-L44)在 `[package.metadata.fuyu]` 的 `points` 声明 `counter`，在 `[[package.metadata.fuyu.commands]]` 的 `open` 上写 `view = "counter"`、`mac_menu_anchor = "counter"`，再写子表 `[package.metadata.fuyu.commands.mac_menu_item]`。[Node 插件](../../../src/fuyu/sdk/examples/menu-item/node/package.json#L20-L37)在 `package.json` 的 `fuyu.points` 声明 `note`，在 `fuyu.commands` 的同一条命令上写 `"view": "note"`、`"mac_menu_anchor": "note"`、`"mac_menu_item": {"title":{"zh":"便签","en":"Note"}}`。两端都用 `plugin-window/v1` 的 `window = "popup"`。用 `fuyu plugin check <目录>` 检查，`fuyu plugin docs plugin-window/v1` 查[两份写法](../../../src/fuyu/sdk/cli/src/docs/menu.rs)。

- `mac_menu_item` 只收 `title`、`tooltip`、`icon`。短标题中英文各 1–12 个字符，不能全空白或含控制字符。双语提示可省，默认用命令标题，最多显示 120 个字符。图标填内置名，如 `hash`，找不到只显示文字。插件须支持 Mac，状态为 `Idle` 或 `Running`。每插件按命令顺序取第一条有效声明。Windows 忽略两个 Mac 字段，普通命令仍可用。托盘菜单另看 `in_tray`。[声明解析](../../../src/fuyu/app/fuyu/src/tray/items.rs#L10-L68) · [筛选和撤项](../../../src/fuyu/app/fuyu/src/tray/items.rs#L82-L148) · [原生项目](../../../src/fuyu/app/shell/native/src/tray/mac.rs#L55-L90)
- 同一项上左键按下、松开才触发。右键、Control 点击和失效的旧点击都忽略。`view_setting` 选到已有接入点时优先，否则看 `view`。锚点可省。只有选中本插件唯一的同名默认弹窗，且未写 `at`、`at_setting`、`x`、`y`、`edge` 才走菜单栏定位。其余走普通命令，选中窗口就直接开关窗口，没选中窗口才调 `command`。[按键判断](../../../src/fuyu/app/shell/native/src/tray.rs#L97-L107) · [选择目标](../../../src/fuyu/app/kernel/src/opening.rs#L146-L173) · [点击处理](../../../src/fuyu/app/fuyu/src/tray/mac/status.rs#L37-L52) · [普通命令](../../../src/fuyu/app/fuyu/src/engine.rs#L157-L174)
- 只在新建默认实例时，用松开时项目所在屏幕的坐标，副屏也一样。钉住的位置优先。取不到有效矩形或匹配不到屏幕时按鼠标定位。已有窗口不重新对齐，再点通常收起。窗内按钮走 `act`。关弹窗不删菜单项。目标失效时可能忽略点击，其他拒绝由宿主记录并退回，不能依赖插件收到失败通知。没查到给菜单栏常驻任意节点树的入口。[送到窗口](../../../src/fuyu/app/fuyu/src/app.rs#L295-L300) · [定位](../../../src/fuyu/app/fuyu/src/plugins/popups/menu_anchor.rs#L18-L67) · [选屏](../../../src/fuyu/app/shell/core/src/popup/menu_anchor.rs#L7-L36) · [复用原窗](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L468-L494) · [拒绝处理](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L421-L426)

## 在现有界面里加一块

### 固定侧翼

用户在[侧翼设置](../../../src/fuyu/app/shell/settings/src/wings.rs#L290-L329)里给每页选「岛上」「左边」或「右边」。岛已占同一边时那边的侧翼不可用。页停靠的边不可用时，布局回到顶部。插件不能指定用户必须把页放在哪边。[侧翼开关](../../../src/fuyu/app/shell/core/src/wing/settings.rs#L204-L209) · [页的去向](../../../src/fuyu/app/shell/core/src/pages/layout.rs#L114-L120)

| 加什么 | 清单和两种写法 | 输入和退出 |
|---|---|---|
| 一页 | 用上面的 `island.page/v2`。Rust 看 `Point::IslandPage`，Node 看 `points.IslandPage`。调 `IslandV1` 的 `open` 时，Rust 传 `Open::new().with_page("main".into())`，Node 传 `{ page: "main" }` | 布局决定顺序和显隐。侧翼复用页的 `view`、`visible`、按钮、Esc 和文件拖入。收起时结束可见状态。关侧翼时宿主移走侧翼窗口。[页参数](../../../src/fuyu/sdk/contracts/island/src/lib.rs#L20-L34) · [路由](../../../src/fuyu/app/fuyu/src/plugins/wings.rs#L193-L234) · [输入](../../../src/fuyu/app/fuyu/src/plugins/wings.rs#L77-L137) |
| 一个按钮 | 在 `points[]` 加 `{ kind = "side-dock.action/v2", id = "plus", title = { zh = "加一", en = "Add" }, command = "add" }`。配[命令 add](../../../src/fuyu/sdk/templates/command/metadata.toml.tmpl#L1-L3)。Rust 和 Node 都实现 `command`，这里不绑窗口 | 宿主画按钮，按插件和命令 id 转发。命令不存在就跳过。每插件最多 4 个，合计取前 6 个。停用或损坏后不再收集。[筛选](../../../src/fuyu/app/fuyu/src/plugins/wings.rs#L237-L254) · [点击](../../../src/fuyu/app/fuyu/src/app/tray.rs#L157-L178) |

没查到在别人页里任意插一棵树或整套换掉侧翼布局的入口。要给别人的工具条贡献命令，见[跨插件扩展](#跨插件扩展)。

### 桌面和首页摆多份

只声明一次，例如 `{ kind = "widget/v2", id = "meter", title = { zh = "计量", en = "Meter" }, sizes = ["m", "l"], settings = true }`。大小可选 `s/m/l/w`。宿主把组件同时列给首页和桌面。两处各限 48 份。[首页上限](../../../src/fuyu/app/shell/core/src/board/layout.rs#L7-L16) · [桌面上限](../../../src/fuyu/app/shell/core/src/desktop/mod.rs#L24) · [收集组件](../../../src/fuyu/app/fuyu/src/plugins/home.rs#L197-L224)

**第二份从桌面卡片菜单添加。** 设置里的同款开关只会加第一份，关掉会移走同款全部。卡片菜单里的移除只删这一份。声明 `settings = true` 才有「设置」菜单项。它打开插件设置，只传插件 id。每份不同的城市或单位，放进组件自己的配置。[设置开关](../../../src/fuyu/app/shell/settings/src/desktop.rs#L184-L210) · [卡片菜单](../../../src/fuyu/app/shell/ui/src/desktop/menu.rs#L82-L141) · [设置跳转](../../../src/fuyu/app/fuyu/src/plugins/desktop.rs#L144-L164)

桌面卡片按份点穿。点穿时那份不接输入。刚点过卡片又进入文本框时，宿主才为它申请键盘焦点。按 Esc 退出输入。[键盘与点穿](../../../src/fuyu/app/shell/ui/src/desktop/keys.rs#L27-L86) · [右键菜单](../../../src/fuyu/app/shell/ui/src/desktop/sheet.rs#L305-L308)

| 操作 | Rust 插件 | Node 插件 |
|---|---|---|
| 认出这一份 | `env.widget_instance()`、`env.frame().widget`，动作里看 `cx.surface()` | `env.widgetInstance`、`env.frame.widget`，动作里看 `cx.surface` 和 `cx.env.frame.widget` |
| 改配置 | `cx.update_widget(instance, revision, patch)` 保留默认重画。只改这一份用 `cx.only_update_widget(…)` | `cx.updateWidget(instance, revision, patch)` 已取消默认重画。版本用 `bigint`，放到按钮动作里先转字符串 |
| 只重画 | `cx.redraw(&surface)`、`cx.only_rows_changed(&surface, list)` | `cx.redraw(surface)`、`cx.onlyRowsChanged(surface, list)` |

- 同款共享 `surface.id`。用宿主分配的 `surface.instance` 区分。`frame.widget` 里还有 `place`（`home` 或 `desktop`）、`size`、`config` 和 `revision`。点击、取行和延迟刷新要保留完整目标。缺实例时别猜第一份。[帧](../../../src/fuyu/sdk/api/src/surface.rs#L79-L96) · [实例路由](../../../src/fuyu/app/fuyu/src/plugins/faces.rs#L75-L89) · [Rust 读取](../../../src/fuyu/sdk/plugin/src/env.rs#L107-L115) · [Rust 更新](../../../src/fuyu/sdk/plugin/src/cx.rs#L286-L330) · [Node 更新](../../../src/fuyu/sdk/node/widgets.mjs#L48-L111)
- 补丁用非空键。值用字符串、布尔或有限数字，`null` 删键。补丁和结果各最多 64 项，结果最多 64 KiB。实例不属于自己、版本冲突或超限就不写。只有下一帧能确认新配置和版本。需要时重取，别把重画当保存回执。[宿主写回](../../../src/fuyu/app/fuyu/src/plugins/widget.rs#L11-L90) · [Node 校验](../../../src/fuyu/sdk/node/widgets.mjs#L18-L29)
- 显示时按份发 `visible(true)` 并请求画面。离开时发 `visible(false)`，撤刷新和绑定。它也可能只是暂时隐藏，不能据此删除业务数据。[显隐](../../../src/fuyu/app/fuyu/src/plugins/faces.rs#L151-L188) · [取组件帧](../../../src/fuyu/app/fuyu/src/plugins/refresh.rs#L104-L112) · [Rust 计量卡](../../../src/fuyu/sdk/examples/widget-redraw/src/lib.rs#L36-L72) · [Node 温度卡](../../../src/fuyu/sdk/node/examples/widget-instances/src/index.ts#L5-L27)

### 设置项和自画页

**普通设置已接通。** Rust 可写 `settings = [{ key = "formal", kind = "toggle", title = { zh = "使用敬语", en = "Formal greeting" }, default = true }]`。Node 在 `fuyu` 中写 `"settings": [{"key":"formal","kind":"toggle","title":{"zh":"使用敬语","en":"Formal greeting"},"default":true}]`。分组用 `settings_groups` 和字段的 `section`。用 `systems` 限定平台，`show_if` 控制显示。[字段定义](../../../src/fuyu/sdk/api/src/manifest.rs#L131-L178) · [分组与条件](../../../src/fuyu/app/shell/settings/src/spec.rs#L82-L165)

| 层次 | 实际路径 | 边界 |
|---|---|---|
| 插件 | Rust 用 `env.try_setting::<bool>("formal")` 和 `settings_changed`。Node 用 `env.settings.formal` 或 `readSettings(env, fields)` 和 `settingsChanged` | 两边都从宿主收值。普通写入由设置窗口发起。[Rust 读取](../../../src/fuyu/sdk/plugin/src/settings.rs#L33) · [Node 读取](../../../src/fuyu/sdk/node/settings.mjs#L24-L45) |
| 宿主 | 设置窗口核对清单后交给 `Kernel::patch_settings`，保存后发 `Msg::Settings` | 普通写入拒绝未知字段和密码类型。插件换过包、或设置在别处变过时会拒绝，要重读再改。[写入入口](../../../src/fuyu/app/shell/settings/src/desk/plugin_patch.rs#L234-L255) · [写入检查](../../../src/fuyu/app/shell/settings/src/desk/plugin_patch.rs#L210-L232) · [落盘和通知](../../../src/fuyu/app/kernel/src/kernel/settings_patch.rs#L345-L362) |
| 设置窗口 | 用户操作里调 `island/v1` 的 `settings`。Rust 传 `Settings::new()`，Node 传 `{}`，默认指自己。经 `News::Settings` 打开 `Target::Plugin` | 能改普通值、编辑列表行、选路径、填换密码，也能查动态选项和切换启用状态。打开请求只定位到插件。[宿主分发](../../../src/fuyu/app/system/all/src/plugins.rs#L136-L144) · [转交窗口](../../../src/fuyu/app/fuyu/src/engine.rs#L260-L261) · [打开](../../../src/fuyu/app/fuyu/src/app.rs#L463) · [窗口入口](../../../src/fuyu/app/fuyu/src/settings.rs#L100-L151) · [普通修改](../../../src/fuyu/app/shell/settings/src/fresh/plugin_edit.rs#L430-L446) · [列表行](../../../src/fuyu/app/shell/settings/src/fresh/plugin_edit/tables.rs#L163-L178) · [选路径](../../../src/fuyu/app/shell/settings/src/fresh/plugin_edit/paths.rs#L37-L72) · [开关](../../../src/fuyu/app/shell/settings/src/fresh/plugins.rs#L352-L389) |

**自画区部分支持。** 在 `points[]` 声明 `kind = "settings.page/v2", id = "chart"` 并补双语标题。Rust 的 `view` 匹配 `Point::Settings`，Node 匹配 `points.Settings`。可加 `settings_blocks = [{ id = "sample", kind = "preview", view_id = "chart", watch = ["formal"] }]`。`view_id` 必须指向已声明的设置页，不能重复用。`watch` 填已有设置键。这是宿主表单里的一块。没有同名 `view_id` 时，宿主会从接入点生成 `view` 块。[块定义](../../../src/fuyu/sdk/api/src/settings_blocks.rs#L19-L62) · [块校验](../../../src/fuyu/sdk/api/src/settings_check.rs#L248-L266) · [合并规则](../../../src/fuyu/app/shell/settings/src/store.rs#L83-L105)

- `target` 可指定另一插件的完整 id。目标不可读时回到贡献者自己的页。外来块标出来源。表单把 `note`、`status`、`action`、`view`、`preview` 分开处理。[目标和回退](../../../src/fuyu/app/shell/settings/src/spec.rs#L110-L139) · [控件](../../../src/fuyu/app/shell/settings/src/spec.rs#L186-L209)
- 自画内容已接通。主程序用 `ViewHost::provide` 给设置窗口提供挂载函数。加载时取实际帧，发可见、请求 `render`，再画进表单。预览块只在本地用草稿替换文字，不发给插件。切页后丢弃迟到回复，离开时撤可见。动作块调用插件命令，插件没运行时不能点。[提供挂载](../../../src/fuyu/app/fuyu/src/settings/view_mount.rs#L10-L20) · [画进表单](../../../src/fuyu/app/fuyu/src/plugins/settings_view.rs#L119-L171) · [加载和离开](../../../src/fuyu/app/shell/settings/src/view_mount.rs#L253-L291) · [动作块](../../../src/fuyu/app/shell/settings/src/fresh/changes.rs#L107-L144)
- 动态选项和密码编辑也已接通。选项查询由 `OptionLoad` 接内核，密码存进系统钥匙串，不出现在设置值里。Node 的 `readSettings` 按字符串列表处理 `list`，读取对象列表需自己核对 `env.settings`。[Node 列表](../../../src/fuyu/sdk/node/settings.mjs#L32-L39) · [动态选项](../../../src/fuyu/app/shell/settings/src/option_load.rs#L162-L164) · [密码](../../../src/fuyu/app/shell/settings/src/fresh/plugin_edit/secrets.rs#L145-L162)

## 其他位置和系统能力

下表用「服务类型.方法」作简写。方法在 `cx.service` 返回的客户端上调。订阅事件时，Rust 用 `cx.watch(CommandsV1::changed(), (), …)`，Node 用 `cx.watch(CommandsV1.events.changed, null, …)`。状态信号在 Node 的 `states` 下。表里写「另装」的，要有启用的提供者。[Rust 契约](../../../src/fuyu/sdk/contracts/plugins/src/commands.rs#L114-L129) · [Node 服务表](../../../src/fuyu/sdk/node/generated/services.d.ts#L33-L316) · [宿主注册](../../../src/fuyu/app/system/all/src/plugins.rs#L198-L213)

### 岛、托盘和其他窗口

| 想做什么 | 可用入口 | 范围 |
|---|---|---|
| 托盘 | 命令加 `in_tray = true`。卡片声明 `tray.card/v2`，在 `view` 里画 | 接通。命令合计最多 [8 条](../../../src/fuyu/app/shell/core/src/tray/commands.rs#L1-L22)。卡片每插件 1 张，按用户打开顺序取前 [4 张非空卡](../../../src/fuyu/app/shell/core/src/tray/cards.rs#L1-L24)。[卡片显隐](../../../src/fuyu/app/fuyu/src/plugins/tray_cards.rs#L89-L129) |
| 多窗、弹窗和侧预览 | `plugin-window/v1` 的 `normal`（默认）、`popup`、`small`、`side` | 接通。普通窗可缩放，弹窗点外面可收，小窗保持打开。`side` 用 `beside` 指向同插件已显示的主窗，跟随移动，主窗隐藏或关闭会收掉预览。它和固定侧翼分开管理。[种类](../../../src/fuyu/sdk/contracts/island/src/windows.rs#L46-L73) · [跟随](../../../src/fuyu/app/fuyu/src/plugins/popups.rs#L634-L663) |
| 透明浮层 | `small` 加 `topmost`，整窗点穿用 `click_through` | 部分。非普通窗有透明背景，内容仍由宿主绘制。按 Shift 可恢复点击。没查到按像素点穿或任意调整整窗透明度的接口。[建窗](../../../src/fuyu/app/shell/ui/src/popup/window.rs#L21-L56) · [恢复点击](../../../src/fuyu/app/shell/ui/src/popup/managed.rs#L86-L118) · [Win](../../../src/fuyu/app/shell/native/src/win/panel.rs#L353) · [Mac](../../../src/fuyu/app/shell/native/src/mac/panel.rs#L364) |
| 桌宠 | 小窗或组件里画 Rust [`view::sprite`](../../../src/fuyu/sdk/view/src/sprite.rs#L15-L32) 或 Node [`view.sprite`](../../../src/fuyu/sdk/node/view.mjs#L8-L19) | 部分。[绘制图集帧](../../../src/fuyu/app/render/src/draw/sprite.rs#L6)已接。小窗移动沿用窗口规则。没查到专用桌宠宿主、碰撞或行为管理 |
| 全屏 | `WindowsV1.covered` 查询遮挡，`ScreenPickV1.open` 开截屏选区 | 部分。[遮挡查询](../../../src/fuyu/sdk/system/desktop/src/windows.rs#L119-L125)和[选区工具](../../../src/fuyu/app/system/all/src/screen_pick.rs#L37-L48)有处理。选区有自己的按钮和结束规则。没查到任意插件全屏树，也不能保证覆盖独占全屏 |
| 岛外观 | `island.header/v2` 在 `view` 里画。`island.collapsed/v2`、`island.line/v2`、`island.hover/v2` 由 Rust 用 `trail/put_line/hover`，Node 用 `trail/line/hover` | 接通局部。页头的 `pages` 按插件短名取页。每插件最多 2 个收起条项目、2 个浮条、1 张悬停卡。按 id 更新。Rust 用 `hide_trail/remove_line/hide_hover` 撤下，Node 用 `remove(surface)`。[页头](../../../src/fuyu/app/fuyu/src/plugins/headers.rs#L25-L62) · [分发](../../../src/fuyu/app/fuyu/src/plugins/placed.rs#L99-L109) · [Rust](../../../src/fuyu/sdk/plugin/src/cx.rs#L235-L260) · [Node](../../../src/fuyu/sdk/node/index.d.ts#L75-L82) |
| 岛中心、首次引导 | `island.center/v2`、`onboarding.step/v1`，Rust 和 Node 都在 `view` 里画 | 接通局部。正中只做显示，几个插件取排在最前的一个，放不下或侧边竖条时不显示。引导步骤在内置引导走完后在首页逐张出现，按钮归主程序，没有单独的完成回调。没在真机看过。每插件限 1 个中心、2 个步骤。[正中](../../../src/fuyu/app/fuyu/src/plugins/centers.rs) · [引导](../../../src/fuyu/app/fuyu/src/plugins/onboarding.rs) |
| 整套岛外观 | [外观设置](../../../src/fuyu/app/shell/settings/src/look.rs#L102-L122)由宿主管理 | 缺口。没查到替换整岛布局、边框和收展动效的接入点。局部内容仍受宿主布局约束 |

### 输入、通知和后台

| 想做什么 | 可用入口 | 范围 |
|---|---|---|
| 启动器和搜索 | `AppsV1.installed/launch`，`CommandsV1.list/run/fallback` | 系统应用和命令接通。可自画启动器。`fallback = true` 可以加入兜底列表。没查到搜索页必定展示它。[应用](../../../src/fuyu/sdk/system/desktop/src/apps.rs#L137-L150) · [应用服务](../../../src/fuyu/app/system/all/src/desktop.rs#L47-L67) · [命令列表](../../../src/fuyu/app/system/all/src/plugins.rs#L62-L80) |
| 给搜索加来源 | `SearchSourceV1`（`search.source/v1`）的 `register/put/change/remove`，订阅 `asked/run`，用 `answer/ran` 回应 | 另装。搜索提供者还可提供 `search/v1` 的 `open/query/run`。没提供者时保留自己的页。[来源契约](../../../src/fuyu/sdk/contracts/search/src/source.rs#L584-L603) · [搜索契约](../../../src/fuyu/sdk/contracts/search/src/search.rs#L170-L182) · [注册处](../../../src/fuyu/plugins/search/src/lib.rs#L484-L487) |
| 右键、划词 | 列表行挂 [`menu`](../../../src/fuyu/sdk/view/src/list.rs#L94-L98)。用 `SelectionV1.get`，或给快捷键命令写 `takes_selection = true` | 部分。热键先取选文再发命令，忙时跳过。要收选文别绑定直接开窗的 `view`。没查到向系统右键菜单或全局划词栏注入按钮的入口。[行菜单输入](../../../src/fuyu/app/render/src/kept/list.rs#L508-L523) · [取词](../../../src/fuyu/app/system/input/src/hotkey/press.rs#L19-L41) · [装配](../../../src/fuyu/app/system/all/src/input.rs#L56-L79) |
| 热键和手势 | `commands[]` 的 `key`、`mac_key`、`only_in`。运行时用 `HotkeyV1.register/unregister/conflicts` | 两端热键接通。Mac 默认键优先取 `mac_key`。用户改键优先。撞键取记住的选择，否则取列表首个，宿主命令在前，插件按安装顺序。没查到任意全局手势注册。[平台键](../../../src/fuyu/app/kernel/src/keys.rs#L52-L56) · [排序](../../../src/fuyu/app/kernel/src/kernel.rs#L548-L571) · [冲突](../../../src/fuyu/app/kernel/src/keys.rs#L165-L199) · [动态热键](../../../src/fuyu/sdk/system/input/src/hotkey.rs#L165-L184) |
| 剪贴板 | `ClipboardV1.read/write/watch`。需要预先监听可声明 `listens = ["clipboard"]` | 系统剪贴板接通。历史记录另装 `clipboard-history/v1` 提供者。可另画历史页。没查到直接替换现有历史弹窗的接口。[读写](../../../src/fuyu/sdk/system/input/src/clipboard.rs#L392-L406) · [预监听](../../../src/fuyu/app/system/all/src/clipboard.rs#L20-L32) · [历史服务](../../../src/fuyu/plugins/clipboard-history/src/lib.rs#L601-L604) |
| 岛上横幅 | `island.banner/v2`，两边用 `cx.banner`。Rust 用 `hide_banner/banner_delivery/banner_closed`，Node 用 `hideBanner/bannerDelivery/bannerClosed` | 接通。同 id 更新。每插件最多存 50 条，回执区分 `shown`、`queued`、`unavailable`。用 `cx.delivery_revision()` 或 `cx.deliveryRevision` 区分各次投递。关闭另报。需要答复的横幅放不下时可交还。排队不表示已读。[存放上限](../../../src/fuyu/app/kernel/src/board.rs#L39-L46) · [投递](../../../src/fuyu/app/fuyu/src/plugins/placed.rs#L188-L245) · [Rust 回调](../../../src/fuyu/sdk/plugin/src/runtime.rs#L185-L201) · [Node 回调](../../../src/fuyu/sdk/node/runtime.mjs#L284-L287) |
| 系统通知 | `NotificationsV1.show/close`，先订阅 `acted`。`NotifyV1` 另有 `show/update/close/pressed` 和 `others` | 有宿主路径。发系统通知和读其他应用的通知分开。勿扰、锁屏、系统授权和平台实现会限制结果。别给同一操作重复弹两次。[通知路由](../../../src/fuyu/app/fuyu/src/toasts/direct.rs#L218-L278) · [系统监听](../../../src/fuyu/app/system/all/src/notify.rs#L11-L31) |
| 锁屏和闲置 | `PowerV1.is_locked`，订阅 `lock/unlock/sleep/wake` | 部分。锁屏和睡眠有事件。没查到读取用户多久没动键鼠或往系统锁屏挂页面的契约。插件自身闲置另算。[电源契约](../../../src/fuyu/sdk/system/machine/src/power.rs#L95-L111) · [注册](../../../src/fuyu/app/system/all/src/machine.rs#L112-L135) |
| 常驻服务 | `start` 里注册服务、订阅。定时用 `TimerV1.ensure/every` 并订阅 `due`。外部进程用 `ProcessV1.keep/kept/let_go` | 插件可休眠。`keep` 的程序可跨休眠和更新，停用时清理。在 Mac 上浮屿异常退出时只能清理原进程组。Node 直接启动的程序要自行管理。[定时](../../../src/fuyu/sdk/system/base/src/timer.rs#L248-L272) · [进程](../../../src/fuyu/sdk/system/machine/src/process.rs#L500-L514) · [宿主管理](../../../src/fuyu/app/system/all/src/machine.rs#L68-L86) |

### 资源和其他程序

| 想做什么 | 已有入口 | 作者能替换什么 |
|---|---|---|
| 主题和字体 | `AppearanceV1.current/theme/accent/locale` 和 `changed` 读系统外观。宿主有[字体和外观设置](../../../src/fuyu/app/shell/settings/src/look.rs#L56-L110) | 部分。可按帧的 `dark` 调整自己的视图。没查到把插件主题或字体注册进宿主选择器的入口。[系统外观](../../../src/fuyu/sdk/system/integration/src/appearance.rs#L38-L48) |
| 音效和图标 | `AudioV1.play/stop`，插件清单和接入点可带 `icon` | 可播放音效、给本插件用图标。没查到替换全局提示音库和图标包的入口。[声音](../../../src/fuyu/sdk/system/sound/src/audio.rs#L180-L193) · [宿主音库](../../../src/fuyu/app/fuyu/src/chime.rs#L67-L90) · [图标读取](../../../src/fuyu/app/fuyu/src/plugins/assets.rs#L80-L109) |
| 无代码资源包 | `themes/fonts/sounds/mascots` 至少有一个非空数组，且无服务提供、命令、接入点、`hooks` 和 `listens`，内核允许缺代码入口 | 只确认[包读取](../../../src/fuyu/app/kernel/src/package.rs#L124-L134)。没查到安装后统一列出、应用及撤下这些资源的流程 |
| 语言 | 清单用双语对象，插件用 `text/zh.toml` 和 `text/en.toml`。Rust `env.t`，Node `env.text` | 自己的文案接通。宿主切语言后通知内核，运行中的插件可重启。没查到向宿主加语言包的入口。[切换](../../../src/fuyu/app/fuyu/src/engine.rs#L511-L513) · [语言消息](../../../src/fuyu/app/kernel/src/opening.rs#L71-L81) · [重启](../../../src/fuyu/app/kernel/src/unit/phase.rs#L708-L714) |
| 命令行和 MCP | 另装并启用[本地 API 插件](../../../src/fuyu/plugins/local-api/src/lib.rs#L135-L148)后用 `fuyu health`、`fuyu activity list`、`fuyu mcp` | 部分。命令行有固定工具，也会请求插件工具列表和调用。没查到动态增添 CLI 子命令的入口。[命令](../../../src/fuyu/sdk/cli/src/main.rs#L17-L27) · [活动命令](../../../src/fuyu/sdk/cli/src/activity/command.rs#L12-L18) · [MCP 转发](../../../src/fuyu/sdk/cli/src/mcp/plugins.rs#L24-L42) |
| AI 提供者和工具 | 另装 `AiV1`（`ai/v1`）提供者，用 `status` 和流式 `ask`。翻译引擎可经 `TranslatorEnginesV1`（`translator.engines/v1`） 的 `put/take/answer/remove` 接任务 | 可另做服务提供者。没查到往已有模型选择器注册任意模型的公共接口。插件 MCP 工具在本地 API 的执行分支仍返回未接通。[AI](../../../src/fuyu/sdk/contracts/ai/src/ai.rs#L231-L242) · [翻译](../../../src/fuyu/sdk/contracts/ai/src/engines.rs#L191-L203) · [提供者](../../../src/fuyu/plugins/ai-services/src/lib.rs#L143-L145) · [工具断点](../../../src/fuyu/plugins/local-api/src/plugin_tools.rs#L498-L530) |
| 同步和备份 | 另装 [`SyncDataV1`（`sync.data/v1`）提供者](../../../src/fuyu/plugins/sync/src/lib.rs#L564-L574)。用 `offer/changed/give/wrote`，听 `asked/wanted/switched` | 能接数据。宿主的 `BackupsV1`（`backup/v1`） 提供 `list/make/restore`。没查到换服务时自动转移这类记录的流程。[同步契约](../../../src/fuyu/sdk/contracts/sync/src/data.rs#L170-L185) · [备份注册](../../../src/fuyu/app/fuyu/src/engine.rs#L297-L301) · [备份契约](../../../src/fuyu/sdk/contracts/plugins/src/backup.rs#L81-L92) |
| 市场源 | 宿主有默认源和镜像。满足 `BESIDE_THE_INSTALLED` 的版本可读 `FUYU_NEXT_MARKET` 指定的配置 | 没查到通过插件注册市场源、替换目录或接管安装页的入口。[版本判断](../../../src/fuyu/app/fuyu/src/places.rs#L10-L15) · [选源条件](../../../src/fuyu/app/fuyu/src/market.rs#L12-L38) · [配置](../../../src/fuyu/app/market/src/market/place.rs#L36-L59) |
| 手机面板 | [`LinksV1`](../../../src/fuyu/sdk/system/net/src/links/mod.rs#L267-L288) 可监听、连接和收发 WebSocket 文本。[手机桥](../../../src/fuyu/plugins/mobile-bridge/src/lib.rs#L237-L265)有自己的业务 | 部分。网络服务就绪后宿主会尝试[注册连接服务](../../../src/fuyu/app/fuyu/src/engine.rs#L305-L310)。没查到把桌面 `Surface` 送入手机端导航、渲染并回传点击的公共入口 |

## 跨插件扩展

先问要交出去的是按钮、内容、服务、界面，还是已有记录。这五件事各走一条路。

### 加按钮或送内容

| 要做的事 | 谁声明，谁执行 | 冲突和退出 |
|---|---|---|
| 给别人的工具条加按钮 | 工具条在清单顶层写 `action_slots = [{ name = "toolbar", version = 1 }]`。贡献者在自己一条命令里写 `action_targets = [{ owner = "@demo/rust-bar", name = "toolbar", version = 1 }]` | 所有者、位置名和版本都要对上。每插件最多 32 个位置，所有命令合计最多贡献 64 次。重复位置、平台不符、停用或正在更新会影响匹配。[声明](../../../src/fuyu/sdk/api/src/extensions.rs#L58-L151) · [过滤](../../../src/fuyu/app/system/all/src/plugins/extensions.rs#L6-L44) |
| 把命令画出来 | 工具条订阅 `CommandsV1` 的 `changed` 后调 `list`，只查兜底时调 `fallback`。Rust 读 `command.action_slots`，Node 读 `command.actionSlots`。工具条自己画，按贡献者的 `plugin` 和 `id` 调 `run` | 同名命令可并存。失配只去掉位置关联，普通命令仍可能在列表。点前重查。命令已撤下时处理 `not-found`。[命令字段](../../../src/fuyu/sdk/contracts/plugins/src/commands.rs#L29-L55) · [宿主](../../../src/fuyu/app/system/all/src/plugins.rs#L62-L108) · [Rust 工具条](../../../src/fuyu/sdk/examples/extensions/rust-bar/src/lib.rs#L27-L58) · [Node 工具条](../../../src/fuyu/sdk/examples/extensions/node-bar/src/index.ts#L12-L43) |
| 把内容交给一个目标 | 接收者命令的 `accepts` 可列 `["text", "files", "image", "url"]`。发送者调 `IntentsV1.find`，让用户选一项，再把完整 `target` 和 `payload` 传给 `dispatch`。接收者从命令输入读 | 同次查询的候选共用一次票据。无候选就停，过期就重查。图片只借给本次调用。回执只说明命令收到。[查询和投递](../../../src/fuyu/app/system/all/src/plugins/intents.rs#L27-L62) · [票据](../../../src/fuyu/sdk/contracts/plugins/src/intents.rs#L119-L158) · [回执](../../../src/fuyu/sdk/contracts/plugins/src/intents.rs#L89-L106) |
| 接外部文件或深链 | 命令用 `opens_files` 或 `opens_links`。每插件文件后缀合计最多 8 个。搜索兜底命令 `fallback` 最多 2 条 | 文件多家匹配时宿主有选择和取消路径。链接取首个匹配。收到后先让用户确认。[校验](../../../src/fuyu/sdk/api/src/manifest.rs#L328-L345) · [匹配](../../../src/fuyu/app/kernel/src/opening.rs#L328-L354) · [文件选择](../../../src/fuyu/app/fuyu/src/handed.rs#L448-L501) |

想看两种语言互调，从[两套工具条和计数器](../../../src/fuyu/sdk/examples/extensions/README.md#L3-L16)选一对。例子演示贡献命令。目标插件要主动读取匹配结果，宿主不会往它的树里塞控件。

### 另做一个提供者

1. 在 `provides` 填完整服务名，例如 `search/v1`。在 `start` 里，Rust 调 `cx.provide::<SearchV1>(Arc::new(server))`。Node 调 `cx.provide(SearchV1, server)`。声明了却没注册，会启动失败。Rust 可用 `publish_for` 按参数发布。Node 的 `publish` 只接无参数信号。[Rust 提供服务](../../../src/fuyu/sdk/plugin/src/cx.rs#L203-L222) · [Node 服务](../../../src/fuyu/sdk/node/service.mjs#L53-L94) · [Node 发布限制](../../../src/fuyu/sdk/node/service.mjs#L216-L223) · [启动核对](../../../src/fuyu/app/kernel/src/unit/phase.rs#L273-L298)
2. 调用者把依赖列入 `uses`。先订阅 `ServicesV1` 的 `changed`，再 `resolve` 完整服务名。只有 `ready` 才开依赖它的操作。`missing/off/starting/failed` 时保留自己的界面，加提示。修订号跳过或变更名单为空就全量重查。`methods` 目前是 `unknown`。调用仍要处理 `not-ready`，进行中对方退出可能回 `peer-gone`。[发现](../../../src/fuyu/app/system/all/src/plugins/services.rs#L31-L68) · [状态映射](../../../src/fuyu/app/kernel/src/discovery.rs#L20-L49) · [中断](../../../src/fuyu/app/kernel/src/unit/cleanup.rs#L44-L51)
3. 已注册的系统服务先处理。插件服务先[去掉版本号](../../../src/fuyu/app/kernel/src/names.rs#L36-L45)排候选。例如 `search/v1` 按 `search` 排序，调用时仍要匹配 `search/v1`。内核的 `holder/holders/choose` 能查、选和记住顺序。桌面入口的自动回退名单为空。首选停用或离开可能空缺，不能假设另一家会接手。[实际分发](../../../src/fuyu/app/kernel/src/shared.rs#L196-L234) · [选人](../../../src/fuyu/app/kernel/src/kernel.rs#L481-L499) · [空缺](../../../src/fuyu/app/kernel/src/roster.rs#L247-L294) · [默认值](../../../src/fuyu/app/fuyu/src/engine.rs#L248-L256)
4. **替换界面只接了一部分。** `points[].replaces` 可写 `@demo/old/main`。候选会[进名单](../../../src/fuyu/app/kernel/src/roster.rs#L185-L210)。[岛页](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L296-L317)和[组件](../../../src/fuyu/app/fuyu/src/plugins/home.rs#L197-L218)仍逐插件收集。没查到通用选择页、自动隐藏旧界面、停止旧后台或调用下一家的完整路径。内核的 `choose` 也没查到对两种插件公开。代答和挂钩的[专用选择](../../../src/fuyu/app/shell/settings/src/desk.rs#L572-L580)只管各自的事。

### 把用户数据交给另一家

两种写法都有文件工具。双方先约好服务名、数据版本、字段和稳定记录键。只导出要交接的字段。一个文件最多 256 KiB、1024 条。格式不支持、版本不对或记录无效就停止。[Rust 约束](../../../src/fuyu/sdk/plugin/src/transfer.rs#L13-L48) · [Node 约束](../../../src/fuyu/sdk/node/transfer.mjs#L3-L18)

| 操作 | Rust 的 `fuyu_plugin::transfer` | Node 的 `@fuyu/plugin` |
|---|---|---|
| 导出、解码 | `encode`、`decode` | `encodeTransfer`、`decodeTransfer` |
| 和本地比较 | [`preview`](../../../src/fuyu/sdk/plugin/src/transfer.rs#L181-L241) 看 `new_count`、`unchanged`、`conflicts` | [`previewTransfer`](../../../src/fuyu/sdk/node/transfer.mjs#L109-L185) 看 `newCount`、`unchanged`、`conflicts` |

同键同内容跳过。同键不同内容列为冲突。只要有冲突，整批 `additions` 为空，新增计数仍会保留。导入方负责确认、合并、写盘和失败处理。可从[清单交接示例](../../../src/fuyu/sdk/examples/transfer/README.md#L26-L40)起步。示例只搬一组字段。没查到安装替代插件时自动导出、回填、切换同步或合并冲突的宿主流程。

## 从新建到卸载

下表用 `fuyu` 表示本仓库的 [CLI](../../../src/fuyu/sdk/cli/src/plugin.rs#L6-L13)。`<sdk>` 换成[开发包目录](../../../src/fuyu/sdk/GUIDE.md#L12-L29) `src/fuyu/sdk` 的绝对路径。两列选一列做。命令里的 `counter` 是在工作区外新建的示例目录。除安装 Node 开发依赖外，命令都从它的上一级调用。

| 步骤 | Rust 插件 | Node 插件 |
|---|---|---|
| 新建 | `fuyu plugin new counter --runtime rust --author me --template page --sdk <sdk>`。准备 `wasm32-wasip1` 目标。[模板选择](../../../src/fuyu/sdk/cli/src/new.rs#L20-L62) | `fuyu plugin new counter --runtime node --author me --sdk <sdk>`。不带 `--template`。开发机准备 Node 22.12 或更高版本。在新目录执行 `npm install --ignore-scripts`，保留锁文件。[模板](../../../src/fuyu/sdk/cli/src/node.rs#L13-L47) · [版本要求](../../../src/fuyu/sdk/node/examples/counter/package.json#L6-L11) · [开发依赖](../../../src/fuyu/sdk/node/examples/counter/README.md#L5-L15) |
| 声明 | `Cargo.toml` 写 `[package.metadata.fuyu]`，`id = "@me/counter"`。版本、许可、仓库取自 `[package]`。[转换](../../../src/fuyu/sdk/cli/src/manifest.rs#L10-L38) | `package.json` 写 `"name": "@me/counter"`、`"type": "module"`，在 `fuyu` 内写 `"runtime": "node"`。若写 `fuyu.id` 要和 `name` 相同。[转换](../../../src/fuyu/sdk/cli/src/node.rs#L114-L136) |
| 绘制 | `src/lib.rs` 实现 `Plugin::view`，末尾 `fuyu_plugin::export!(Counter)`。[计数页](../../../src/fuyu/sdk/cli/template/lib.rs.tmpl#L17-L38) | 默认 `src/index.ts`，也可用 `main` 指向包内 TS 或 ESM。默认导出 `definePlugin`。[计数页](../../../src/fuyu/sdk/node/examples/counter/src/index.ts#L1-L13) |
| 输入 | 按钮的 `.on(Act::Add)` 交给 `act`。异步工作用 `cx.run`。[任务](../../../src/fuyu/sdk/plugin/src/cx.rs#L110-L127) | `view.button(label, 'add')` 交给 `act`。生命周期回调同步执行。Promise 交给 `cx.run`。[按钮](../../../src/fuyu/sdk/node/view.mjs#L6-L16) · [任务](../../../src/fuyu/sdk/node/runtime.mjs#L142-L172) |
| 调系统数据 | `uses = ["timer/v1"]`。引入 `fuyu-system-base`，取 `cx.service::<TimerV1>()`，异步调 `timer.now(Caller::default(), ())`。服务模板的旧写法少了 `()`。[签名](../../../src/fuyu/sdk/system/base/src/timer.rs#L248-L272) · [模板](../../../src/fuyu/sdk/templates/service/lib.rs.tmpl#L23-L25) | 同名服务。用 `cx.service(TimerV1).methods.now()`。订阅 `TimerV1.events.clock`，参数用 `null`。[示例](../../../src/fuyu/sdk/node/GUIDE.md#L52-L76) |
| 存储 | 状态用 Serde，新增字段留默认值。临时内容用 `in_memory/bring_back`。[恢复](../../../src/fuyu/sdk/plugin/src/runtime.rs#L260-L284) | 状态用能往返 JSON 的值。无存档时走 `initial`。临时内容用 `cx.remember` 和 `cx.memory`。[保存](../../../src/fuyu/sdk/node/runtime.mjs#L197-L235) |
| 设置 | `--template settings` 有[按设置画页面的示例](../../../src/fuyu/sdk/templates/settings/lib.rs.tmpl#L13-L16)。用 `env.try_setting` 区分缺键和错值 | 在 `fuyu.settings` 加字段，`settingsChanged` 后重读。别依赖没有挂载的自画区。[读取](../../../src/fuyu/sdk/node/settings.mjs#L24-L45) |
| 检查与查用法 | `fuyu plugin check counter --json` 查清单、文案和已有产物。用 `fuyu plugin docs widget/v2` 查声明。[查声明](../../../src/fuyu/sdk/cli/src/docs.rs#L77-L90) · [检查范围](../../../src/fuyu/sdk/cli/src/check/mod.rs#L132-L162) | 同一组命令。检查源码时还会调用开发机的 Node 检查类型并在内存打包。[准备](../../../src/fuyu/sdk/cli/src/node.rs#L207-L260) · [类型检查](../../../src/fuyu/sdk/cli/src/bundle.mjs#L35-L62) |
| 热更新调试 | `fuyu plugin dev counter --app <调试版路径>`。Windows 给程序路径，Mac 也可给 `.app`。省略路径且没设 `FUYU_APP` 只重编。[查找程序](../../../src/fuyu/sdk/cli/src/dev.rs#L81-L85) · [监听](../../../src/fuyu/sdk/cli/src/dev.rs#L183-L208) | 同一命令。监听源码、清单和锁文件，跳过 `dist`。宿主要能找到运行时。[监听范围](../../../src/fuyu/sdk/cli/src/dev.rs#L19-L45) · [主程序接收](../../../src/fuyu/app/fuyu/src/engine.rs#L474-L504) |
| 诊断 | 先看 CLI 的文件、行号和修复建议。运行中看插件详情页的[「它碰过什么」](../../../src/fuyu/app/shell/settings/src/fresh/plugin_about.rs#L138-L162)和「故障排查」页的[诊断信息](../../../src/fuyu/app/shell/settings/src/fresh/trouble.rs#L53-L63) | Node 的 `--json` 诊断外层行号固定为 1，具体位置看消息。再看启动状态和 Worker 输出。缺运行时会报不可用，不能靠刷新页面补装。[诊断](../../../src/fuyu/sdk/cli/src/plugin.rs#L131-L153) · [缺运行时](../../../src/fuyu/app/kernel/src/unit/phase.rs#L231-L251) · [日志](../../../src/fuyu/app/sandbox/src/node/host.mjs#L249-L261) |
| 打包 | `fuyu plugin build counter` 输出目录，根下有 `plugin.toml` 和 `plugin.wasm`。检查时超过 600 KiB 提醒，超过 1 MiB 报错。[打包](../../../src/fuyu/sdk/cli/src/package.rs#L123-L159) · [大小检查](../../../src/fuyu/sdk/cli/src/check/mod.rs#L44-L64) | 同一命令生成 `plugin.toml`、单文件 `plugin.mjs`、资源和 `THIRD_PARTY_NOTICES`。入口最多 5 MiB，外部导入只留 Node 内置模块。[打包](../../../src/fuyu/sdk/cli/src/bundle.mjs#L88-L107) · [写出](../../../src/fuyu/sdk/cli/src/node.rs#L319-L333) |
| 从文件安装 | 把产物目录里的内容打成 ZIP，扩展名用 `.fuyu`。根下直接放清单和入口。把文件交给浮屿打开，用户确认。[读取](../../../src/fuyu/app/fuyu/src/offer.rs#L101-L124) · [确认](../../../src/fuyu/app/fuyu/src/offer.rs#L176-L208) | 文件格式相同，入口换成 `plugin.mjs`。市场已连接时也会先准备 Node。只有本地包未必能离线启动。[文件安装](../../../src/fuyu/app/market/src/market/putting.rs#L242-L269) |
| 第三方投稿 | **缺口**。目录要求 GitHub 仓库所有者匹配作者名，还核对提交和作者签名。没查到作者可用的新版投稿命令或完整审核流水线。[目录读取](../../../src/fuyu/app/market/src/market/index.rs#L144-L158) | 同样缺口。带 `runtime` 的条目把类型纳入作者签名。市场脚本生成官方条目。[作者核对](../../../src/fuyu/app/market/src/market/author.rs#L37-L56) · [签名核对](../../../src/fuyu/app/market/src/market/index.rs#L199-L208) · [官方脚本](../../../scripts/next/market.mjs#L105-L137) |
| 从市场安装 | 选已有版本，下载、解包，核对 id、版本、类型和平台后交内核。[核对](../../../src/fuyu/app/market/src/market/putting.rs#L302-L335) | 同一路径。正式安装 Node 插件前调 `prepare_node`。仅暂存包会提前返回。[安装分支](../../../src/fuyu/app/market/src/market/putting.rs#L153-L187) |
| 升级 | 同 id 更新要保持旧状态可读。内核先[让旧实例停止](../../../src/fuyu/app/kernel/src/install.rs#L398-L425)，再做[快照](../../../src/fuyu/app/kernel/src/install/snapshot.rs#L81-L125)。换运行类型须手动更新 | 同规则。等旧 Worker 退出。跨类型要自己兼容旧状态和文件格式。[等待退出](../../../src/fuyu/app/sandbox/src/sandbox.rs#L314-L321) · [选版](../../../src/fuyu/app/market/src/market/choose.rs#L67-L73) |
| 停用 | 通过插件开关停用。`stop` 做收尾。宿主清调用、订阅和可见项，保留已存数据。[停用](../../../src/fuyu/app/kernel/src/unit/cleanup.rs#L72-L111) | 同一开关。`stop` 同步收尾，`cx.signal` 中止，`onDispose` 倒序执行。[清理](../../../src/fuyu/sdk/node/runtime.mjs#L237-L251) |
| 卸载 | 在插件详情页可选保留数据或连数据移除。[卸载按钮](../../../src/fuyu/app/shell/settings/src/fresh/plugin_about.rs#L164-L179) | 选项相同。共享 Node 缓存单独管理，最后一份卸载后还要看运行、安装、回退占用。[缓存判断](../../../src/fuyu/app/market/src/market/runtime.rs#L28-L68) |

### 打包后怎么启动

- `build` 打印的是**目录**。`fuyu plugin` 只有 `new/check/build/dev/docs`。没查到把第三方目录直接封成 `.fuyu` 并投稿的子命令。手工包用单卷 ZIP，别用 ZIP64。压缩包最多 20 MiB，展开合计最多 100 MiB，最多 5000 项。Win 和 Mac 都可用「打开方式」选浮屿。用自己的作者名，`@fuyu/` 留给官方。[Win](../../../src/fuyu/app/packaging/windows/identity.mjs#L10-L26) · [Mac](../../../src/fuyu/app/packaging/mac/identity.mjs#L47-L59) · [文件接收](../../../src/fuyu/app/fuyu/src/app.rs#L194-L201) · [包限制](../../../src/fuyu/app/market/src/package/mod.rs#L20-L22) · [归档格式](../../../src/fuyu/app/market/src/package/entries.rs#L80-L95) · [解包](../../../src/fuyu/app/market/src/package/entries.rs#L132-L153) · [来源](../../../src/fuyu/app/kernel/src/source.rs#L64-L75)
- 内核按 `plugin.toml` 的 `runtime` 选唯一入口。代码包不能同时放两种入口。CLI 的 Cargo 清单兼容分支还会复制 `dist`。新 Node 项目用 `package.json` 和 `plugin.mjs`。没查到直接加载旧版整包、React 窗口或 DOM 的路径。[旧分支](../../../src/fuyu/sdk/cli/src/package.rs#L196-L209) · [入口核对](../../../src/fuyu/app/kernel/src/package.rs#L111-L142) · [新入口检查](../../../src/fuyu/sdk/cli/src/bundle.mjs#L53-L59)
- 设置窗口的[市场](../../../src/fuyu/app/shell/settings/src/fresh/market.rs#L281)标[所展示版本](../../../src/fuyu/app/market/src/market/shelf.rs#L69-L96)的类型，[已装列表](../../../src/fuyu/app/shell/settings/src/fresh/plugins/row.rs#L103)和[详情页](../../../src/fuyu/app/shell/settings/src/fresh/plugins/row.rs#L136)标本机类型，[更新卡片](../../../src/fuyu/app/shell/settings/src/fresh/plugin_about.rs#L91)标新版本的类型。都用灰色徽标显示「Rust 插件」或「Node 插件」。类型与作者是否官方分开看。
- 安装后先看启用状态和 `start_if`。写了多个启动条件时，命中一项即可。内核[按清单构造 `Launch`](../../../src/fuyu/app/kernel/src/unit/phase.rs#L107-L133)。Rust 进入 Wasm 执行器，Node 进入独立于主程序和 Rust 插件的进程。Worker 能调用默认导出的 `createRuntime`，用 [`turnJson`](../../../src/fuyu/app/sandbox/src/node/host.mjs#L118-L127) 收发消息。两边收同一套启动、绘制、输入、停止消息。[首次登记](../../../src/fuyu/app/kernel/src/install.rs#L342-L360) · [启动条件](../../../src/fuyu/app/kernel/src/needed.rs#L80-L97) · [分流](../../../src/fuyu/app/sandbox/src/sandbox.rs#L322-L347) · [Wasm](../../../src/fuyu/app/sandbox/src/serve/machine.rs#L218-L257) · [Node 入口](../../../src/fuyu/app/sandbox/src/node/host.mjs#L169-L189)

**Node 插件多一步。** [安装包不带 Node](../../../src/fuyu/app/packaging/README.md#L3)，首次安装 Node 插件时才需要准备官方运行时。市场安装和已连市场的文件安装先复用校验过的缓存，缺少时再下载。Win 和 Mac 各有 x64、arm64 条目。运行时归档和程序各核对 SHA-256，Mac 还查签名。市场不可用时文件安装可走内核本地分支，没查到它会代为下载。[准备入口](../../../src/fuyu/app/market/src/market/runtime.rs#L103-L124) · [文件分流](../../../src/fuyu/app/fuyu/src/engine.rs#L525-L541) · [平台](../../../src/fuyu/app/market/src/program/pins.rs#L64-L94) · [缓存](../../../src/fuyu/app/market/src/program/store.rs#L206-L242) · [包校验](../../../src/fuyu/app/market/src/program/download.rs#L29-L40) · [程序校验](../../../src/fuyu/app/market/src/program/extract.rs#L77-L88)

只有启动 Node 插件时才[拉起 Node 宿主](../../../src/fuyu/app/sandbox/src/node/mod.rs#L189-L226)。正常情况下多个 Node 插件共用进程，每个运行实例有自己的 Worker。最后一个实例退出，宿主通知进程退出。共享进程故障会中断同组 Node 实例。管理器可临时隔离，反复退出时暂停重启。别假设每个插件独占一个进程。[分组](../../../src/fuyu/app/sandbox/src/node/mod.rs#L229-L256) · [创建 Worker](../../../src/fuyu/app/sandbox/src/node/host.mjs#L223-L244) · [退出和故障](../../../src/fuyu/app/sandbox/src/node/host.rs#L160-L202)

**调试时注意两处差别。** `plugin dev` 把目录交给非安全模式的调试版，走 `Kernel::develop`。它不走市场安装。调试版初始可从 `FUYU_NODE_PATH` 读绝对路径，成功连接市场后会换用受管运行时。打包工具检查 `engines.node` 的基准是 26.13.1，运行时清单写的是 26.15.1。限定窄版本范围前先核对两处。[开发入口](../../../src/fuyu/app/kernel/src/source.rs#L208-L211) · [初始路径](../../../src/fuyu/app/sandbox/src/node/mod.rs#L136-L171) · [市场接管](../../../src/fuyu/app/fuyu/src/engine.rs#L223-L239) · [打包基准](../../../src/fuyu/sdk/cli/src/bundle.mjs#L8-L33) · [运行时清单](../../../src/fuyu/app/market/src/node/pins.json#L3-L8)

### 哪些数据还在

| 时机 | 主程序做什么 | 作者要做什么 |
|---|---|---|
| 平时 | 保存的状态和只留内存的内容各限 1 MiB。大数据用 `FsV1`（`fs/v1`）或 `DbV1`（`db/v1`）。[限制](../../../src/fuyu/app/kernel/src/unit/heard.rs#L234-L262) · [存储注册](../../../src/fuyu/app/fuyu/src/engine.rs#L276-L287) | 处理 `state_saved` 或 `stateSaved`。盘没写成就告诉用户。每份组件的配置和插件整份状态分开存 |
| 休眠与重启 | 没有可见页且没有工作时可收起。通常闲置 600 秒，标记为未打开时可短到 15 秒。再次启动会带回状态，补发仍可见的目标。[时限](../../../src/fuyu/app/kernel/src/limits.rs#L37-L45) · [判定](../../../src/fuyu/app/kernel/src/unit/pump.rs#L33-L48) · [休眠](../../../src/fuyu/app/kernel/src/unit/phase.rs#L725-L734) · [恢复](../../../src/fuyu/app/kernel/src/unit/phase.rs#L303-L320) | `start` 可能再来。重新订阅，别重复建立常驻任务。单个插件在 10 分钟内累计 3 次被归因的故障会停用。[故障处理](../../../src/fuyu/app/kernel/src/unit/phase.rs#L409-L459) |
| 升级失败 | 快照保存数据、设置和状态，跳过声明的缓存。试启动时只试画岛页。失败会尝试恢复，恢复失败则阻止继续切换。[快照内容](../../../src/fuyu/app/kernel/src/install/snapshot.rs#L81-L125) · [试画范围](../../../src/fuyu/app/kernel/src/unit/phase.rs#L324-L344) · [恢复失败](../../../src/fuyu/app/kernel/src/install.rs#L561-L589) | 别把窗口、组件和设置都当作已试画。快照不能撤销对外操作。换语言实现也要能读回原数据 |
| 停用 | 正常停止给 2 秒收尾。取消在途调用，清临时内存和宿主管的资源，撤窗口和组件画面。[停止](../../../src/fuyu/app/kernel/src/unit/phase.rs#L491-L509) · [清理](../../../src/fuyu/app/kernel/src/unit/cleanup.rs#L10-L65) · [撤界面](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L153-L170) | 重要改动及时保存。崩溃时别依赖最后一次 `stop`。停用不会替另一家导入数据 |
| 卸载 | 两种方式都移除包和录像。保留数据时留下数据目录、设置、状态和快照。彻底移除还清这些目录、快捷键和插件日志。[开关与卸载](../../../src/fuyu/app/shell/settings/src/desk.rs#L588-L604) · [内核删除范围](../../../src/fuyu/app/kernel/src/install.rs#L717-L768) | 要交给另一家，先完成导出和确认。没查到宿主会替插件删除它写到外面的业务文件 |

### 还有哪些事待定

- 系统为 Dock 留空的范围和同边冲突的处理办法待定。现有 `edge` 只按工作区摆窗。
- 任务栏位置、服务提供者和界面替换要在哪个窗口让用户选，待定。三处已有的候选规则不同。
- 第三方投稿走哪个入口、由谁跑审核，待定。文件安装、作者签名核对和官方目录生成各自解决一部分。
