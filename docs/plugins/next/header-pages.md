# 只在甲的详情页显示「同步」

在页头按钮那一项写 **`pages = ["@a/agents#detail"]`**。只选一家用插件全名 `@a/agents`。只选一页，再加 `#` 和岛页的 `id`。拼[完整页键](../../../src/fuyu/app/fuyu/src/plugins/convert.rs#L32-L34)时用 `detail`，别用标题「详情」。

甲 `@a/agents` 和乙 `@b/agents` 都声明了两页 `island.page/v2`，分别叫 `main` 和 `detail`。你写的是丙 `@c/sync`。在丙的 `points` 里加一个 `island.header/v2`，不用改甲乙。每个插件[最多声明一个页头按钮](../../../src/fuyu/app/kernel/src/board.rs#L283-L286)。

## 哪些页能匹配

假设甲乙的四页都在。下表只看 `pages` 选中了谁。是否画出按钮还要看当前页和页头的空间。

| `pages` 的值 | 匹配范围 |
|---|---|
| 省略 | 不限页，包括丙自己的页 |
| `[]` | 不限页 |
| `["agents"]` | 甲乙各两页 |
| `["@a/agents"]` | 甲的两页 |
| `["@a/agents#detail"]` | 只有甲的详情页，乙的同名页不匹配 |
| `["@b/agents#detail"]` | 只有乙的详情页 |
| `["agents#detail"]` | 无。带 `#` 时前面必须是全名 |
| `["@a/agents#missing", "@missing/agents"]` | 无。非空数组全都找不到，不会放宽到所有页 |
| `["@a/agents#detail", "@b/agents", "@missing/agents"]` | 甲的详情页和乙的两页 |
| `["@a/agents#detail", "@a/agents#detail"]` | 只有甲的详情页，按钮不会多一份 |

[匹配时](../../../src/fuyu/app/fuyu/src/plugins/headers/targets.rs#L11-L35)只取数组里的字符串。逐项查找，按完整页键去重，保留第一次出现的顺序。直接写单个字符串 `"agents"` 会跳过这个按钮。`*` 没有通配作用。

## 在丙的计数器里加按钮

从默认计数器模板开始，选一种写法。点甲详情页的「同步」，再打开丙的计数页，预期数字加一。示例只统计点击次数，不传数据。只要按钮时，删掉丙的 `main` 声明即可。

清单的 `title` 不会替你画按钮。在 `text/zh.toml` 文件开头加 `sync = "同步"`，在 `text/en.toml` 开头加 `sync = "Sync"`。都放在第一个分节之前。

<!-- only:rust -->
### Rust 插件

按 [Rust 入门](start-rust.md) 建项目，包名用 `sync`，作者用 `c`。在 `Cargo.toml` 里替换原有的 `[package.metadata.fuyu]` 一节，保留包信息、库和依赖。

```toml
[package.metadata.fuyu]
runtime = "rust"
id = "@c/sync"
title = { zh = "同步计数", en = "Sync counter" }
summary = { zh = "记录同步请求次数", en = "Count sync requests" }
icon = "assets/icon.svg"
categories = ["tools"]
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "计数", en = "Count" } },
  { kind = "island.header/v2", id = "sync", title = { zh = "同步", en = "Sync" }, pages = ["@a/agents#detail"] }
]
```

在 [`src/lib.rs` 模板](../../../src/fuyu/sdk/cli/template/lib.rs.tmpl#L11-L38) 的 `Act` 枚举里加一项 `Pressed,`。把 `view` 的参数 `_surface` 改名为 `surface`。在 `column(...)` 前加这段，保留原来的计数页。

```rust
if surface.point == fuyu_plugin::Point::Header && surface.id == "sync" {
    return button(env.t("sync")).on(Act::Pressed).into();
}
```

在 `impl Plugin for Counter` 里替换 `act`，保留文件末尾的 `fuyu_plugin::export!(Counter);`。

```rust
fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
    match act {
        Act::Pressed | Act::Add => self.count += 1,
        Act::Reset => self.count = 0,
    }
}
```

[构建入口](../../../src/fuyu/sdk/cli/src/package.rs#L126-L147)读包元数据，生成 `plugin.wasm` 和 [`plugin.toml`](../../../src/fuyu/sdk/cli/src/package.rs#L188-L239)。要核对点击来源，在 `act` 里把 `_cx` 改名为 `cx`，读 [`cx.surface()`](../../../src/fuyu/sdk/plugin/src/cx.rs#L372-L375)。
<!-- /only -->

<!-- only:node -->
### Node 插件

按 [Node 入门](start-node.md) 建项目。把下列字段合进 `package.json` 顶层，替换原来的 `fuyu`。保留 `version`、`license` 和开发依赖。[插件全名取自 `name`](../../../src/fuyu/sdk/cli/src/node.rs#L118-L139)。

```json
{
  "name": "@c/sync",
  "type": "module",
  "main": "src/index.ts",
  "fuyu": {
    "runtime": "node",
    "title": { "zh": "同步计数", "en": "Sync counter" },
    "summary": { "zh": "记录同步请求次数", "en": "Count sync requests" },
    "icon": "assets/icon.svg",
    "categories": ["tools"],
    "points": [
      { "kind": "island.page/v2", "id": "main", "title": { "zh": "计数", "en": "Count" } },
      { "kind": "island.header/v2", "id": "sync", "title": { "zh": "同步", "en": "Sync" }, "pages": ["@a/agents#detail"] }
    ]
  }
}
```

替换 [`src/index.ts`](../../../src/fuyu/sdk/node/examples/counter/src/index.ts)。

```ts
import { definePlugin, points, view } from '@fuyu-app/plugin'

export default definePlugin<{ count: number }, 'Pressed' | 'add'>({
  initial: () => ({ count: 0 }),
  view(state, surface, env) {
    if (surface.point === points.Header && surface.id === 'sync') {
      return view.button(env.text('sync'), 'Pressed')
    }
    return view.button(env.text('count').replace('{n}', String(state.count)), 'add')
  },
  act(state, action) {
    if (action === 'Pressed' || action === 'add') state.count++
  }
})
```

[构建入口](../../../src/fuyu/sdk/cli/src/node.rs#L210-L224)读 `main`，默认是 `src/index.ts`，输出 [`plugin.mjs` 和 `plugin.toml`](../../../src/fuyu/sdk/cli/src/node.rs#L334-L336)。要核对点击来源，给 `act` 加第三个参数 `cx`，读 [`cx.surface`](../../../src/fuyu/sdk/node/runtime.mjs#L276-L279)。
<!-- /only -->

## 点击交给谁

按钮由丙声明，`Pressed` 就交给丙的 `act`。甲乙不会收到这个动作。丙在 `view` 和点击回调里看到的 [`surface`](../../../src/fuyu/app/fuyu/tests/bridge/asks/scoped.rs#L56-L73) 指向按钮自己，`point` 是 `island.header/v2`，`id` 是 `sync`。

这些回调不会自动带上 `@a/agents#detail`。在两个匹配页之间切换时，如果按钮一直可见，[浮屿不会重复通知](../../../src/fuyu/app/fuyu/src/plugins/headers.rs#L46-L55)。别靠通知次数猜当前页。

## 按钮没出现，先查这三处

1. **丙的清单。** [构建和打包](cli.md#build-和-pack)时保留原数组，不查甲的页。打开 `plugin.toml`，看 `pages` 是否和按钮的 `id` 同级。[`PointEntry.extra`](../../../src/fuyu/sdk/api/src/manifest.rs#L28-L45) 在读写时会展开。把 `pages` 放到插件顶层或另套一层 `extra`，页头就会按省略处理。
2. **甲的岛页。** 插件列表或状态变化后，主程序会[重新匹配](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L398-L405)。甲缺清单、[撤页或停用](../../../src/fuyu/app/fuyu/tests/bridge/asks/scoped.rs#L135-L168)后，按钮不会转到乙的详情页。同名窗口和设置块也不能顶替岛页。甲恢复该页后可重新匹配。
3. **丙和页头。** 展开岛，切到甲的详情页。[限定当前页的按钮排在不限页的前面](../../../src/fuyu/app/shell/ui/src/island/headers.rs#L69-L78)。放不下时打开[「更多操作」](../../../src/fuyu/app/shell/ui/src/island/headers.rs#L167-L185)。丙的 `view` 还得成功返回按钮。

甲和丙的状态分开看。[查甲的页](../../../src/fuyu/app/fuyu/src/plugins/pages.rs#L20-L27)只排除 `Off` 和 `NotNeeded`。启动中、更新中、等待中或 `Broken` 的甲仍可能匹配。[收集丙的按钮](../../../src/fuyu/app/fuyu/src/plugins/headers.rs#L22-L43)时则跳过 `Off` 和 `Broken`。
