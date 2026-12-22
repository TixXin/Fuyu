# 命令的声明式视图：协议、服务定义和清单字段（E119.7）

快速面板（统一搜索）现在一条结果只能放一行、回车只能执行一次（[search.md](search.md)「十二、第一版不做」）。这份计划按 [插件开发者差距分析](../../research/plugin/plugin-developer-gap-analysis.md) 5.1（用户 2026-12-10 定：走声明式视图）给命令加「视图」：作者在宿主代码里交数据，岛来画，二级界面、动作面板、导航都由宿主管。

本文件只定协议；公共定义（类型、服务方法、清单字段、`fuyu-plugin check`）由 E119.7 一次提交，渲染和运行时由 E119.8 做。改这里定下的字段要走公共定义负责会话（[v3-workflow.md](v3-workflow.md)「几个会话一起做」）。

## 一、一条命令怎么变成视图

清单 `fuyu.commands[]` 多三个可选字段：

| 字段 | 值 | 意思 |
|---|---|---|
| `mode` | `"run"`（默认）或 `"view"` | `view` 的命令出现在统一搜索里，回车不执行 `run`，而是打开这条命令的视图 |
| `fallback` | `true` | 统一搜索没有别的结果时，这条命令列在底部，收到当前输入（`run` 命令的 `args.query`，`view` 命令的 `query`） |
| `keywords` | 字符串列表，最多 16 个 | 统一搜索匹配用，和标题一样按拼音、首字母匹配 |

- `fallback` 的命令必须是 `view`，或者 `run` 时自己处理 `args.query`；同一插件最多 2 条 `fallback`（`check` 报 `too-many`）。
- 旧版浮屿不认这三个字段：`view` 命令当普通命令列出，执行时调 `run`，作者在 `ctx.commands.register` 里给个兜底（例如 `ctx.island.open()`）。
- 视图命令仍要 `ctx.commands.register` 注册（快捷键、菜单照旧走它），视图另用 `ctx.commands.view` 提供。

## 二、宿主代码的接口（`ctx.commands`）

```ts
ctx.commands.view("bookmarks.search", async ({ query, args, signal, viewId }) => ({
  type: "list",
  searchBar: { placeholder: { "zh-CN": "搜书签", en: "Search bookmarks" } },
  sections: [{ title: "最近", items: [{ id, title, subtitle, icon: { image: "assets/star.png" }, accessories: [{ text: "3 天前" }],
    actions: [{ id: "open", title: "打开", primary: true }, { id: "copy", title: "复制链接", shortcut: "mod+c", copy: url }],
    detail: { markdown: "..." } }] }],
}));
ctx.commands.onAction("bookmarks.search", async ({ item, action }) => ({ push: { command: "bookmarks.edit", args: { id: item.id } } }));
ctx.commands.update(viewId, { appendMarkdown: "下一段" });
```

- `view(commandId, provider)`：打开视图、搜索框文字变了（`searchBar.filtering: "plugin"` 时）、`replace` 刷新时调用。`provider` 收到 `CommandViewRequest`：`{ command, viewId, query, args, locale, signal }`，返回一个视图。10 秒没返回算失败，面板显示错误和「重试」。
- `onAction(commandId, handler)`：用户在这条命令的视图里按了某个动作。收到 `CommandActionEvent`：`{ command, viewId, action, item, values, query }`（`item` 是 `{ id, section }` 或 `null`，`values` 只有表单有），返回 `CommandActionResult` 或不返回。30 秒超时。
- `update(viewId, patch)`：流式改正在显示的视图，返回 `false` 表示视图已经关了。调研 S12 的窗口侧 progress 帧 2026-12-11 已随 E119.22 做好，`update` 改走它逐字推送前，宿主仍按事件 `viewUpdated` 推（见第五节）。
- 三个方法都只在宿主代码里有，插件停用时全部撤掉、正在显示的视图关掉。

## 三、四种视图

所有文字字段（`title`、`placeholder` 这类）是 `ViewText`：字符串，或 `{ "zh-CN", en }`。图标 `ViewIcon` 是统一搜索已有的内置图标名、`emoji:…`、`text:…`，或 `{ image }`（插件包里的相对路径或 `data:image/…`）。

### `list`

```ts
{ type: "list", navigationTitle?, searchBar?: { placeholder?, filtering?: "host" | "plugin", throttle?: boolean },
  isLoading?, sections: ViewSection[], emptyView?: { title, description?, icon? }, showDetail?: boolean }
```

