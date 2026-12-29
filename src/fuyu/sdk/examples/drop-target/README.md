# 分清文件落在哪个宫格、哪个图标上

“固定”和“正在运行”都有编辑器，行号都叫 `editor`。两个宫格共用 `dock-files`。示例只保存列表、目标和数量，不保存路径，不打开文件，也不启动程序。

用 `drop-target` 作模板目录名，保留模板的包信息和图标。复制对应的入口和 [text](text) 目录。

## Rust 插件

入口用 [src/lib.rs](src/lib.rs)。保留模板的 `fuyu-plugin` 和 `serde`。用 [tests/page.rs](tests/page.rs) 替换模板的计数器测试，把 [drops.json](tests/drops.json) 放在它旁边。在 `Cargo.toml` 的 `[package.metadata.fuyu]` 下替换同名字段，缺的补上。

```toml
runtime = "rust"
points = [
  { kind = "plugin-window/v1", id = "bar", window = "small", edge = { side = "bottom", thickness = 200, length = 560 }, title = { zh = "文件落点", en = "Drop targets" } },
]
commands = [
  { id = "open", view = "bar", in_tray = true, title = { zh = "显示文件落点", en = "Show drop targets" } },
]
```

## Node 插件

入口用 [src/index.ts](src/index.ts)。保留模板的 `@fuyu-app/plugin`。把 [page.test.mjs](tests/page.test.mjs) 和 [drops.json](tests/drops.json) 放进 `tests/`。测试读取打包后的 `target/fuyu/drop-target/plugin.mjs`，里面带有中英文文案。在 `package.json` 的 `fuyu` 对象里替换同名字段，缺的补上。

```json
{
  "runtime": "node",
  "points": [
    { "kind": "plugin-window/v1", "id": "bar", "window": "small", "edge": { "side": "bottom", "thickness": 200, "length": 560 }, "title": { "zh": "文件落点", "en": "Drop targets" } }
  ],
  "commands": [
    { "id": "open", "view": "bar", "in_tray": true, "title": { "zh": "显示文件落点", "en": "Show drop targets" } }
  ]
}
```

## 在窗口里试

启用后从托盘选「显示文件落点」。窗口常驻在工作区底边。两个宫格各有三列。把两个文件一起拖进宫格，在下面几个位置分别松手。

| 松手位置 | `list` | `row` | 预期显示 |
| --- | --- | --- | --- |
| 左边的编辑器 | `dock` | `editor` | 固定 · 编辑器 · 2 个文件 |
| 右边的编辑器 | `running` | `editor` | 正在运行 · 编辑器 · 2 个文件 |
| 左边的相册 | `dock` | `photos` | 固定 · 相册 · 2 个文件 |
| 左边第三列空白 | `dock` | 省略 | 固定 · 无目标 · 2 个文件 |
| 右边第三列空白 | `running` | 省略 | 正在运行 · 无目标 · 2 个文件 |

Rust 读 `cx.list()`、`cx.row()` 和 `cx.value::<Vec<String>>()`。Node 读 `cx.list`、`cx.row` 和 `cx.value`。Windows 和 macOS 都交完整路径数组。保留分隔符、顺序和重复项。普通列表去掉宫格配置即可。多实例还要核对 `cx.surface()` 或 `cx.surface` 里的 `instance`。

列表和行都用稳定的 ID，换顺序也要保留。组头、空列表、还没取到的行、无法确认目标的旧画面都可能没有 `row`。旧主程序也可能省略行号。不要用选中项补目标。示例把缺失或 `null` 的行号显示为“无目标”。遇到空字符串行号、陌生列表、该列表里没有的行或错误的路径类型，就保留上次结果。普通表单只有字段键，没有列表，也不会改变结果。`Row.files` 用于往外拖文件。

## 在假主程序里试

两份测试都把 [drops.json](tests/drops.json) 直接送进 SDK，核对解码和显示结果。另有用例通过假主程序指定落点。下面的 `bar` 是窗口实例，`paths` 是虚构的完整路径数组。

| 落点 | Rust | Node |
| --- | --- | --- |
| 固定的编辑器 | `host.drop_files_on(&bar, "dock", "editor", &paths)` | `host.dropFilesOn(bar, 'dock', 'editor', paths)` |
| 正在运行的编辑器 | `host.drop_files_on(&bar, "running", "editor", &paths)` | `host.dropFilesOn(bar, 'running', 'editor', paths)` |
| 正在运行的空白处 | `host.drop_files(&bar, "running", &paths)` | `host.dropFiles(bar, 'running', paths)` |

指定行时，假主程序只查这次渲染里该列表自带的 `rows`。传空行号、指定不存在的列表或行、拖给不收文件的列表都会报错。它不请求分页，也不记住以前单独取过的页。要模拟分页未到或画面过期后只收到路径的情况，用不带行号的调用。

假主程序不按坐标找图标，不判断旧画面是否有效，也不从系统取路径或检查文件是否存在。系统拖放、坐标命中和重画时机要在两端真机上试。
