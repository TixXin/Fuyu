pub(super) const HELP: &str = concat!(
    r#"自画设置块 / Custom settings blocks
查找 / Lookup · fuyu plugin docs settings.page/v2  ·  fuyu plugin docs settings.page
旧设置窗 → 插件 → 选择插件。Windows 和 macOS 共用接口。新窗和热更新后的表现请另行核对。
Classic Settings → Plugins → select the plugin. Windows and macOS share this API. Check the new window and hot reload separately.
三种写法选一种，合进已有清单。保留其他接入点，不要重复声明 sample。旧清单省略 runtime 时按 rust 读。Node 插件要明写 node。
Choose one example and merge its entries into existing arrays. Keep other points and declare sample once. Missing runtime defaults to rust. Specify node explicitly.

1. 最小入口 / Point only
只写 points，旧窗补一个 id 和 view_id 都为 sample 的 view。仍要实现 view。
With just points, the classic window supplies a view block with id and view_id set to sample. Implement view to draw it.

Rust 插件 / Rust plugin · Cargo.toml
```toml
[package.metadata.fuyu]
runtime = "rust"
points = [{ kind = "settings.page/v2", id = "sample", title = { zh = "效果", en = "Result" } }]
```
Node 插件 / Node plugin · package.json
```json
{
  "fuyu": {
    "runtime": "node",
    "points": [{ "kind": "settings.page/v2", "id": "sample", "title": { "zh": "效果", "en": "Result" } }]
  }
}
```

2. 指定高度和失败提示 / Explicit view with height and fallback
view 显示插件自己的画面，不替换草稿。 / A view shows plugin content without draft substitution.

Rust 插件 / Cargo.toml
```toml
[package.metadata.fuyu]
runtime = "rust"
points = [{ kind = "settings.page/v2", id = "sample", title = { zh = "效果", en = "Result" } }]
settings_blocks = [
  { id = "swatch", kind = "view", view_id = "sample", height = 144, fallback = { zh = "暂时无法显示", en = "Unavailable" } },
]
```
Node 插件 / package.json
```json
{
  "fuyu": {
    "runtime": "node",
    "points": [{ "kind": "settings.page/v2", "id": "sample", "title": { "zh": "效果", "en": "Result" } }],
    "settings_blocks": [
      { "id": "swatch", "kind": "view", "view_id": "sample", "height": 144, "fallback": { "zh": "暂时无法显示", "en": "Unavailable" } }
    ]
  }
}
```

前两例可先在 view 里返回一行文字，确认入口能显示。 / In either example, return a line of text to check the point.
Rust · fn view(&self, _: &Surface, _: &Env) -> Node { text("Fuyu").into() }
Node · view() { return view.text('Fuyu') }

3. 普通表单与预览同组 / Form and preview in one group
在「标签」组编辑文字。普通设置 caption 由宿主校验和保存。点按钮只试色，离页恢复原色。
Edit the text in Label. Fuyu validates and saves caption. The button tries a color until you leave.
以下是 sdk/examples/settings-view 的完整清单和入口。依赖路径相对各自的示例目录。
These manifests and entry files come from sdk/examples/settings-view. Dependency paths are relative to each example.

Rust 插件 / Rust plugin · rust/Cargo.toml
```toml
"#,
    include_str!("../../../examples/settings-view/rust/Cargo.toml"),
    r#"
```
Node 插件 / Node plugin · node/package.json
```json
"#,
    include_str!("../../../examples/settings-view/node/package.json"),
    r#"
```

接线和排错 / Wiring and troubleshooting
• 找不到块时先查 fuyu plugin docs，再运行 fuyu plugin check <dir>。对照清单报错里的 points[i] 和 settings_blocks[i]。
  Missing block? Check fuyu plugin docs and run fuyu plugin check <dir>. Look up points[i] and settings_blocks[i] in the manifest.
• 每插件最多 4 个 settings.page/v2。接入点 id 唯一。块的 view_id 必须指向本插件的接入点，每个点最多配一个块。
  Declare up to four distinct settings.page/v2 ids. Match view_id to a local settings point and use it at most once.
• 块 id 不能与其他块、普通设置 key 或自动补出的块同名。名字非空，不含空白或控制字符。
  Block ids must avoid other blocks, setting keys and implicit blocks. Use nonempty names without whitespace or control characters.
• section 填 settings_groups 的 id。组内普通项和块按 order 从小到大排，默认 0。
  Use a settings_groups id for section. Ordinary fields and blocks sort by ascending order (default 0).
• 块的 view_id、watch、height、fallback 只用于 view 和 preview。height 用整数逻辑像素，80–360，默认 160。
  Only view and preview blocks take view_id, watch, height and fallback. Integer height is 80–360 logical pixels (default 160).
• watch 可省，填本插件已有的非密码设置键。只有 preview 会在宿主本地把有效、可编辑的字符串填到同 key 的 form 只读 status 文字里。
  Optional watch lists local non-password setting keys. Only preview substitutes valid, editable strings into matching read-only form status text on the host.
  文件、文件夹不参与。草稿不会交给插件。重画不会写回设置。
  Files and folders are excluded. Plugins never receive form drafts. A redraw does not save settings.
• 插件未运行时点「启动并重试」。块加载失败时看 fallback 和「重试」，检查 view 返回的树和重复的输入框 key。fallback 可省，写时 zh 和 en 都不能为空。
  Use Start and retry if stopped. For a failed block, look for the fallback and Retry. Check the tree and duplicate input keys. Supply nonblank zh and en for optional fallback.

画面和动作 / Views and actions
用动作的 surface（sample，无实例）检查可见性，再改临时状态并重画。visible 收到 false 时清理。
Check the action surface (sample, no instance) before changing temporary state and redrawing. Clear it on visible(false).

sdk/examples/settings-view/rust/src/lib.rs
```rust
"#,
    include_str!("../../../examples/settings-view/rust/src/lib.rs"),
    r#"
```
sdk/examples/settings-view/node/src/index.ts
```ts
"#,
    include_str!("../../../examples/settings-view/node/src/index.ts"),
    r#"
```
两份示例各自的文案 / Text files in each plugin
text/zh.toml
"#,
    include_str!("../../../examples/settings-view/rust/text/zh.toml"),
    "\ntext/en.toml\n",
    include_str!("../../../examples/settings-view/rust/text/en.toml"),
    r#"
长列表按 [from, to) 取行，每次最多 60 行。只改行内容时用下列方法。
For long lists return up to 60 rows in [from, to). Use the following calls for row-only changes.
Rust · fn rows(&self, request: RowsRequest<'_>) -> Vec<Row> · cx.only_rows_changed(&surface, "log")
Node · rows(state, surface, list, from, to, env) · cx.onlyRowsChanged(surface, 'log')
详见 / Guides · sdk/GUIDE.md (7) · sdk/node/GUIDE.md (2)"#,
);
