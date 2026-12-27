# 看文件落在哪个图标上

这是两份插件入口，共用一套文案。用 `drop-target` 作模板目录名，保留模板的包信息和图标。复制对应的入口和 [text](text) 目录。示例只保存目标和数量，不保存路径，不打开文件，也不启动程序。

## Rust 插件

入口用 [src/lib.rs](src/lib.rs)。保留模板的 `fuyu-plugin` 和 `serde`。用 [tests/page.rs](tests/page.rs) 替换模板的计数器测试，把 [drops.json](tests/drops.json) 放在它旁边。在 `Cargo.toml` 的 `[package.metadata.fuyu]` 下替换同名字段，缺的补上。

```toml
runtime = "rust"
points = [
  { kind = "plugin-window/v1", id = "bar", window = "small", edge = { side = "bottom", thickness = 160, length = 360 }, title = { zh = "文件落点", en = "Drop targets" } },
]
commands = [
  { id = "open", view = "bar", in_tray = true, title = { zh = "显示文件落点", en = "Show drop targets" } },
]
```

## Node 插件

入口用 [src/index.ts](src/index.ts)。保留模板的 `@fuyu/plugin`。把 [page.test.mjs](tests/page.test.mjs) 和 [drops.json](tests/drops.json) 放进 `tests/`。测试读取打包后的 `target/fuyu/drop-target/plugin.mjs`，里面带有中英文文案。在 `package.json` 的 `fuyu` 对象里替换同名字段，缺的补上。

```json
{
  "runtime": "node",
  "points": [
    { "kind": "plugin-window/v1", "id": "bar", "window": "small", "edge": { "side": "bottom", "thickness": 160, "length": 360 }, "title": { "zh": "文件落点", "en": "Drop targets" } }
  ],
  "commands": [
    { "id": "open", "view": "bar", "in_tray": true, "title": { "zh": "显示文件落点", "en": "Show drop targets" } }
  ]
}
```

## 试三次

启用后从托盘选「显示文件落点」。窗口常驻在工作区底边。宫格有三列，只画两个图标。把两个文件一起拖进宫格，在下面三个位置分别松手。

| 松手位置 | 消息里的 `row` | 预期显示 |
| --- | --- | --- |
| 编辑器 | `editor` | 编辑器 · 2 个文件 |
| 相册 | `photos` | 相册 · 2 个文件 |
| 宫格内的第三列空白 | 省略 | 无目标 · 2 个文件 |

三次的 `list` 都是 `dock`。`value` 是系统给出的路径数组，保留原顺序。Rust 读 `cx.row()` 和 `cx.value::<Vec<String>>()`。Node 读 `cx.row` 和 `cx.value`。普通列表用同一套写法，去掉宫格配置即可。

每个图标用固定的行 ID，换顺序也要保留。组头、空列表、还没取到的行、无法确认目标的旧画面都可能没有 `row`。旧主程序也可能只给路径。不要用当前选中项补目标。`Row.files` 是从行里往外拖文件用的。

两份测试用同一组消息检查 SDK 解码和示例的处理。前两次特意重复了一条路径，计数应为 3。第三次只有一个文件，也没有目标。消息样本不能验证系统拖放或图标命中，后两项要在窗口里试。
