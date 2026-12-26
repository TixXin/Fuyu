# 先选屏幕，再选布局

[Rust 插件](rust/src/lib.rs#L68)和 [Node 插件](node/src/index.ts#L48)可以一起装。两份示例的设置键都叫 `screen` 和 `layout`。插件详情里显示当前结果，不开窗口，不操作岛。下拉框的查询和预览各走各的。

## 插件怎么答

两份清单见 [Cargo.toml 第 30 行](rust/Cargo.toml#L30)和 [package.json 第 23 行](node/package.json#L23)。

- `screen` 用 `options_from = "screens"`，没有依赖。回答当前连接的屏幕。默认的「跟随主屏」写在清单里。
- `layout` 用 `options_from = "layouts"`，`depends_on = ["screen"]`。从 `query.values` 读这次的屏幕。按可用区域的方向，横屏给单格、两列、三列，竖屏给单格、两行、三行。返回的 `key` 要照抄 `query.key`。
- 每次查询都取一次 `screen/v1` 的 `displays`，首次打开不用等订阅。订阅用来刷新预览。Windows 的尺寸是物理像素，macOS 是点，不再乘缩放倍数。ID 只保证本次连接，拔掉后暂用主屏，再找不到就用列表第一块。没有屏幕时回空列表。原布局不合用时预览暂用单格，不改已存值。重新接屏后刷新两个下拉框，核对 ID 和尺寸。见[屏幕契约第 11、39 行](../../system/capture/src/screen.rs#L11)、[Rust 第 15–48、79–92 行](rust/src/lib.rs#L15)和 [Node 第 8–35、52–64 行](node/src/index.ts#L8)。

Rust 的 [Plugin::settings_options](../../plugin/src/lib.rs#L111) 收到当前实例的只读引用。用 `Box::pin(async move { ... })` 返回结果，等服务前先取出客户端。Node 的 [settingsOptions](../../node/index.d.ts#L97) 可直接返回结果，也可返回 Promise。把 `cx.signal` 传给异步调用。两边只凭状态就能算出候选时，不必调用服务。不要把请求或值写进日志。

## 设置端怎么接

下面只演示一趟问答。传同一插件的 `Entry`，依赖设置已经写完。窗口里应把查询快照带出界面，回包时重新按插件 ID 找条目。

```rust
use app_kernel::Kernel;
use app_shell_settings::Entry;
use fuyu_api::Failure;

async fn load(kernel: &Kernel, entry: &mut Entry, key: &str) -> Result<bool, Failure> {
    let Some(query) = entry.query(key) else { return Ok(false) };
    let options = kernel.settings_options(entry.plugin.clone(), query.clone()).await?;
    Ok(entry.receive_options(query, options))
}
```

在 [app/fuyu/src/plugins/settings_view.rs 第 52–68 行](../../../app/fuyu/src/plugins/settings_view.rs#L52) 调用 `connect_plugin_pages` 前，可以给 `SettingsWindow` 接上查询。每个窗口对同一个内核只订阅一次。[再次唤起窗口](../../../app/fuyu/src/settings.rs#L91)也会走这里，换内核要先释放旧订阅。

```rust
let source = Arc::clone(&kernel);
settings.connect_plugin_options(
    move |plugin, query| source.settings_options(plugin, query),
    window,
    cx,
);
```

上面两段是接入示意。下面的路径从 `src/fuyu/app/` 算起。

| 时机 | 接入位置和处理 |
| --- | --- |
| 首次加载和手动刷新 | [shell/settings/src/spec.rs 第 97–104 行](../../../app/shell/settings/src/spec.rs#L97) 给动态字段加刷新行。[kit/src/form/blocks.rs 第 138–158 行](../../../app/kit/src/form/blocks.rs#L138) 发 `FormAction::Load`。在 [window/writes.rs 第 433–464 行](../../../app/shell/settings/src/window/writes.rs#L433) 接收。若订阅晚于首帧，给当前页的刷新行调一次 `form.retry`。 |
| 切换屏幕 | [store.rs 第 160–180 行](../../../app/shell/settings/src/store.rs#L160) 用依赖生成版本和查询。[window/mod.rs 第 575–604 行](../../../app/shell/settings/src/window/mod.rs#L575) 先重画，再异步写入。等本次写入完成，确认还是同一请求，再取 `query`。如果先查到了 `cancelled`，写完后只刷新仍有效的那一行。 |
| 新设置页 | [fresh/mod.rs 第 145–147 行](../../../app/shell/settings/src/fresh/mod.rs#L145) 的表单订阅处也要接 `FormAction::Load`。在 [fresh/changes.rs 第 17–29、53–64 行](../../../app/shell/settings/src/fresh/changes.rs#L17) 等 `writing.clone()`，按插件 ID 从 `known.facts.entries` 找回条目，收下结果后 `fill`。 |
| 离页、切换插件或再次请求 | 按插件 ID 和字段键保管任务。[window/writes.rs 第 447–463 行](../../../app/shell/settings/src/window/writes.rs#L447) 目前会 `detach`。改为用 [Form::on_leave 第 122 行](../../../app/kit/src/form/blocks.rs#L122) 取消该次任务，或用可中断的 Future。释放查询 Future 会触发[内核取消第 108–114 行](../../../app/kernel/src/shared.rs#L108)。保留窗口的 8 秒时限。 |
| 回包 | 先检查插件 ID、页面和 `form.current(key, request)`，再调 [Entry::receive_options 第 186–205 行](../../../app/shell/settings/src/store.rs#L186)。即使从 A 切到 B 又切回 A，也要比请求编号。失败和过期都不能覆盖新值。成功只更新候选，旧选择和默认值由表单补回。 |

## 回退和排查

[内核第 8–92 行](../../../app/kernel/src/kernel/settings_options.rs#L8) 校验本插件清单。[实例队列第 117–157 行](../../../app/kernel/src/unit/pump.rs#L117) 核对当前依赖，取消同字段的旧查询。消息复用 [Call 第 171–186 行](../../api/src/message.rs#L171)，直接送到这个实例。不需要在 `provides` 注册任何服务。旧主程序不发查询时，插件仍能使用清单默认值和原设置，不能指望旧界面会刷新。

| 结果 | 处理 |
| --- | --- |
| 成功，`items = []` | 查询成功，当前没有候选。保留旧选择。 |
| `not-found`、`bad-params` | 找不到插件或键，或种类、来源、依赖不符合清单。检查 `choice`、`select`、`multi` 及依赖声明。 |
| `unsupported` | 旧包或作者没实现回调。保留已有选项和原值。 |
| `bad-result` | 键不一致或候选不合规。按 [Setting::check_options 第 121–145 行](../../api/src/setting_value.rs#L121) 排查，数字 1 和字符串 "1" 也会撞号。 |
| `cancelled`、`timeout`、`not-ready`、`peer-gone` | 请求过期、超时、插件不可用或中途退出。丢弃旧结果，不自动代选。 |

用例见 [内核第 164 行](../../../app/kernel/src/kernel/settings_options.rs#L164)、[Rust 示例](rust/tests/options.rs#L37)和 [Node 示例](node/test/options.test.mjs#L25)。
