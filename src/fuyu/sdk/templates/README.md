# 插件模板

`fuyu plugin new` 默认生成计数器。它也是 `--template page`，源文件和共用文件放在 `../cli/template/`。

这里的 `basic`、`settings`、`service`、`command` 各有插件和测试。需要额外清单项的模板在自己的 `metadata.toml.tmpl` 里写。文案和依赖由 `../cli/src/new.rs` 配好。
