# 从 Fuyu 的插件搬过来

给 Fuyu（正式版，Tauri + WebView）写的第 3 版插件不能直接装进 Fuyu Next，要改写。数据格式和纯逻辑能留下，清单要重写，React 界面要换成界面节点。两边的包都叫 `.fuyu`，改扩展名没用。

<!-- only:node -->
**Node**

选 Node 改动最小：TypeScript 和纯 JS 依赖都能接着用。
<!-- /only -->

<!-- only:rust -->
**Rust**

选 Rust 要连逻辑一起重写。想保留 TypeScript 代码，看 Node 那一套，左上角能切换。
<!-- /only -->

## 建议的顺序

1. 用 `fuyu plugin new` 新建一个空插件，先让它跑起来。
2. 搬清单，只搬用得到的字段。
3. 搬一个最小的功能，例如「点一下加一」，确认能存能重画。
4. 再一个一个搬接入点和服务。
5. 最后处理旧数据。

## 清单

<!-- only:rust -->
**Rust**

| 第 3 版（`package.json`） | Fuyu Next |
|---|---|
| `name` | `[package.metadata.fuyu]` 的 `id`，写完整的 `@作者/名字` |
| `fuyu.manifest`、`host`、`client` | 不用写。`crate-type` 要有 `cdylib` |
| `version`、`license`、`repository` | `[package]` 里的同名字段 |
| `displayName`、`description`、`zh-CN` | `title`、`summary`，语言键是 `zh` 和 `en` |
| `platforms` | `systems`，填 `windows`、`macos`，两边都支持就不写 |
| `inject`、`provides` | `uses`、`provides`，服务名和方法要逐个核对 |
| `slots` | `points` |
| `config` | `settings` 数组 |
| `commands[].keybinding`、`when.app` | `key`、`mac_key`、`only_in` |
| `fileHandlers` | 命令上的 `opens_files`。拿到的是文件名和正文，不是路径，最多 64 KB |
| `permissions`、`network`、`isolation` | 没有了。系统自己的授权照常 |
<!-- /only -->

<!-- only:node -->
**Node**

| 第 3 版（`package.json`） | Fuyu Next |
|---|---|
| `name` | 还是 `name` |
| `fuyu.manifest`、`host`、`client` | 换成 `"main": "src/index.ts"` 和 `fuyu.runtime: "node"` |
| `version`、`license`、`repository` | 不变 |
| `displayName`、`description`、`zh-CN` | `title`、`summary`，语言键是 `zh` 和 `en` |
| `platforms` | `systems`，填 `windows`、`macos`，两边都支持就不写 |
| `inject`、`provides` | `uses`、`provides`，服务名和方法要逐个核对 |
| `slots` | `points` |
| `config` | `settings` 数组 |
| `commands[].keybinding`、`when.app` | `key`、`mac_key`、`only_in` |
| `fileHandlers` | 命令上的 `opens_files`。拿到的是文件名和正文，不是路径，最多 64 KB |
| `permissions`、`network`、`isolation` | 没有了。系统自己的授权照常 |
<!-- /only -->

## 代码

<!-- only:rust -->
**Rust**

| 第 3 版 | 现在 |
|---|---|
| `apply(ctx)` | 实现 `Plugin`，启动时要做的写在 `start` |
| `ctx.host.call`、`ctx.clients.publish` | 不用了。界面和逻辑在一起，直接读状态 |
| React 组件、CSS | `view` 返回界面节点 |
| `ctx.locale` | `env.t("键")` |
| `ctx.services.get(timersV1)` | `cx.service::<TimerV1>()` |
| 等 Promise | 交给 `cx.run`，结果变成一个动作 |
| 订阅、清理 | `cx.watch`、`cx.unwatch`，收尾写在 `stop` |
<!-- /only -->

<!-- only:node -->
**Node**

| 第 3 版 | 现在 |
|---|---|
| `apply(ctx)` | 默认导出 `definePlugin(...)`，启动时要做的写在 `start` |
| `ctx.host.call`、`ctx.clients.publish` | 不用了。界面和逻辑在一起，直接读状态 |
| React 组件、CSS | `view` 返回界面节点，去掉 JSX、DOM 和样式表 |
| `ctx.locale` | `env.text('键')` |
| `ctx.services.get(timersV1)` | `cx.service(TimerV1)` |
| 等 Promise | 交给 `cx.run`，结果变成一个动作 |
| 订阅、清理 | `cx.watch` 返回退订函数，交给 `cx.onDispose` |
<!-- /only -->

服务同名也要核对方法。常见的几个：`timers/v1` 的定时换成 `timer/v1`，审批换成 `agents.approvals/v1`，截屏换成 `screen/v1`，`agents/v1` 的用量换成 `agent-usage/v1`。

## 插槽

| 第 3 版 | 现在 |
|---|---|
| `island.page/v1`、`island.header/v1` | `island.page/v2`、`island.header/v2` |
| `island.collapsed/v1` | `island.collapsed/v2` |
| `island.collapsed-center/v1` | `island.center/v2` |
| `island.alert/v1`、`island.notice/v1`、`island.overlay/v1`、`island.surface/v1` | 横幅 `island.banner/v2` 或悬停卡 `island.hover/v2` |
| `island.line/v1` | `island.line/v2` |
| `island.widget/v1`、`desktop.widget/v1` | 合成一种 `widget/v2` |
| `side-dock.action/v1` | `side-dock.action/v2` |
| `tray-menu.card/v1` | `tray.card/v2` |
| `plugin-window.view/v1`、`ctx.windows` | `plugin-window/v1` |
| `settings.section/v1`、`settings.category/v1` | `settings` 和 `settings_groups`，要自己画的用 `settings.page/v2` |
| `island.runner/v1`、`settings.runner/v1` | 不用了。监听写在 `start` |
| `island.side/v1`、`settings.layout/v1`、`island.dev/v1`、`ctx.slots.define` | 没有对应的 |

## 旧数据

1. 先保证没有旧数据时也能用。id 相同不代表会自动读到旧目录。
2. 要导入就用 `legacy/v1`：`home` 给出旧版的目录，按自己的旧格式读，旧文件只读不改。
3. `adopt_settings` 能把旧设置填进用户还没选过的项。
4. 转换成功后才记下「已导入」，失败了要能重试。
