# 把内容放在哪

先在 `package.json` 的 `fuyu.points` 里写要往哪放，每条都有 `kind`、`id` 和中英文 `title`。没写进去的放不上去。

```json
"points": [
  { "kind": "island.page/v2", "id": "main", "title": { "zh": "喝水", "en": "Water" }, "height": 360 },
  { "kind": "island.collapsed/v2", "id": "cups", "title": { "zh": "杯数", "en": "Cups" } },
  { "kind": "island.banner/v2", "id": "remind", "title": { "zh": "喝水提醒", "en": "Drink reminder" } }
]
```

## 有哪些位置

| 位置 | `kind` | 怎么放 | 每个插件最多 |
|---|---|---|---|
| 岛上的一页 | `island.page/v2` | `view` 返回 | 2 页 |
| 页头按钮 | `island.header/v2` | `view` 返回 | 1 个 |
| 收起条 | `island.collapsed/v2` | `cx.trail(id, 内容)` | 2 项 |
| 收起条正中 | `island.center/v2` | `view` 返回 | 1 个 |
| 岛下浮条 | `island.line/v2` | `cx.line(id, 内容)` | 2 条 |
| 横幅 | `island.banner/v2` | `cx.banner(id, 内容)` | 同时 50 个不同的 id |
| 悬停卡 | `island.hover/v2` | `cx.hover(id, 内容)` | 1 张 |
| 首页和桌面组件 | `widget/v2` | `view` 返回 | 8 种 |
| 侧边翼按钮 | `side-dock.action/v2` | 清单里写 `command` | 4 个 |
| 托盘卡 | `tray.card/v2` | `view` 返回 | 1 张 |
| 独立窗口 | `plugin-window/v1` | `view` 返回，普通窗口还能放[网页或原生页面](drawing.md) | 8 种 |
| 自画的设置块 | `settings.page/v2` | `view` 返回 | 4 块 |
| 引导步骤 | `onboarding.step/v1` | `view` 返回 | 2 步 |

由 `view` 返回的，用 `surface.point` 和 `surface.id` 分清现在要画哪一块：

```ts
import { definePlugin, points, view } from '@fuyu-app/plugin'

view(state, surface, env) {
  if (surface.point === points.Widget) return view.text(String(state.cups))
  return view.column([view.text(env.text('page.title')), view.button(env.text('page.add'), 'add')])
}
```

## 收起条、横幅、浮条和悬停卡

这四种由插件主动放，放上去以后归浮屿管，插件闲着时它们还在。浮屿重启后就没了，要在 `start` 里按状态重新放。

```ts
start(state, cx) {
  cx.trail('cups', { name: cx.env.text('bar.name'), text: String(state.cups), icon: { name: 'glass-water' }, level: 'ambient' })
},
act(state, act, cx) {
  if (act !== 'remind') return
  cx.banner('remind', { title: cx.env.text('remind.title'), body: cx.env.text('remind.body'), ttl_ms: 8000n })
}
```

- 同一个 `id` 再放一次就是改它，不多占名额。
- 收起条的 `name` 是读屏名字和悬停提示，一定要写。
- 撤掉用 `cx.remove({ point: points.Collapsed, id: 'cups' })`，横幅还能用 `cx.hideBanner('remind')`。
- 横幅没了会调 `bannerClosed(state, id, why, cx)`，`why` 说明是用户关的、到时间了还是按了按钮。
- 浮条最多 6 小段、合起来 64 字。悬停卡最多 2 个按钮。
