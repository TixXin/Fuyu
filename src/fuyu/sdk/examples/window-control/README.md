# 用同一份声明开两扇窗

用插件模板的岛页当控制面板。两种写法选一种，保留模板里的图标和包信息，把这里的 [text](text) 目录复制到插件根目录。示例没有单独的包清单。

## Rust 插件

用 [src/lib.rs](src/lib.rs) 替换模板入口。依赖用 `fuyu-plugin`、`fuyu-contracts-island` 和开启 `derive` 的 `serde`。在 `Cargo.toml` 的 `[package.metadata.fuyu]` 里填入以下字段。

```toml
runtime = "rust"
uses = ["island/v1"]
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "窗口", en = "Windows" } },
  { kind = "plugin-window/v1", id = "doc", window = "normal", title = { zh = "文档", en = "Document" } },
]
```

## Node 插件

用 [src/index.ts](src/index.ts) 替换模板入口。保留 `@fuyu-app/plugin` 依赖，在 `package.json` 的 `fuyu` 对象里填入以下字段。

```json
{
  "runtime": "node",
  "uses": ["island/v1"],
  "points": [
    { "kind": "island.page/v2", "id": "main", "title": { "zh": "窗口", "en": "Windows" } },
    { "kind": "plugin-window/v1", "id": "doc", "window": "normal", "title": { "zh": "文档", "en": "Document" } }
  ]
}
```

## 在岛页上试

1. 点「打开两扇窗」。第一扇用默认实例 `doc`。第二扇传 `window = "doc"` 和 `instance = "two"`，拿到的本地编号是 `doc#two`。再点会唤起已有实例。
2. 点「移动第二扇窗并改名」，再点「开启点穿」。岛页上的按钮仍能用。左上角坐标在 Windows 用物理像素，在 Mac 用点。宽高用逻辑像素。
3. 点「隐藏」，再点「查询窗口」。方括号里仍有两个编号。点「显示并恢复点击」让第二扇窗重新接收鼠标操作。
4. 点「关闭第二扇窗」。关闭请求的 `window` 填完整编号 `doc#two`。最后一条变动显示「已关闭」，查询结果只剩 `doc`。手动关窗后也可以点「查询窗口」刷新列表。

启动时订阅 `window_changed`，每条事件只描述自己的一扇窗。`visible = false` 可能只是隐藏，`closed = true` 才表示已销毁。打开、恢复显示和开启点穿要由用户操作触发。调用失败时，方括号里显示错误码。没有窗口宿主时，默认实例沿用旧开关窗方式，具名实例、修改、查询和订阅会报 `unsupported`。
