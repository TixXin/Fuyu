# 把已有的 HTML 显示成正文

[Rust 插件](rust/src/lib.rs)和 [Node 插件](node/src/index.ts)都读 [sample.json](sample.json)。两份示例的清单都声明了 `text/v1` 和 `shell-integration/v1`。前者在后台读正文，后者只在点击按钮时用。Windows 和 macOS 共用解析代码。

## 调用

Rust 从 `fuyu_system_data::text` 引入 `HtmlRequest`、`Text` 和 `TextV1`。把调用交给 `cx.run`。

```rust
let request = HtmlRequest::new(html).with_base_url(base_url);
let service = cx.client::<TextV1>();
cx.run(async move { service.html(Caller::default(), request).await }, Act::Received);
```

Node 从 `@fuyu-app/plugin` 引入 `TextV1`。请求和答复类型是 `System.DataTextHtmlRequest` 和 `System.DataTextArticle`。

```ts
cx.run(cx.service(TextV1).html({ html, baseUrl }),
  article => ({ type: 'received', article }),
  () => ({ type: 'received', article: null }))
```

基准网址可以省略。示例里的 `../tides` 会补成 `https://example.org/coast/tides`。没有有效基准时只认绝对网址。网页自己的 `base` 标签不生效。服务不请求网页、图片或链接。

## 显示和回退

- 按 `blocks` 顺序画。标题 `heading` 用加粗文字，段落 `paragraph` 用普通文字，连续的 `list-item` 合成列表。未知块只显示文字。
- `text` 保留链接文字。把 `links` 里的 `label` 画成按钮，点击后才把对应的 `url` 交给系统。打开失败会在页面上提示。正文和按钮标题都当纯文字，不再送给 Markdown 或 HTML。
- 空数组且 `truncated` 为假时显示“没有可显示的正文”。`truncated` 为真时提示只显示了部分正文，即使一块都没读到。
- 旧宿主回 `no-method`、旧实现回 `unsupported`，或调用失败时，显示素材自带的 `plain`。真实插件可用邮件的纯文字部分或订阅摘要。不要把原始 HTML 作为回退内容。

## 范围

HTML 最多 256 KiB，基准网址最多 2 KiB。超出输入上限回 `bad-params`。只保留有效的 HTTP 和 HTTPS 网址，每条最多 2 KiB。其余链接只留文字。

正文、链接文字和网址共用 32 KiB，按 UTF-8 算。最多 128 块、64 条链接、64 层标签。解析分段进行，连续约 16 KiB 没读完一个标记，或分段时发现已用 500 毫秒，也会提前结束并标记截断。

实体解码一次，`br` 换行，连续空白合并。图片最多留替代文字。脚本、样式、表单和嵌入内容跳过。不还原 CSS、字体、标题级别、列表编号和缩进、表格布局或预格式化空白。破损标签按顺序尽量读取，结果可能和浏览器排版不同。

[Rust 示例用例](rust/tests/page.rs)和 [Node 示例用例](node/test/page.test.mjs)用假宿主确认显示和点击行为。Rust 用 [FakeText](../../system/data/src/text.rs) 的 `answer_html` 排入答复，用 `asked_html` 查看请求。Node 用例读取开发工具打包后的示例入口。