- `ViewSection`：`{ id?, title?, items: ViewListItem[] }`，最多 20 节、合计 500 条。
- `ViewListItem`：`{ id, title, subtitle?, icon?, keywords?, accessories?, actions?, detail? }`。`accessories` 是右侧的小字和图标 `{ text?, icon?, tooltip?, tone? }`，最多 3 个；`tone` 是 `default`、`success`、`warning`、`danger`、`info`，画成主题令牌的状态色。`detail` 是 `{ markdown?, metadata? }`，`showDetail: true` 时选中项的详情画在右侧。
- `filtering: "host"`（默认）由岛按标题、副标题、`keywords` 过滤，不再问插件；`"plugin"` 时每次输入都重新调 `provider`，`throttle: true` 时 300 毫秒节流。

### `grid`

```ts
{ type: "grid", navigationTitle?, searchBar?, isLoading?, columns?: 3 | 4 | 5 | 6, aspect?: "1" | "3/2" | "2/3" | "4/3" | "16/9",
  sections: { id?, title?, items: ViewGridItem[] }[], emptyView? }
```

`ViewGridItem`：`{ id, title?, subtitle?, content: ViewIcon | { color: string }, keywords?, actions? }`。默认 5 列、方格。

### `detail`

```ts
{ type: "detail", navigationTitle?, isLoading?, markdown: string, metadata?: ViewMetadataEntry[], actions? }
```

- `markdown` 最多 100000 字符，按 `fuyu-plugin/ui` 的 Markdown 规则画（不执行 HTML，链接用系统浏览器打开）。
- `ViewMetadataEntry`：`{ label, text?, icon?, link?: { url, text? }, tags?: { text, tone? }[] }`，或 `{ separator: true }`。

### `form`

```ts
{ type: "form", navigationTitle?, isLoading?, fields: ViewFormField[], values?: Record<string, Json>, submit: { title, action?: string }, actions? }
```

- `ViewFormField`：`{ id, type, title, placeholder?, info?, required?, options? }`，`type` 先给 `text`、`textarea`、`number`、`checkbox`、`select`、`date`；`select` 要 `options: { value, title }[]`。和插件设置表单（调研 U8，E119.21）以后共用同一套字段，`secret`、`file`、`array`、条件显示等随 U8 加。
- 提交：按 `submit` 的按钮或 `mod+enter`，宿主先查 `required`，再发动作 `submit.action`（默认 `"submit"`），`values` 是全部字段的值。

## 四、动作、动作面板和导航栈

- `ViewAction`：`{ id, title, icon?, shortcut?, primary?, style?: "default" | "destructive", confirm?: { title, message? }, copy?, openUrl? }`。每项最多 10 个，视图本身（`detail`、`form`）的 `actions` 也最多 10 个。
- 带 `copy` 或 `openUrl` 的动作由宿主直接做（复制文字、用系统浏览器打开 `http(s)` 链接），不发给插件；别的都发 `onAction`。`destructive` 的画成红色，带 `confirm` 的先弹确认。
- **动作面板**：`Ctrl/⌘+K` 打开选中项（没有选中项时是视图本身）的全部动作，回车执行 `primary` 的那个（没有标 `primary` 时是第一个），`shortcut` 写成 `mod+c`、`mod+shift+enter` 这样；和宿主的保留键（`mod+k`、`escape`、`enter`、`mod+tab`，`VIEW_RESERVED_SHORTCUTS`）冲突的忽略。
- **结果**（`CommandActionResult`，字段都可选，按下面顺序处理）：
  - `push`：`{ command, args? }` 打开本插件另一条 `view` 命令，或 `{ view }` 直接压一个视图；导航栈最深 8 层，超了回 `too-deep`。
  - `pop`：`true` 或层数，退回上一层（`Esc` 也是退一层，栈底再按就关面板）。
  - `replace`：一个视图，换掉当前这一层（刷新用）。
  - `copy`：复制这段文字；`page`：打开岛页面（同第六节 `run` 的 `page`）。
  - `message`：在面板底部提示一句；`close: true` 关面板。
- 栈里每层的 `viewId` 不同；关面板或 `pop` 时宿主调 `commands/v1.closeView` 通知插件那一层不用了（`signal` 也会 abort）。

## 五、`commands/v1` 加的方法和事件

给岛和别的界面用（插件自己不用调，它用 `ctx.commands`）：

| 名字 | 参数 | 返回 |
|---|---|---|
| `view` | `{ plugin, command, args?, query?, viewId?, locale? }` | `{ viewId, view }`；带 `viewId` 是刷新同一层 |
| `action` | `{ plugin, command, viewId, action, item?, values?, query? }` | `CommandActionResult` |
| `closeView` | `{ viewId }` | `{ closed }` |
| 事件 `viewUpdated` | | `{ viewId, patch }`，`patch` 是 `CommandViewPatch` |

