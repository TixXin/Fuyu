# 想把内容放在哪

先把接入点填进清单的 `points` 数组。Rust 写在 `[package.metadata.fuyu]` 下，Node 写在 `package.json` 的 `fuyu` 下。每项都有 `kind`、`id` 和中英文 `title`。同一插件同一种 `kind` 下，`id` 不能重复。

[默认 Rust 模板](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L8-L10)的 `points` 里有这样一项，生成时会换成插件名。

```toml
{ kind = "island.page/v2", id = "main", title = { zh = "rust-count", en = "rust-count" } }
```

[Node 计数器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L19-L21)的同一位置用 JSON。

```json
{ "kind": "island.page/v2", "id": "main", "title": { "zh": "计数", "en": "Count" } }
```

下面只列每项要换的字段，保留 `title`。执行 `fuyu plugin docs island.page/v2` 可看完整声明，换成其他 `kind` 就能查对应示例。接入点见[类型表](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/surface.rs#L23-L39)，数量按[单个插件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/board.rs#L36-L43)算，安装时[核对声明](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/package.rs#L161-L188)。

## 岛页

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.page/v2"`，`id = "main"` | 最多 2 页。`height` 是默认高度 | [计数器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L22-L34)在 `view` 返回数字和按钮。多页用 `surface.id` 区分。[主程序读页高](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/plugins/pages.rs#L287-L305) |

## 页头按钮

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.header/v2"`，`id = "button"` | 1 个。`pages` 填插件短名，留空不限页。填了却一个也找不到就不显示 | [防休眠](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/keep-awake/Cargo.toml#L36)写 `pages = ["agents"]`。[匹配规则](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/plugins/headers.rs#L25-L43) |

## 收起条

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.collapsed/v2"`，`id = "bar"` | 最多 2 项。`name` 给读屏和悬停提示，`text` 放短字 | [世界时钟](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/src/lib.rs#L182-L195)用 `cx.trail(id, &trail)`。Node 用 `cx.trail(id, trail)`。要默认居中，见 [Trail.center](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/view/src/slot.rs#L45-L75) |

## 收起条中心图案

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.center/v2"`，`id = "center"` | 1 个。查到声明和插件画法，没查到主程序请求这块界面的入口 | [中心图案清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/center-pattern/Cargo.toml#L40)和 [`Point::Center` 分支](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/center-pattern/src/view.rs#L42)。只放一段居中的字可用收起条 |

## 岛下浮条

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.line/v2"`，`id = "peek"` | 最多 2 条。[每条最多 6 段，共 64 字](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/view/src/slot.rs#L78-L93) | [译文](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/translation/src/peek.rs#L165-L172)用 `cx.put_line(id, &line)`。Node 用 `cx.line(id, line)` |

## 横幅

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.banner/v2"`，`id = "notice"` | 声明数不限，同时最多[保留 8 个不同 id](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/board.rs#L55-L78)。同 id 更新，`ttl_ms` 为 0 用默认时长 | [会话提醒](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/agent-notices/src/turn.rs#L294-L308)用 `cx.banner(id, &banner)`。Node 用 `cx.banner(id, banner)`。[可放按钮或进度条](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/view/src/slot.rs#L95-L118) |

## 悬停卡

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.hover/v2"`，`id = "hover"` | 1 张，[最多 2 个按钮](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/view/src/slot.rs#L120-L149)。指针停在收起的岛上时展示 | [世界时钟](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/src/lib.rs#L255-L267)用 `cx.hover(id, &hover)`。Node 用 `cx.hover(id, hover)` |

收起条、浮条、横幅、悬停卡都由插件主动送出，不用等 `view`。没内容时，Rust 分别用 [`hide_trail`、`remove_line`、`hide_banner`、`hide_hover`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/cx.rs#L210-L243)。Node 用 [`cx.remove(surface)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/index.d.ts#L52-L72)，传对应的接入点和 id。横幅关闭原因在 `banner_closed` 或 `bannerClosed` 里收。

## 首页和桌面组件

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "widget/v2"`，`id = "world-clock"` | 最多 8 种。`sizes` 只收 `s`、`m`、`l`、`w`。`settings` 必须是布尔值 | [时钟组件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/Cargo.toml#L36)支持四种大小。在 `view` 里按可用宽高排版 |

同一组件可以摆多份。Rust 用 [`env.widget_instance()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/env.rs#L93-L104) 区分，用 `env.frame().widget` 取[位置、配置和版本](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/plugins/widget.rs#L38-L60)。Node 当前的 [`Frame` 类型](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/api.d.ts#L17-L18)只列宽、高和深色模式。

## 侧边翼

| 声明 | 限制 | 例子 |
|---|---|---|
| 页复用 `island.page/v2`。单独的按钮用 `kind = "side-dock.action/v2"`，`id = "main"`，`command = "open"` | 每个插件最多 4 个按钮，合计取前 6 个。命令必须在本插件 `commands` 里 | [命令行示例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/docs.rs#L57-L74)同时声明 `open` 命令。[按钮筛选](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/plugins/wings.rs#L228-L245) |

## 托盘

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "tray.card/v2"`，`id = "main"` | 每个插件 1 张，合计[最多显示 4 张](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/core/src/tray/cards.rs#L1-L22)。先在托盘设置打开 | 运行 `fuyu plugin docs tray.card/v2` 看[示例生成方式](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/docs.rs#L65-L74)，在 `view` 画[卡片](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/plugins/tray_cards.rs#L40-L65) |

只加菜单命令，在 `commands` 对应项写 [`in_tray = true`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/manifest.rs#L53-L56)，不用声明卡片。

## 独立窗口

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "plugin-window/v1"`，`id = "popup"`，`window = "popup"` | 最多 8 个声明。省略 `window` 是普通窗。`popup` 点外面关闭，`small` 保持打开。[其他类型](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/island/src/windows.rs#L46-L73) | [剪贴板历史](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/clipboard-history/Cargo.toml#L39-L47)让命令的 `view = "popup"` 指向窗口。也能从用户动作调用 [`island/v1`](services.md) 的 `open_window` |

## 插件设置

| 声明 | 限制 | 例子 |
|---|---|---|
| 普通表单填 `settings`。自己画一块用 `kind = "settings.page/v2"`，`id = "manage"` | 最多 4 块自绘接入点。设置窗口能读声明，没查到主程序挂载自绘块的调用 | [城市管理](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/Cargo.toml#L38)声明自绘区。普通开关和分组见[设置](settings.md) |

## 初次引导

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "onboarding.step/v1"`，`id = "setup"` | 最多 2 步。没查到主程序展示入口。必要配置也要能从普通设置进入 | [邮箱声明](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/mail/Cargo.toml#L47)和[渲染分支](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/mail/src/lib.rs#L425-L426) |
