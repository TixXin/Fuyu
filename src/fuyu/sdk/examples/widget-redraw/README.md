# 两张计量卡，各改各的

在桌面放两份「计量卡」。读数旁边是主程序给的实例号。点左边的「换单位」，只有左边从毫升换成升。点右边的「+100 毫升」，只请求修改右边的读数。等主程序下发新帧，再显示新数值。

用 [src/lib.rs](src/lib.rs) 和 [text](text) 替换 Rust 插件模板的同名内容。保留模板的包信息、图标、`fuyu-plugin` 和开启 `derive` 的 `serde`。在 `[package.metadata.fuyu]` 里只声明一次组件。

```toml
points = [
  { kind = "widget/v2", id = "meter", title = { zh = "计量卡", en = "Meter" }, sizes = ["m", "l"] },
]
```

## 看一轮消息

新卡缺少 `ml` 时从 0 开始。在桌面 A 点一次「+100 毫升」，在桌面 B 点两次。每次等读数变了再点。A 现在是 100 毫升，B 是 200 毫升。

假设 A 是 `desktop/1`，B 是 `desktop/2`，B 的版本是 2。首页 C 是 `1`，和 A 的实例号不同。三份共用 `widget/v2` 和 `meter`。实际编号由主程序分配，原样保存，不拼前缀。

下表每行单独算一批。只列插件发出的刷新和配置消息。`Changed(A)` 表示整卡，`Changed(B, samples)` 表示只重取 B 的列表行。

| 操作 | 本批预期消息 | 画面 |
| --- | --- | --- |
| A 换单位 | `Changed(A)` | A 显示 0.100 升，B 仍是 200 毫升。单位只在插件内存里保留。 |
| B 点「+100 毫升」 | `WidgetUpdate(instance="desktop/2", expected_revision=2, patch={"ml":300.0})` | 不额外发 `Changed`。若下一帧是 300 毫升、版本 3，B 才显示 300 毫升。 |
| B 已收到版本 3，又点到版本 2 的旧按钮 | `Changed(B)` | 跳过旧请求，重取 B。 |
| A 隐藏后点 B 的「刷新」 | `Changed(B)` | A 重开时等自己的新帧。B 的配置不会借给 A。 |
| C 点「刷新」 | `Changed(C)` | 两张桌面卡都不动。 |

如果在 B 还是版本 2 时连点两次「+100 毫升」，中间没收到新帧，就会发两条同版本的请求。第一条一旦生效，第二条的版本就过期了。SDK 不猜下一版，也不自动重试。配置请求和重画都没有落盘回执。点「刷新」可以重新读当前值。

## 一个动作指定多份

从卡片动作的 `cx.surface().cloned()` 或 `visible` 回调保存完整的 `Surface`。下面的 `a`、`b` 都带实例号。若两份都要重画，在同一动作里写两次。

```rust
cx.redraw(&a);
cx.redraw(&b);
```

预期各收一条 `Changed(A)` 和 `Changed(B)`。如果你的卡片还有按需取行的 `samples` 列表，可以混用两种通知。

```rust
cx.only_rows_changed(&a, "samples");
cx.only_rows_changed(&b, "samples");
cx.redraw(&a);
```

预期只剩 `Changed(B, samples)` 和 `Changed(A)`。把整卡通知移到最前面，结果一样。下一动作若改的是共享状态，省略定向调用即可。所有可见卡片和普通页都会重画。

## Rust 和 Node 怎么写

| 要做的事 | Rust 插件 | Node 插件 |
| --- | --- | --- |
| 在这张计量卡的点击回调里重画自己 | `cx.redraw(&Surface::new(Point::Widget, "meter"))` | `cx.redraw()` |
| 指定一份 | `cx.redraw(&a)` | `cx.redraw(a)` |
| 只取列表行 | `cx.only_rows_changed(&b, "samples")` | `cx.onlyRowsChanged(b, "samples")` |
| 只发配置请求 | `cx.only_update_widget(&instance, revision, patch)` | `cx.updateWidget(instance, revision, patch)` |

- Rust 只给同一接入点、同一声明 id 补当前实例。普通页 `Surface::page("meter")` 不会借到卡片的编号。`post` 和 `run` 返回的动作没有当前实例，两种语言都应传完整目标。
- 找不到组件实例时，Rust 跳过这条通知。`redraw` 和 `only_rows_changed` 仍会取消本次默认重画。`rows_changed` 单独用时保留默认重画。
- 若延迟动作带回完整的 A，即使 A 已隐藏，SDK 仍只发指向 A 的通知。主程序只画仍在显示的实例。
- Rust 的版本号用 `u64`，Node 用 `bigint`。有当前实例时，局部配置请求只能写这一份。Rust 的 `only_update_widget` 遇到空编号或其他实例会跳过请求。更多 Node 写法见[多份组件示例](../../node/examples/widget-instances/README.md)。
- 旧 Rust SDK 继续用 `cx.update_widget(&instance, revision, patch)`，默认重画所有可见面。只改列表仍可用 `cx.only_rows_changed(&a, "samples")`。要只重画整张 A 或只发请求，更新 SDK 后重编插件。旧主程序没给组件帧时，示例只显示升级提示。

[消息用例](../../plugin/tests/widget_redraw.rs)用 `Runtime::turn` 查看一批消息，覆盖同名普通页、延迟动作、隐藏重开、整卡和列表合并、重复写入以及旧接口。
