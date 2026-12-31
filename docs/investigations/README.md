# 排查与实测

对**我们自己的应用**做的排查、技术验证、实测和验收；外部资料放 [research/](../research/README.md)。

按主题分子文件夹，新文件放进最贴近的一个：

| 文件夹 | 放什么 |
|---|---|
| `performance/` | 性能、内存、启动、空闲占用、抖动、延迟的审计和基线 |
| `testing/` | 测试审计、回归断言、CI 抖动、真机实测清单和验收 |
| `plugins/` | 插件平台的可行性、原型、验收和官方插件审计 |
| `settings/` | 设置页的信息架构、体验审计、无障碍、文字缩放 |
| `macos/` | Mac 上的岛贴靠、内存、原生玻璃、聊天软件 |
| `agent/` | AI 代理岛上交互的记录 |
| `release/` | 更新、发版复盘、构建环境、测试版前后的群反馈整理（如 [beta-0.3.18-group-feedback.md](release/beta-0.3.18-group-feedback.md)） |
| `features/` | 具体功能的方案与实测：歌词、聊天来源、系统监控、微信白名单 |
| `meta/` | 文档体检、改名清理、开发版问题清单 |
| `mobile/` | 手机 App 的走查和实测 |
| `rust-rewrite/` | 纯 Rust 版动工前十二样小样（M0）的结论，已结束，见 [README](rust-rewrite/README.md) |
| `previews/` | 还在用或还没定的设计预览页（HTML）；设计落地后删，历史里能找回 |
| `plugin-shots/` | 插件截图生成器和样例，被 `fuyu-plugin shots` 与 `docs/plugins/screenshots.md` 用 |
| `assets/` | 排查文引用的图片，例如 GPUI 试验里输入法候选框的截图 |