- `CommandViewPatch`：视图的任意字段（同类型才合并）加 `appendMarkdown`（接在 `detail` 的 `markdown` 后面）和 `replace`（整个换掉）。
- `list()` 的 `CommandItem` 多 `mode`、`fallback`、`keywords`，统一搜索据此列出视图命令和兜底命令。
- 错误码：`not-found`（命令或视图没了）、`not-view`（命令不是 `view`）、`bad-view`（插件返回的数据不合格式，附字段路径）、`too-deep`、`timeout`、`failed`。
- 动作结果的 `push.view`（插件直接给出下一层视图）由宿主登记成新的一层，回给岛的 `push` 里多一个宿主分配的 `viewId`，岛在这一层上继续调 `action` / `closeView`。
- **调用方核对**（D271，和 `run` 同一条规则，`packages/plugin-base/src/host/service-callers.mjs`）：手动安装、未信任的插件调 `view` / `action` 只能用自己的命令，别的回 `forbidden`；不能监听 `viewUpdated`（里面是别的插件的视图内容）。`viewId` 和 `plugin` 对不上时一律回 `not-found`。`closeView` 对所有插件一样：只关得了自己打开的视图（`action` 推出来的下一层算调 `action` 的那个打开的）和自己命令的视图，别的回 `{ closed: false }`。动作结果里的 `handoff` 用返回它的插件自己的身份转交，守同一条规则：手装插件可以转给自己的命令，转给别的插件回 `forbidden`，受限宿主和单进程模式都一样。动作结果直接 `push` 到别的插件的命令也守这条规则，别的宿主回上来的答复同样核对。`viewId` 带每个宿主自己的随机前缀；别的宿主报上来的 `viewId` 和已有的撞了，这次打开就失败（`failed`），原来的视图不受影响；宿主断开、或受限宿主里某个插件不再运行时，它的视图和打开方记录一起清掉。浮屿自己的窗口、内置、官方和市场插件照旧能用别的插件的命令。
- 手装插件跑在受限宿主里：`view` / `action` / `closeView` 经受限宿主转给它，但它调 `ctx.commands.update` 推的增量暂时到不了岛，要流式更新先用 `replace` 或等 E119.22。

## 六、`run` 的 `page` 放开到插件自己的岛页面

`search.sources` 的 `run` 和命令动作结果里的 `page` 现在只认 `OPENABLE_PAGES` 里的内置页（`useSearchRun.ts`）。放开为：内置页名照旧；否则当作这个插件自己 `island.page/v1` 注册过的页面 id，按 `ctx.island.open(page)` 的规则打开，别的插件的页和不存在的页忽略并在控制台告警。

## 七、和现有接缝的关系

- `search.sources` 保留不动，它就是 `list` 视图的一级入口；以后可以让来源的条目带 `actions`、`detail`，那是另一件事。
- 同一份视图数据以后可以画在手机端（U11）、托盘卡片和 MCP 工具结果里，所以只用数据，不放组件或回调。

## 八、限制汇总

| 项 | 上限 |
|---|---|
| 一个视图的数据（JSON） | 1 MB，超了回 `bad-view` |
| `list` / `grid` 的节、条目 | 20 节、500 条 |
| 每项动作、附件 | 10 个动作、3 个附件 |
| 元数据、表单字段 | 30 条、30 个 |
| `markdown` | 100000 字符 |
| 导航栈 | 8 层 |
| `provider` / 动作超时 | 10 秒 / 30 秒 |
| 每个插件的 `fallback` 命令 | 2 条 |

## 九、分工

| 任务 | 做什么 |
|---|---|
| E119.7（本计划） | 类型和常量（`@fuyu/plugin-base` 的 `command-views.mjs` / `.d.mts`，`COMMAND_VIEW_LIMITS` 等，经 `@fuyu/plugin-services` 导出）、`commands/v1` 的方法和事件、`ctx.commands.view` / `onAction` / `update` 的类型（可选成员，旧版浮屿没有）、宿主 `commands/v1` 三个新方法的占位（回 `not-view`）、清单 `mode` / `fallback` / `keywords` 的校验和 JSON Schema、`fuyu-plugin check` |
| E119.8 | 宿主运行时（`ctx.commands` 三个方法、`commands/v1` 的实现、数据校验）、岛上渲染四种视图、动作面板和导航栈、`page` 放开 |
| E119.22（P1） | 窗口侧 progress 帧，`update` 跨进程逐字推送 |
