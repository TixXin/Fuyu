# 聚焦顶栏布局 · `@fuyu/settings-spotlight`

为浮屿设置窗口提供一套**顶部居中搜索 + 卡片网格总览**布局，同时作为实验插槽 `settings.layout/v1` 的官方验证插件。

## 功能亮点

- **顶部居中搜索栏**：复用浮屿设置搜索（含拼音首字母与同义词），支持键盘 `↑`/`↓`/`Enter`/`Esc` 快速直达具体设置行。
- **卡片网格总览**：按「基础 / 功能 / AI Agent / 扩展 / 其他」分组平铺全部设置入口，顶部集成「快捷功能开关」胶囊一键启停内置模块。
- **同组横条 + 页内标签**：进入任意设置页后顶部展示同组兄弟页胶囊与页内子标签，无须反复返回总览；自动适配表单页（880px）与画廊页（1440px）两档宽度以及深浅主题。
- **零联网、纯窗口 UI**：仅声明 `settings.layout/v1`（当前为实验接口，开发版通过 `pnpm plugin:dev settings-spotlight` 挂载体验）。

---

# Spotlight Settings Layout · `@fuyu/settings-spotlight`

An alternative Fuyu Settings window layout with a **centered spotlight search bar and grouped category card grid**, also serving as the official dogfooding plugin for the experimental `settings.layout/v1` slot.

## Highlights

- **Centered Spotlight Search**: Powered by Fuyu's built-in settings search (with synonyms and pinyin initials) and full keyboard navigation (`↑`/`↓`/`Enter`/`Esc`).
- **Category Card Grid & Quick Feature Switches**: Browse all settings by group with an inline quick-toggle strip at the top.
- **Sibling Ribbon & Sub-tabs**: Jump directly between sibling pages and tabs inside a group while respecting standard (880px) and wide (1440px) page widths and dark/light themes.
- **Offline UI-Only**: Uses only `settings.layout/v1` (currently experimental; mount in dev builds via `pnpm plugin:dev settings-spotlight`).
