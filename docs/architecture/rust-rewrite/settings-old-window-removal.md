# 旧设置窗移除

2026-12-28 做完：用户试过新窗后回「可以，删旧窗」，旧设置窗（`shell/settings/src/window/`）和切换开关 `OLD_WINDOW` 已删，所有入口只开 `FreshSettings`。保存的数据格式、页名别名不变，旧链接仍跳到对应的页。

下面 `S/` 指 `src/fuyu/app/shell/settings/src/`，`H/` 指 `src/fuyu/app/fuyu/src/`。

## 用户定不补的两样

- 插件页只列有问题的依赖服务，不列已就绪的。
- 搜索结果里不能直接拨开关。

## 以前旧窗的东西现在在哪

| 以前 | 现在 |
|---|---|
| `window::writes` 的写队列 | `S/writes.rs` |
| `window::hits`、`conditions`（搜索） | `S/search/` |
| `window::plugins` 的 `state`、`did` | `S/card_state.rs` |
| `Target` | `S/target.rs` |
| `CloseWindow` 等窗口动作 | `S/actions.rs` |
| `Entry::plugin_views`、`preview_values` | `S/view_mount/entry.rs` |
| 概览四张卡 | 侧栏角标、插件筛选、「改过的」面板、首页 |
| 插件设置、密钥、动态选项、自绘块 | `S/fresh/changes.rs`、`S/fresh/plugin_edit/`，挂载在 `H/settings/view_mount.rs` |
| 快捷键比对原值保存 | `S/fresh/command_keys.rs` |
| 开发者页 | 故障排查 |
| 记窗口位置（`Source::place`） | `S/fresh/size.rs`；旧键不读不改 |
| 旧窗示例用的假数据 | `shell/settings/examples/fresh/demo.rs` |
| 页面类测试 | `S/tests/`，公共帮手在 `S/tests/screen.rs` |

随旧窗一起删、没有替代的内部设施：岛设置存盘失败的跨窗回执（`island_failures`，新窗每次写盘失败自己报）、10 秒定位请求（`Target::take_focus`，程序里没人调用）。

## 和旧窗不一样的地方

- 顶层页按 Esc 不关窗，只清搜索或返回上一层。
- 已装插件页没有单个插件的「更新」按钮（市场页有），也不标运行时是 Rust 还是 Node。
- 没保存的代理草稿换页后还在（仍然要点保存才生效）。

## 删旧窗时发现、没改的新窗问题

- 按跳转打开插件页时，窗口会重读几次，插件自绘预览跟着重装。重装过的预览不再接收插件主动推的改动（`ViewSlot::accepts_edit` 只认同一页面第一次挂载的那份，见 `S/view_mount/host.rs` `join`）。
- 外观页开着辅助功能时，调试版会因为节点编号重复而崩（gpui「Duplicate a11y node id」）。
- 外观和主题的写入不提示旧文件另存到了哪。
