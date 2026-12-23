# SDK 更新日志

npm 包 `fuyu-plugin`（SDK、命令行工具、测试宿主）和 `create-fuyu-plugin`（脚手架）每个版本给插件作者带来了什么，最新的在最前。两个包的版本号始终相同。发布步骤见 [发布插件 SDK](../architecture/plugins/sdk-release.md)。

2026-11 之前的旧版插件用的是这两个包的 0.x，停在 0.7.0，不再更新；它的更新日志随旧版文档删掉了，旧插件改写见 [从旧版插件迁移](migrate-from-v2.md)。

## 下一版

- `fuyu.countdown/v1`（要官方倒数日插件 1.5.0）：条目多了可选字段 `repeatRule`，每月重复是 `{ every: "month" }`，每周重复是 `{ every: "week", weekdays: [1, 5] }`（0 是周日）。`repeat` 仍然只表示每年重复；`effectiveDate` 和 `daysLeft` 已经是下一次的，只用这两个字段的插件不用改。
- `ctx.mcp.tool()`（要浮屿 0.4.2-beta.1）：装进来的插件登记的工具现在真的会出现在 AI 代理的工具列表里，以前只有内置代码登记的才列得出。第三方插件（含开发中的）的工具默认关，用户在设置 → 本机接口里逐个打开，官方插件的默认开；代理看到的说明前面带插件名和 id，控制字符会去掉。`inputSchema` 的上限从 16000 字降到 6000 字，参数名和可选值里不能有看不见的字符，不合要求的工具不登记，错误写在日志里。处理函数多了可选的第二个参数 `{ signal }`，代理取消、超时或插件停用时触发。见 [服务、接缝与插槽参考](services-and-slots.md)「八、给 AI 代理提供工具」。
- 开发工具认得跑在工作线程和独立进程里的插件（要浮屿 0.4.2-beta.1）：`fuyu-plugin reload` 和 `dev-mcp` 的 `reload` 在新代码起来后返回成功，以前等满时间后说没有及时报告；`diag` 不再停在 `loading`；`logs` 里有插件的 `console`、`ctx.logger` 输出和报错；`emit`、`trigger` 送得到插件在听的事件。见 [调试插件](debugging.md)。
- `ctx.uri.onOpen()`（要浮屿 0.4.2-beta.1）：跑在工作线程或独立进程里的插件现在收得到深链，以前浮屿会说插件没有处理。停用的插件不会被链接启用，休眠的插件只有写了对应 `uri:` 激活条件才会被叫起来。
- `fuyu-plugin/ui` 新组件 `Surface`（要浮屿 0.4.1-beta.2）：带现成外观的容器，四种预设 `card`（普通卡片）、`frosted`（磨砂玻璃）、`glass`（液态玻璃）、`outline`（描边），跟着深浅色走，系统降低透明度或不支持背景模糊时换成看得清的底。用 `--fuyu-surface-background`、`-border`、`-radius`、`-shadow`、`-padding` 改外观，`id`、`ref`、`data-*`、`aria-*` 会转到元素上，不用它也照常自己画。见 [服务、接缝与插槽参考](services-and-slots.md#容器预设surface)。
- 手动安装且未信任的插件（随下一个浮屿版本）：用户信任它之前，浮屿不加载它的界面，只运行宿主代码；安装确认、插件列表和详情里都会写明「信任后才加载界面」。`npm run dev` 从文件夹加载的插件、市场里的插件、验过签名的安装包不受影响。`market/v1` 安装方法里的 `trusted` 参数不再生效，信任只能由用户在系统确认框里给。见 [清单和安装包](package.md#手动安装的插件受限运行)。
- `agents/v1`（随下一个浮屿版本）：`sessions` 里每个会话的 `title`、`cwd`、`lastReply` 现在要 `"agents:transcript"` 授权才给，没有时为 `null`，不报错；用到它们的插件请声明该权限、让用户在插件详情里打开。见 [服务、接缝与插槽参考](services-and-slots.md)。
- 设置表单的字段可以写 `"localOnly": true`（要浮屿 0.4.1-beta.1）：这个值只属于这台电脑，配置包和设备同步不带走，导入时提醒用户重新填。路径、命令、程序位置和 `format` 为 `file` / `folder` 的字段不写也不带走；服务器地址会跟着走，用户在新电脑上已经存过密钥时要他确认才换。见 [服务、接缝与插槽参考](services-and-slots.md)「设置表单」。
- `commands/v1`（随下一个浮屿版本）：`setKeybinding` 只给浮屿自己的窗口用，插件调用回 `forbidden`，改快捷键请让用户在设置里改；手动安装、未信任的插件调 `run`、`view`、`action`、`closeView` 和 `intents/v1` 的 `dispatch` 只能用自己的命令和视图，别的插件的回 `forbidden`（`closeView` 回 `{ closed: false }`），也不能订阅 `viewUpdated`。所有插件的 `closeView` 只关得了自己打开的视图和自己命令的视图，别的回 `{ closed: false }`。从官方市场装的插件其余用法不变。见 [服务、接缝与插槽参考](services-and-slots.md)。
- `plugin-windows/v1`（随下一个浮屿版本）：`setRules` 只给浮屿自己的窗口用，插件调用回 `forbidden`；插件调 `list` 只列自己的窗口，`getRules` 查别的插件回 `forbidden`；`changed` 事件多了 `plugin`，`items` 只有这个插件的窗口，只发给这个插件和浮屿自己的窗口。
- 服务事件（随下一个浮屿版本）：只发给订阅了它的插件，用 `ctx.services.get(…).on(…)` 或 `useServiceEvent` 的不用改。宿主代码不能再用 `ctx.on` / `ctx.emit` 直接碰 `service:` 开头的内部事件名，会回 `forbidden`。
- `ctx.windows` 多屏混合缩放坐标空间（Windows）：以主显示器为根、沿物理邻接边把各屏逻辑矩形互不相交地拼接，共享整条边的屏之间跨屏拖动坐标连续不跳、逻辑空隙坐标钳进最近屏物理边界，且宿主保持插件设定的逻辑宽高（系统因 DPI 切换引起的缩放不改写逻辑尺寸）；单屏、同缩放多屏与 macOS 保持与旧版逐像素一致。跨屏定位优先传 `displayId` / `anchor`，不要直接把 `system-control/v1` `displays()` 的物理原点除以 `scaleFactor` 当作 `ctx.windows` 坐标。见 [服务、接缝与插槽参考](services-and-slots.md#十一独立窗口ctxwindows)。
- `fuyu-plugin check` 新增告警 `undeclared-seam`：代码里用 `ctx.inject` 取了 `search.sources`、`translator.engines` 这类内置扩展点，`package.json` 的 `fuyu.inject` 却没写。内置扩展点只在主插件宿主里有，没写的插件会先在 Worker 里启动，再被搬到主宿主重启。写进 `fuyu.inject`（`optional` 或 `required`）即可；用扩展点的插件不要同时写 `fuyu.isolation: "process"`。见 [报错编号](errors.md#undeclared-seam)。
- `fuyu.isolation` 和扩展点的关系（浮屿 0.3.18-beta.1 起）：`fuyu.inject` 里写了扩展点的第三方插件留在主宿主，不进 Worker 故障池；重计算的插件用 `"isolation": "process"` 跑在独立 Node 子进程。独立进程和受限进程里够不到扩展点。见 [清单和安装包](package.md) 的 `isolation` 一行和 [服务、接缝与插槽参考](services-and-slots.md) 的扩展接缝一节。
- 诊断码 `service-restricted`、`service-out-of-reach`：插件在等的服务在受限运行里不开放，或服务只在主宿主里、这个受限或独立进程插件注入不到。写法见 [调试插件](debugging.md) 的诊断码表。这两个码随下一个浮屿版本出现，0.3.18-beta.1 里没有。
- 联网（浮屿 0.3.18-beta.1 起）：第三方插件只能访问 `fuyu.network` 声明的域名，手动安装且未信任的插件也一样；官方插件不受这道拦截。见 [清单和安装包](package.md) 的 `network` 一行。
- 托盘卡片（要浮屿 0.3.18-beta.1）：新插槽 `tray-menu.card/v1`（只在 `fuyu.slots` 声明）和宿主代码的 `ctx.tray.card.set(卡片)` / `.clear()`（`fuyu.inject` 写 `tray`），在托盘卡片里放一张 `status`、`list` 或 `controls` 状态卡片，字段名和手机卡片一致，按钮运行自己的命令；用户在设置里逐个打开，默认不显示。类型 `TrayCard` 等从 `fuyu-plugin` 导入；测试宿主多了 `trayCard()`。见 [服务、接缝与插槽参考](services-and-slots.md#十二托盘卡片ctxtraytray-menucardv1)。
- `messages/v1` 的 `notify` 和 `reminders/v1` 的 `push`（要浮屿 0.3.18-beta.1）：用户把岛关掉时改发系统通知，标题前加插件名，以前 `notify` 的直接丢掉；`layout: "inline"` 又不带按钮的短提示仍只在岛上显示。写法不变，`shown` 说的是真的显示了没有。两个服务 10 秒内说同样的话只留一条。见 [服务、接缝与插槽参考](services-and-slots.md)。
- 宿主代码里的 `ctx.settings.open()`（要浮屿 0.3.18-beta.1）：用户把岛关掉时也能打开；独立进程（`fuyu.isolation: "process"`）里的插件在没打开时会收到错误，以前一律当成功。见 [服务、接缝与插槽参考](services-and-slots.md)「四、打开自己的设置」。
- `ctx.island.open(page?)` / `openBuiltin(target)`（要浮屿 0.3.18-beta.1）：用户把岛关掉时也能打开页面，浮屿临时把岛建起来；同一插件一分钟最多 3 次，超过回 `rate-limited`。插件从休眠里被唤醒后立刻打开自己的页面，岛会等页面注册完。见 [服务、接缝与插槽参考](services-and-slots.md)「五、打开自己的岛页面、收起岛」。
- `approvals/v1` 新方法 `attend({ attending })`（要浮屿 0.3.18-beta.1）：能代用户审批的插件用它说明「现在有没有人能处理」。用户关掉岛窗口后，没有插件这样说时审批立刻交回终端。见 [服务、接缝与插槽参考](services-and-slots.md)。
- `fuyu-plugin check` 的 `engines-too-low` 多认两样：`fuyu.activation` 的 `extends:` 条件和宿主代码里的 `ctx.lifecycle`，都要浮屿 0.3.18-beta.1。更老的浮屿会拒收写了 `extends:` 的清单；读 `ctx.lifecycle` 会抛错，`?.` 和 `typeof` 挡不住。
- `fuyu-plugin stats [文件夹或插件]`：看已上架插件的安装量、每个版本的下载量和占比；给了用户发来的错误记录（`--reports`）时再数错误。见 [命令行](cli.md#stats)。
- 插件名规则收紧：`@` 后面和 `/` 后面两段各最多 127 个字符，只能用小写字母、数字、`-`、`.`、`_`，不能以 `.` 结尾，也不能再用 `~`。浮屿按这个名字建数据文件夹，以前不合规的名字能过 `check`，装上后却建不出文件夹。VS Code 扩展里的清单提示用同一条规则。报错编号是 `name`，见 [报错编号](errors.md#name)。
- `fuyu-plugin check` 新增错误 `package`：`pack` 打不出安装包的问题（例如文件太大）在 `check` 时就报出来。见 [报错编号](errors.md#package)。
- `fuyu-plugin dev --clean` 只删开发登记，不再动从市场或文件装的同名插件；没有开发登记时会说明。`dev` 重新构建失败时打出文件和行号。
- 命令行报错更清楚：选项值写错时点名是哪个选项，退出码是 2（以前是 1）；没装 git、不在 git 仓库里、还没有提交，分开说明；Node 太旧时说明要 22.15 以上。
- 带 BOM 的 `package.json` 能正常读，`upgrade` 改写时保留原来的缩进；`package.json` 里是 `null` 或数组时，各命令都报「must hold a JSON object」。
- 测试版渠道：版本号带预发布标记（`1.3.0-beta.1`）的版本，用户可以在插件详情里按插件订阅；不订阅的用户不受影响。见 [发布插件](publish.md#预发布版和旧版浮屿)。
- `fuyu-plugin/testing` 新增 `renderSlot(窗口入口, 选项)`：按浮屿窗口的装法跑窗口代码，把它注册的插槽组件画进 jsdom，测试里能查 DOM、点按钮、填输入框；给了 `createTestHost()` 的宿主时，`ctx.host.call` 和 `ctx.host.on` 连着真的宿主代码，不给时用 `calls` 回答。要在插件项目里装 `jsdom`。见 [测试插件](testing.md#测窗口组件)。
- `fuyu-plugin preview --host`：在 `--watch` 之上，本机起一个只有假服务的插件宿主跑宿主部分，插件界面的 `ctx.host.call`、`ctx.host.on` 连着它；宿主要的服务由示例数据的 `services` 回答。见 [命令行](cli.md#preview)。
- `preview` 和 `shots --matrix` 也画插件的独立窗口（`plugin-window.view/v1`，入口 `fuyu.client["plugin-window"]`），每个视图一个带标题条的小窗口。
- 桌面组件（要浮屿 0.3.17-beta.6）：`desktop.widget/v1` 多了 `defaultDimensions`（新加卡片的初始尺寸）和 `defaultAnchor`（第一次停靠的位置）；组件 props 多了 `x`、`y`、`locked` 和 `requestBounds({ x?, y?, width?, height? })`，插件可以改自己的位置和尺寸，要在 `fuyu.permissions` 写新权限 `"desktop:bounds"`。卡片之间不会重叠，落点压到别的卡片时浮屿挪到最近的空位。见 [服务、接缝与插槽参考](services-and-slots.md)。
- `clipboard/v1`（随下一个浮屿版本）：`history` 和 `image` 要在 `fuyu.permissions` 声明新权限 `"clipboard:read"`，并由用户在插件详情打开「读取剪贴板历史」；`pasteText` 要声明并打开 `"computer:control"`。没声明回 `permission-undeclared`，没打开回 `forbidden`，`error.data.permission` 写明缺哪个；`copyText` 不变。手动安装、未信任的插件不能读剪贴板历史，也不能用 `file-shelf/v1`。
- `search/v1`（随下一个浮屿版本）：`catalog` 只给声明了 `"clipboard:read"` 且用户已打开的插件带剪贴板条目，`run` 剪贴板条目同样要这个授权；手动安装、未信任的插件用 `run` 只能跑自己的命令；接管 `search.sources/v1` 的插件也要这个授权才读得到剪贴板来源。

## 2.4.0

- `create-fuyu-plugin` 先问从哪个模板开始（输编号或名字，回车用 `island`），`--template <名字>` 照旧跳过提问。新模板 `command`（统一搜索里的命令视图：列表、详情和表单）、`search-source`（往统一搜索里加一组结果）、`clipboard-action`（剪贴板面板和划词动作条里的动作）、`desktop-widget`（桌面组件，`engines.fuyu` 是 `>=0.3.17-beta.1`）；除 `desktop-widget` 外都带示例测试，生成出来就能过 `npm run check` 和 `npm test`。编程接口 `TEMPLATE_SPECS`。见 [从零做一个插件](first-plugin.md#建项目)。
- `island` 模板的界面文字改为跟着 `ctx.locale` 切换（用户在浮屿设置里换语言，界面马上跟着变），不再在模块顶层读 `navigator.language`；样式用全套设计令牌。老项目照 [从零做一个插件](first-plugin.md#第二步岛上的页面) 里的 `src/text.ts` 改。
- 命令能打开视图（要浮屿 0.3.17-beta.6）：`fuyu.commands` 的条目多了 `mode: "view"`、`fallback`、`keywords`；宿主代码用 `ctx.commands.view(命令 id, 提供视图)` 返回 `list`、`grid`、`detail` 或 `form` 视图，由浮屿画在统一搜索里，`ctx.commands.onAction` 接动作，`ctx.commands.update(viewId, 改动)` 改正在显示的视图。老版本浮屿没有这三个方法，用前判断 `typeof ctx.commands.view === "function"`。视图类型（`CommandView` 等）和常量（`COMMAND_VIEW_TYPES`、`COMMAND_VIEW_LIMITS` 等）从 `fuyu-plugin/services` 导入，`commands/v1` 多了 `view()`、`action()`。`fuyu-plugin check` 对不上时告警 `command-view-missing`、`command-view-mode`。协议见 [命令的声明式视图](../architecture/plugins/command-views.md)。
- `fuyu-plugin/ui` 多了弹层 `Popover`、菜单 `Menu`、对话框 `Dialog`、提示 `Toast`（和 `useToast()`）、标签页 `Tabs`、多行输入 `Textarea`、滑块 `Slider`、复选框 `Checkbox`，以及把内容画到插槽外面、窗口最上层的 `FuyuPortal`。见 [服务、接缝与插槽参考](services-and-slots.md)「九、界面组件」。
- 每个插槽的组件 props 有了类型：`fuyu-plugin` 导出 `IslandPageSlotProps`、`IslandWidgetSlotProps`、`DesktopWidgetSlotProps` 等 `XxxSlotProps`，`ctx.slots.add("<插槽>", …)` 按插槽名检查组件的 props。页头按钮、刘海提醒、通知横条、收起条整行、贴边竖条、岛上浮层这六个插槽补了说明和示例。见 [服务、接缝与插槽参考](services-and-slots.md)「插槽组件拿到的 props」。
- 新的高风险能力要在清单里声明权限：新字段 `fuyu.permissions`，写 `approvals:*`、`system:*`、`pointer:*`、`computer:*` 以及下面实验接口的权限；写权限要同时写对应的读权限（`check` 报 `permission-requires`）。大多数权限装好后默认关，要用户在插件详情里打开。浮屿的安装确认和插件详情按 `fuyu.inject` 和 `fuyu.permissions` 列出插件「能看到」「能替你操作」什么。`fuyu-plugin check` 新增 `*-inject`、`*-permission` 一组报错和告警，`fuyu.replaces` 写了安全核心服务时报 `non-replaceable`。见 [package.json 清单](package.md) 和 [报错编号](errors.md)。
- 新服务（括号里是从哪版浮屿起有，`engines.fuyu` 要跟上，`check` 会核对）：
  - `approvals/v1`（`approvalsV1`，0.3.17-beta.1）：AI 代理的待审批队列，`decide()` 代为允许或拒绝，`submit()` 替没有审批钩子的代理在岛上弹审批卡片。权限 `approvals:read`、`approvals:decide`、`approvals:submit`。
  - `system-control/v1`（`systemControlV1`，0.3.17-beta.1）：读写音量、输出设备、亮度、防休眠，启动应用和清理内存占用大的应用，只给宿主代码。权限 `system:read` 加 `system:audio` / `display` / `power` / `apps`。
  - `agents.control/v1`、`agents.transcript/v1`（`agentsControlV1`、`agentsTranscriptV1`，0.3.17-beta.2）：给 AI 代理会话发消息、增量读会话记录；新接缝 `agents.controls`（`ctx.agentControls.register`）给某家代理加控制适配器。
  - 读官方插件的数据（只读，建议写进 `fuyu.inject.optional`）：`fuyu.weather/v1`（0.3.17-beta.1），`fuyu.countdown/v1`、`fuyu.pomodoro/v1`、`fuyu.stock/v1`、`fuyu.world-clock/v1`（0.3.17-beta.3）。
  - `pointer-monitor/v1`（`pointerMonitorV1`，0.3.17-beta.4）：鼠标进出屏幕热区、节流的鼠标坐标（不含键盘），密码框、锁屏时自动暂停。权限 `pointer:region`、`pointer:global`。
  - `appearance/v1`（`appearanceV1`，0.3.17-beta.5）：岛的水母画风。
  - `computer-control/v1`（`computerControlV1`，0.3.17-beta.6）：列窗口、读窗口的无障碍树、截窗口图，`act()` 点按和输入。权限 `computer:read`、`computer:control`，手动安装的插件拿不到。
  - `fuyu.mobile/v1`、`mobile-grants/v1`（0.3.17-beta.6）和清单字段 `fuyu.mobile`：把插件的面板放到已配对的手机上。

  各服务的方法和事件见 [服务、接缝与插槽参考](services-and-slots.md)，版本见 [各接口从哪版浮屿开始有](services-and-slots.md#各接口从哪版浮屿开始有)。
- 实验接口（要浮屿 0.3.17-beta.6，名字写进 `fuyu.experimental` 才能用，只能在开发模式加载，市场暂不收）：`selection/v1`（`selectionV1`，读前台应用里选中的文字，权限 `selection:read`）、`windows.manage/v1`（`windowsManageV1`，列出、聚焦、移动、缩放、贴靠别的应用的窗口，`SNAP_LAYOUTS`，权限 `windows:read`、`windows:write`）、`notifications/v1`（`notificationsV1`，发带按钮的系统通知，权限 `notifications:show`），以及 `ctx` 成员 `uri`：`fuyu://plugin/<作用域>/<名字>/<路径>` 深链交给插件，`ctx.uri.onOpen` 接收（类型 `PluginUriOpenEvent`）。`fuyu.activation` 也多了三种实验条件：`event:<服务>/v<n>#<事件>`、`uri:<路径>` 或 `uri:*`、`cron:<5 段 cron>`（本地时间）；`check` 的 `activation-event`、`activation-uri` 提醒漏写的 `inject`。插槽 `settings.layout/v1`（换设置窗口的整体布局，0.3.17-beta.3）也是实验接口。见 [服务、接缝与插槽参考](services-and-slots.md) 和 [package.json 清单](package.md#什么时候启动activation)。
- 桌面组件：新插槽 `desktop.widget/v1`（0.3.17-beta.1），组件放在桌面上，能多开、自由拉伸、选卡片或透明无框外观、带每张卡自己的配置；清单新字段 `fuyu.kind`（`island`、`desktop-widget`、`hybrid`，决定市场里归到哪一栏）和 `fuyu.desktopWidgets`（`defaultSize`、`resizable`、`supportsFrameless`、`lockChrome`）。`ctx.windows` 的 `create`、`update` 多了 `layer: "desktop"`，把独立窗口放在壁纸之上、普通窗口之下。见 [服务、接缝与插槽参考](services-and-slots.md) 和 [package.json 清单](package.md)。
- 剪贴板：`clipboard/v1` 多了 `captured` 事件（每次新复制时发，只说是什么、多大、从哪个应用来，不带内容），`history({ images: true })` 连图片一起列，新方法 `image()` 取缩略图或原图，每条多了 `kind` 和 `masked`（浮屿认出的密码、验证码）；剪贴板动作的注册项多了 `kinds`，写上 `"image"`、`"file"` 就能处理图片和文件，不写还是只处理文字。`fuyu-plugin trigger clipboard-captured` 能发这个事件。`file-shelf/v1` 多了 `drag()`，从岛上把文件拖出去。
- 设计令牌：`fuyu-plugin/protocol` 新导出 `PLUGIN_THEME_TOKENS` 和 `pluginTokensCss()`，主题变量共 14 个，新加 `--fuyu-plugin-success`、`--fuyu-plugin-info`。见 [插槽主题变量](services-and-slots.md#插槽主题变量slot_theme)。
- 改了行为：`plugin-config/v1` 只能读写调用方自己的配置，`changed` 事件只发给配置变了的那个插件（以前能读到别的插件的配置）。
- 修复：`fuyu-plugin dev` 在 Mac 上不再因为文件时间变了却没改内容而反复重新构建，编辑器原子保存 `package.json` 后也还在监视；`dev` 构建的 source map 指向 `src/`，VS Code 能直接在 `src/host.ts` 上打断点；`dev --inspect` 在 Node 26 下也能打开调试口（要新版浮屿）；打包检查把 `.class` 文件也当成编译过的代码拒收。

## 2.3.0

- AI 跟得上 SDK 的版本：`create-fuyu-plugin` 新项目的 `AGENTS.md` 顶上有一段受管区块（`<!-- BEGIN:fuyu-plugin-agent-rules -->` 到 `END`），只写要点和指向 `node_modules/fuyu-plugin/docs/` 的路径；`fuyu-plugin dev` 启动时、`check` 跑完后发现区块缺失或和装的 SDK 不一样就写回，区块外不动，老项目的 `AGENTS.md` 在末尾追加一段，没有 `AGENTS.md` 的不新建。`CLAUDE.md` 只剩 `@AGENTS.md`，新加只引用它的 `GEMINI.md`。编程接口 `agentRules`、`syncAgentRules`、`agentDocsPath`。见 [命令行](cli.md#agentsmd-里的受管区块)。
- 报错带编号、修法和文档：`fuyu-plugin` 报的每条错误和告警末尾的编号（如 `[engines]`）有了固定的规则和一页 [报错编号](errors.md)；同一编号第一次出现时下面跟 `fix:`（英文修法）和 `docs:`（那一节的网址），`check --json` 的每条多了 `fix`、`docs`。编程接口 `ISSUE_CODES`、`explainIssue`、`issueDocsUrl`。
- `create-fuyu-plugin` 新建项目的 `engines.fuyu` 改成 `>=0.3.11`（第 3 版插件平台对所有人默认打开的那一版）。以前写的 `>=0.4.0` 现在没有一版浮屿满足，打包上架后谁都装不上，而 `dev` 时浮屿不查开发中插件的 `engines`，开发时看不出来；用 2.2.0 及更早的脚手架建的项目请把 `package.json` 里的 `engines.fuyu` 改成 `>=0.3.11`。`fuyu-plugin check` 在 `engines.fuyu` 连它知道的最新浮屿（打包 SDK 时浮屿的版本号）都不包括时报 `engines`。见 [package.json 清单](package.md)。
- `create-fuyu-plugin` 新项目的 `AGENTS.md` 和 `.claude/skills/fuyu-plugin/SKILL.md` 让 AI 在 `npm run dev` 之后读插件日志（`logs`）、看存的数据（`data`），参考文档的表里加上 [调试插件](debugging.md)；它多了两节：用单独一份数据开发、在 Mac 上用 `ssh -L` 调另一台电脑上的浮屿。npm 包页的 README 列出全部命令。
- 新命令 `fuyu-plugin data`：列出浮屿为插件存的数据文件夹、设置（`config.json`）和密钥的名字（不打值）；`--reset` 把开发中的插件关掉、清空数据和设置、再打开，回到刚装好的样子。编程接口 `inspectPluginData`、`resetPluginData`、`pluginDataFolder`，类型 `PluginDataReport`。见 [命令行](cli.md#data)。
- `fuyu-plugin dev` 在终端里实时打出浮屿那边插件的日志、报错和状态（要新版浮屿）；新的 `--inspect` 打开插件进程的 Node 调试口，用 Chrome 或 VS Code 打断点。新命令 `fuyu-plugin logs [--follow]` 读同一份日志。新版浮屿在 `dev` 重新构建后自动重新加载插件，以前要关开一次或重启浮屿。编程接口 `devLogFile`、`readDevLog`、`followDevLog`、`formatRecord`、`openInspector`，类型 `DevLogRecord`。见 [调试插件](debugging.md)。 窗口部分的 `console.*`、没接住的错误和窗口代码加载失败也进这份日志，带窗口名（`DevLogRecord` 多了 `window`，`error` 多了 `source`）。
- 插件自己提供的服务，名字要以包名的作用域开头：`@someone/fuyu-weather` 只能在 `fuyu.provides` 里写 `someone.<名字>/v<N>`（如 `someone.weather/v1`），不带作用域的包不能提供服务。`fuyu-plugin check` 对不合规的报 `service-scope` 并给出该叫什么；替换内置服务照旧写在 `replaces` 里，不查作用域。市场上现有的插件都没有提供服务，不受影响。见 [package.json 清单](package.md)。
- `fuyu-plugin check` 认的 `inject` 名单（`ctx` 上的成员和 8 个扩展接缝）改为直接取自 `fuyu-plugin/protocol` 的 `INJECTABLE`，和浮屿宿主同一份，不会再漏。
- 新命令 `fuyu-plugin diag [文件夹或插件名]`：插件为什么没启动。缺哪个服务、由哪个插件提供、提供方是停用了还是没启动（附原因）还是自己也在等、没装时市场里有没有，`engines` 不满足、清单或配置不合格、权限被拒，每条一个固定编号（如 `service-provider-failed`）和修法，再列出它依赖谁、谁依赖它；`--all`、`--json`、`--locale zh-CN`。要新版浮屿：登记着开发中的插件时浮屿把全部插件的诊断写到 `dev-logs/diagnosis.json`，开发日志多了 `kind: "diagnosis"` 一行，`dev` 终端里显示原因和修法；浮屿设置的插件详情多了「诊断」页。编程接口 `readDiagnosis`、`DIAGNOSIS`、`explainProblem`，类型 `PluginDiagnosis`、`DiagnosisProblem`；`fuyu-plugin/host` 的 `startHost()` 返回的宿主多了 `diagnose()`。见 [调试插件](debugging.md#插件为什么没启动)。
- 命令能出现在岛的右键菜单和托盘卡片里：`fuyu.commands` 的条目加 `"menus": ["island"]`，这条命令就列在岛折叠条的右键菜单里，排在「整理」上面，点了执行。写 `"tray"` 列在托盘卡片里（最多 8 条），两处都要就写 `["island", "tray"]`；写别的 `check` 报错；`commands/v1` 的 `list()` 条目带 `menus`（类型 `CommandItem.menus`）。见 [package.json 清单](package.md)。
- 新接口 `fuyu-plugin/ui`：浮屿自己的按钮、列表行、开关、输入框、下拉框、分段选择、空状态和加载中，窗口代码直接用，和 React 一样共用一份、不进插件包，市场照收用它的插件。不用写进 `fuyu.experimental`，写了 `"ui/v1"` 的 `check` 提醒 `not-experimental`；`preview`、`shots` 和试用包会把组件和样式一起打进页面。见 [服务、接缝与插槽参考](services-and-slots.md)「九、界面组件」。
- `build()` 的返回值多了 `sharedModules`：窗口代码用到的共享模块。
- `fuyu-plugin/ui`：`Button` 多了 `ariaLabel`、`pressed`（开关式按钮），`TextInput` 多了 `ariaLabel`、`onCompositionStart`、`onCompositionEnd`，`onChange` 的第二个参数 `{ composing }` 说输入法还在不在选字；`Switch` 的长标签会折行。
- 新服务 `system-context/v1`（导出 `systemContextV1`）：`snapshot()` 读前台应用（只给程序名）、空闲、锁屏、电源、网络和显示器的当前状态，事件在它们变化和电脑醒来时发；醒来的 `sleep` 事件带 `since`，是睡前最后一次看到电脑醒着的时刻。不用写进 `fuyu.experimental`，市场照收。见 [服务、接缝与插槽参考](services-and-slots.md)。
- 新服务 `accounts/v1`（导出 `accountsV1`）：宿主代码用系统浏览器登录用户在某个网站的账号（授权码加 PKCE），凭据留在系统凭据里不交给插件，调接口用 `request()` 由浮屿带上授权发出去。用到的主机都写进 `fuyu.network`，`check` 在 `fuyu.network` 是空的时候提醒 `accounts-network`。它还没在真实服务上验证过，欢迎反馈。见 [服务、接缝与插槽参考](services-and-slots.md)「十、登录账号」。
- 插件独立窗口转正：宿主代码用 `ctx.windows` 打开窗口、窗口代码往 `plugin-window.view/v1` 插槽放内容，不用再在 `fuyu.experimental` 里写 `"windows/v1"`，市场照收；`plugin-windows/v1` 的护栏规则照旧。见 [服务、接缝与插槽参考](services-and-slots.md)。
- `fuyu-plugin check` 遇到 `fuyu.experimental` 里写了已经不是实验接口的名字（如 `accounts/v1`、`ui/v1`、`system-context/v1`、`windows/v1`、正式的插槽）时提醒 `not-experimental`，让你删掉：市场不收 `fuyu.experimental` 不为空的版本。
- `fuyu-plugin preview` 能看设置分节和提醒了：设置入口（`fuyu.client.settings`）和岛上入口共用一份 `shots/sample.ts`，设置分节画在浮屿自己样式的插件详情弹窗里、能点，提醒（`island.alert/v1`）和通知横条（`island.notice/v1`）画在收起条上；页面上的开关多了一组宽 / 窄（展开页 792 / 480，详情弹窗 720 / 532），和深浅、中英一起作用于整块。新的 `fuyu-plugin shots --matrix` 把这一整块按深浅 × 中英 × 宽窄截 8 张到 `build/shots-matrix/`，查溢出用，不碰 `screenshots/` 和封面。编程接口 `shotsMatrix`、`planMatrix`，`bundleShots` 多了 `settings` 和 `preview`、`matrix` 两种模式。见 [截图和封面](screenshots.md#外观矩阵)。
- 新命令 `fuyu-plugin test` 和新入口 `fuyu-plugin/testing`：`test` 把插件构建到 `build/test/`、用 esbuild 编译 `tests/` 下的测试（TypeScript 也行）、交给 Node 自带的测试运行器；测试里 `createTestHost()` 在进程里起一个真的插件宿主、装上这次构建，网络（`host.fetch`）、`ctx` 计时器的时钟（`host.clock`）、钥匙串、独立窗口、活动和通知换成假的，`await host.idle()` 等异步收尾，`expectStatus`、`expectPublished`、`expectCalled`、`expectNotified` 失败时说清插件在等什么、发过什么。另导出 `test`、`describe`、`assert`，写测试不用装 `@types/node`。`create-fuyu-plugin` 新项目带示例测试 `tests/host.test.ts` 和 `npm test`。`startHost` 多了 `clock` 选项。见 [测试插件](testing.md)。
- 运行时调试台（要新版浮屿）：新命令 `fuyu-plugin call <服务.方法> --json <参数>` 以开发中的插件的身份调服务并打出返回值或错误码；`fuyu-plugin emit <服务.事件> --data <json>` 把服务事件只发给这个插件的宿主代码；`fuyu-plugin trigger <场景>` 发浮屿真会发的事件（Agent 会话变化、换前台应用、空闲、锁屏、睡眠、电量、网络、显示器、计时到点、待办、播放、日历、消息通知和通知按钮、活动按钮）带示例数据，`--set path=value` 改字段，`--list` 列场景并标出插件在听的。只对 `source: dev` 的插件有效，浮屿登记着开发中的插件时才在 127.0.0.1 上开口子，令牌在 `dev-logs/console.json`。浮屿还给开发中的插件记下每次服务调用（调用方、服务.方法、耗时、成败、参数摘要），开发日志多了 `kind: "call"`，`dev --calls`、`logs --calls` 才打出来。见 [调试插件](debugging.md#手动触发事件和调服务)。
- 新入口 `fuyu-plugin/eslint`：模板里禁裸计时器、`addEventListener`、自己注入样式的规则做成 ESLint 插件（`fuyu/no-unmanaged-timer`、`fuyu/no-unmanaged-listener`、`fuyu/no-injected-style`，报错，`tests/` 和 `*.test.*` 不管），另加 `fuyu/review-sensitive`：审核会标黄的 `eval`、`child_process`、`vm`、主目录、非字面量 `import()` 等写代码时就警告；名单和审核扫描是同一份。`...fuyu.configs.recommended` 一行接入，ESLint 仍是作者项目自己的开发依赖。`create-fuyu-plugin` 新项目的 `eslint.config.mjs` 改用它，老项目照着改就能跟着 SDK 拿到新规则。新项目另带 `.github/workflows/ci.yml`：PR 和推送在 Node LTS 上 `npm ci` 后跑 typecheck、lint、test、check，推 `v*` 标签时核对版本、打出 `.fuyu` 作为构件并试跑 `publish --dry-run`，不放任何密钥。见 [自动检查和代码规则](ci.md)。
- 开发时看性能（要新版浮屿）：`fuyu-plugin dev` 的终端多了三种行：`start` 是每次加载从导入到 `apply` 跑完用了多久（分 import、等服务、apply）；`slow` 是插件的一次回调同步跑超过 50 毫秒，写明是哪个回调（服务事件写成 `timers/v1.on("changed")`）和注册它的那一行源码（`dev` 的构建在宿主部分内嵌 source map，`build`、`pack` 不带），同一个回调 5 秒内反复变慢合成一行；`lag` 是插件进程卡住了却不是哪个计时的回调造成的（`await` 之后的代码、裸计时器、加载模块），附上同一时刻慢了的别的插件。新选项 `dev --slow-ms <毫秒>` 调阈值。开发日志多了 `kind: "perf"`（`type` 是 `startup`、`slow`、`lag`），`registerDevEntry` 多了 `slowMs` 选项。浮屿只在登记着开发中的插件时开这些计时。[调试插件](debugging.md#找出慢在哪) 新增「找出慢在哪」：`dev --inspect` 后录 CPU profile、拍堆快照，所有插件在同一个进程里时怎么只看自己的。
- 接口版本表：`fuyu-plugin/protocol` 新导出 `INTERFACES`，每个服务、插槽、`ctx` 成员、接缝和 `fuyu-plugin/ui` 从哪版浮屿起能用（`since`），实验的标 `experimental`，弃用的标 `deprecated`（附替代项）；服务的类型声明带同样的 `@since`。`fuyu-plugin check` 据此核对：必需注入的服务和 `ctx` 成员、声明的插槽、窗口代码导入的 `fuyu-plugin/ui` 比 `engines.fuyu` 的下限新时报错 `engines-too-low` 并写出该改成的范围（`fuyu.inject.optional` 里的不算），用了弃用接口给告警 `deprecated`；「已经不是实验接口」的提醒也改由这张表生成。用了 0.3.11 之后才有的接口、`engines.fuyu` 还是 `>=0.3.11` 的插件，升级后 `check` 会报错，按提示改下限。编程接口 `checkCompat`、`interfaceUses`、`neededVersion`、`stableNames`，`minVersion`（范围能装的最低版本）。见 [服务、接缝与插槽](services-and-slots.md#各接口从哪版浮屿开始有)。
- 开发中的插件 `engines.fuyu` 不包含当前浮屿时，浮屿照常加载它，但诊断里多一条告警 `dev-engine-mismatch`，`dev` 终端、`logs`、`diag` 和设置的「诊断」页都看得到（要新版浮屿）。
- 新命令 `fuyu-plugin upgrade [--dry-run] [--force]`：把老项目跟上这个 SDK，升 `fuyu-plugin` 依赖、刷新 `AGENTS.md` 的受管区块、按顺序跑迁移（把 2.2.0 及更早的脚手架写的 `>=0.4.0` 改成用到的接口都具备的最早版本，把已转正的名字从 `fuyu.experimental` 删掉）；有没提交的改动或不在 git 里就停下，`--dry-run` 只列不改。用 `npx fuyu-plugin@latest upgrade` 跑。编程接口 `upgrade`、`MIGRATIONS`。见 [命令行](cli.md#upgrade)。
- 给 AI 的调试工具（要新版浮屿）：新命令 `fuyu-plugin dev-mcp [文件夹]` 在标准输入输出上跑一个 MCP 服务器，工具只作用于这个文件夹里开发中的插件：`reload`（构建、需要时登记、让浮屿加载新构建并等到它运行或失败，返回状态、原因和修法、这期间的日志）、`logs`（按种类、级别、时间过滤）、`diag`（每条原因带修法和文档链接）、`shots`（返回图片路径，可附图片）、`call`、`emit`、`trigger`、`data`、`reset_data`（必须传 `confirm: true`）；浮屿没开时要浮屿的工具直接说明怎么做；对应命令退出码是 1 时（调用失败、事件没人听、重新加载后没在运行、诊断有错误）工具结果标 `isError`。同样功能的新命令 `fuyu-plugin reload [--no-build] [--json]`。`AGENTS.md` 的受管区块和模板 skill 写了怎么接。编程接口 `reloadPlugin`、`reloadReport`、`devMcpServer`、`callDevTool`、`runDevMcp`、`DEV_TOOLS`。Claude Code、Codex 的配置见 [调试插件](debugging.md#让-ai-接上调试工具)。
- 修复：`check` 不再把 `fuyu-plugin test` 留下的 `build/test/` 当源码扫；`data` 的文件时间改用本地时间；等服务时重新构建的开发中插件，启动耗时算新的那次构建；`service-missing` 这类诊断的修法写全要改的两处（代码和 `package.json`）。

## 2.2.0

- `fuyu-plugin preview` 能点开插件自己的岛上页面和收起条了：不装浮屿，在浏览器里运行插件的岛上部分，宿主调用和窗口里的服务调用由 `shots/sample.ts` 应答，时间从示例数据的 `now` 往前走；页面上能切深浅色和中英文。`--watch` 在 `127.0.0.1` 上开一个网址，改了源码或示例数据自动刷新。见 [命令行](cli.md#preview)。
- 示例数据能演宿主部分了：应答函数多一个参数 `demo`（`publish`、`serviceEvent`、`every`），新字段 `services`（岛上代码自己调的服务）和 `live`（只在预览里调，让页面动起来）。类型 `ShotsSample`、`SampleDemo`。见 [截图和封面](screenshots.md#让预览能点demo)。
- `create-fuyu-plugin` 建的新项目多了 `shots/sample.ts`（计时器示例能点、能走）、`CLAUDE.md` 和 Claude Code 的 skill `.claude/skills/fuyu-plugin/`；`AGENTS.md` 加上全部服务和插槽的速查表，参考文档指向包里的 `docs/`。
- `fuyu-plugin` 包里带上这套插件文档（`docs/`，中文），和装的版本一致，AI 不联网也能查。
- `fuyu-plugin check` 接受 `inject` 里的 `locale`（之前照文档写会报 `service-name`）；不再把 `package.json` 里声明的每个依赖都当成「新增依赖」报告警，新项目只剩该补的（比如还没有截图）。
- `fuyu-plugin shots` 用完浏览器后关掉它的全部管道，免得浏览器的子进程拖住命令不退出。
- 新命令 `fuyu-plugin publish`：检查、给推上去的提交签名、在市场的提交文件末尾加这个版本、经 `gh` 开 PR，一条命令上架；`--dry-run` 只看不写，没有 `gh` 时写出提交文件让你自己开 PR。编程接口 `publish()`。见 [发布](publish.md#一条命令上架)。
- 新接口 `ctx.locale`：读浮屿的界面语言、跟着切换，`pick()` 按语言挑文案；宿主代码在 `inject` 里写 `locale`。见 [服务、接缝与插槽参考](services-and-slots.md)「六、界面语言」。
- 新接口 `ctx.activities`（把进行中的事放到岛上，带进度和按钮）和 `ctx.mcp.tool()`（把插件的能力做成 AI 代理能调的工具），都只给宿主代码。见 [服务、接缝与插槽参考](services-and-slots.md)「七」「八」。
- `fuyu-plugin/services` 新导出 `secretsV1`（密钥存进系统凭据，只给宿主代码，见同一页「存密钥」）、`aiV1`、`askV1`、`searchV1`、`textActionsV1`、`actionsV1`、`clipboardActionsV1`、`screenshotActionsV1`；`todosV1` 的 `add` 能带 `note` 和 `deadline`，`update` 能改 `deadline`。
- 新接缝「搜索来源」（`ctx.searchSources.register`）；剪贴板动作多了 `surfaces`，截图后动作多了 `icon`、`keeps`，运行时拿到 `saved`、`thumbnail`、`source`。
- 新插槽 `island.widget/v1`（自定义面板里的组件）和 `side-dock.action/v1`（侧边翼快捷条上的按钮）。
- 清单新字段 `fuyu.activation`：宿主部分什么时候启动，`check` 校验写法。见 [package.json 字段](package.md)。
- 编程接口 `reviewSources()` 能把市场试运行的结果交给审核；新的 `tryPackage()` 写出市场「先试再装」的试用包（网页、脚本、样式三个文件，不内联代码）。
- 签名密钥只从 `--key`、`FUYU_PLUGIN_SIGNING_KEY` 和 `~/.fuyu-plugin/signing.key` 读，不再找改名前的 `~/.fly-island-plugin/signing.key` 和 `FLY_ISLAND_PLUGIN_SIGNING_KEY`；`LEGACY_KEY_ENV` 不再导出。

## 2.1.0

- `create-fuyu-plugin` 建的新项目带一份 `AGENTS.md`：给 AI 编程代理的规则（各部分在哪运行、名字去哪查、声明要和代码对得上、停用时要撤干净、做完要报告插件读写了什么）。配套的教程见 [从零做一个插件](first-plugin.md)。
- 新接口 `ctx.island.open(page?)` 和 `ctx.island.collapse()`：打开本插件的岛页面（岛在托盘或贴边时先唤出），在本插件的页面上时收起岛。`open` 窗口代码和宿主代码都能调，宿主代码要在 `inject` 里写 `island`；`collapse` 只给窗口代码。见 [服务、接缝与插槽参考](services-and-slots.md)「五、打开自己的岛页面、收起岛」。
- 新接口 `ctx.settings.open()`：打开设置窗口，落到本插件详情弹窗的「设置」标签，窗口代码和宿主代码都能调，宿主代码要在 `inject` 里写 `settings`。见 [服务、接缝与插槽参考](services-and-slots.md)「四、打开自己的设置」。
- npm 包页的 README 和 `homepage` 链到 [插件文档](README.md)（之前指向已经挪走的 `docs/plugins/v3/`）。
- 新命令 `fuyu-plugin icon --glyph <lucide 名> --color <#rrggbb>`：按官方插件的样式写出 `assets/icon.svg`，主色和官方插件撞色时提醒；`create-fuyu-plugin` 建的新项目自带一个这样的图标。见 [命令行](cli.md#icon)。
- 新命令 `fuyu-plugin shots`：用插件带的示例数据 `shots/sample.ts` 把岛上页面和收起条渲染出来截图，并合成一张封面，要本机有 Chrome、Edge 或 Chromium。见 [截图和封面](screenshots.md)。
- 新命令 `fuyu-plugin preview`：在本地画出插件在市场卡片和详情页里的样子，深色、浅色、中英文各一份。见 [命令行](cli.md#preview)。
- `fuyu-plugin check` 多了上架信息的告警（代码以 `listing:` 开头）：没有截图、说明在市场卡片上两行放不下、说明里写了实现方式、顶层 `description` 和英文说明不一样、没有 README、README 标题或岛页标题里的名字和清单不一样。只是告警，市场不会因此拒收；`--strict` 把它们当错误。
- 市场详情页现在能渲染 README 里的表格。
- `fuyu-plugin` 的依赖多了 `react` 和 `react-dom`（`shots` 渲染组件用，插件项目自己装了就用项目里的）；包里带上了 lucide 图标数据的许可证 `LICENSE-lucide`（ISC）。

## 2.0.0

- 面向现在的插件发布。不用克隆浮屿仓库，`npm create fuyu-plugin@latest` 就能建一个带 TypeScript、React 和 ESLint 生命周期规则的项目。
- 按子路径导入：`fuyu-plugin`（`Context`、`Service`、`defineService` 和命令行的编程接口）、`fuyu-plugin/services`（内置服务的定义和类型，宿主和窗口代码都能用）、`fuyu-plugin/protocol`（插槽、主题变量和协议常量）、`fuyu-plugin/host`（`startHost`，在 Node 里做集成测试）。
- 命令行：`npx fuyu-plugin dev / check / pack / sign`，本地联调、按市场规则自查、打包和签名，见 [命令行](cli.md)。
