# 自己的窗口

插件可以开自己的窗口，和岛分开放。先在清单的 `points` 里写一条 `plugin-window/v1`，再用 `island/v1` 打开。

## 有哪几种

| `window` | 样子 | 适合 |
|---|---|---|
| 不写，或 `normal` | 普通窗口，760 × 540，能缩放 | 要用一阵子的界面 |
| `popup` | 弹窗，点别处就收，能用图钉固定 | 划词结果、快速输入 |
| `small` | 小窗，一直开着，默认置顶 | 倒计时、悬浮的读数 |
| `side` | 跟在另一扇窗旁边的预览 | 列表旁边看详情 |
| `taskbar` | Windows 任务栏上的小条 | 网速、歌词 |

里面默认都用组件画。**只有普通窗口**还能换成[网页](https://fuyu.tix.xin/zh/docs/next/rust/web-page/)或[原生页面](https://fuyu.tix.xin/zh/docs/next/rust/native-page/)，怎么选见[画界面的四种办法](drawing.md)。

## 开一扇

<!-- only:rust -->
**Rust**

```toml
uses = ["island/v1"]
points = [
  { kind = "plugin-window/v1", id = "doc", title = { zh = "文档", en = "Document" } },
]
```

依赖加上 `fuyu-contracts-island`，在用户点按钮时打开：

```rust
use fuyu_contracts_island::{IslandV1, OpenWindow};
use fuyu_plugin::api::Caller;

let island = cx.service::<IslandV1>();
cx.send(async move {
    island.open_window(Caller::default(), OpenWindow::new("doc".into())).await
});
```

窗口里的内容还是由 `view` 返回，用 `surface.point == Point::Window` 认出来，`surface.id` 是哪一扇。
<!-- /only -->

<!-- only:node -->
**Node**

```json
{
  "uses": ["island/v1"],
  "points": [
    {
      "kind": "plugin-window/v1",
      "id": "doc",
      "title": { "zh": "文档", "en": "Document" }
    }
  ]
}
```

在用户点按钮时打开：

```ts
const island = cx.service(IslandV1)
cx.run(island.open_window({ window: 'doc' }), () => 'opened')
```

窗口里的内容还是由 `view` 返回，用 `surface.point === points.Window` 认出来，`surface.id` 是哪一扇。
<!-- /only -->

清单里还能写这些：

| 键 | 作用 |
|---|---|
| `width`、`height` | 打开时多大。弹窗和小窗各 240 到 900，默认 380 × 559 |
| `at` | `"pointer"` 在鼠标旁，`"center"` 在屏幕中间。用户挪过以后，小窗记住位置 |
| `beside` | 侧预览跟着哪扇窗，填那扇窗的 id |
| `hide_from_capture` | 写 `true` 不让截屏和录屏拍到，系统做不到时打不开 |

- 抢焦点的窗口只能在用户操作里开。后台只能开不抢焦点的小窗。
- 每个插件最多同时开 8 扇，隐藏的也算。
