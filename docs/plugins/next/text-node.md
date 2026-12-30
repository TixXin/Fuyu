# 中英文文案

用户看得见的字都放 `text/zh.toml` 和 `text/en.toml`，两份的键一样。`fuyu plugin check` 会对照，少一个就报错。

```toml
[page]
total = "{n} 条"
empty = "还没有内容"
```

用 `env.text` 取，占位符自己替换：

```ts
view.text(env.text('page.total').replace('{n}', String(state.items.length)))
```

- `env.locale` 是 `zh-CN` 或 `en`，浮屿启动时按系统语言定，运行中不会变。
- 没有这个键时，界面上显示键本身。
- 清单里的名字不走这两份文件，直接写 `{ "zh": "…", "en": "…" }`。
- 文件里只能有 `[段]`、`键 = "文字"` 和整行 `#` 注释，不能写数组和多行字符串。
