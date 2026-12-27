# 先选屏幕，再选布局

在插件清单里声明两个下拉框，再实现一个查询回调。旧设置窗会自动取候选、接收结果和取消过期请求。插件作者不用改窗口，也不用在 `provides` 里注册服务。两份示例可以一起装。

## 选一种写法

- **Rust 插件**。在 [Cargo.toml](rust/Cargo.toml) 的 `[package.metadata.fuyu]` 里写 `runtime = "rust"`。[rust/src/lib.rs](rust/src/lib.rs) 用 `fuyu_plugin::export!(Demo)` 导出插件。在 `Demo` 的 [`Plugin::settings_options`](../../plugin/src/lib.rs) 里先用 `cx.service::<ScreenV1>()` 取客户端，再用 `Box::pin(async move { ... })` 返回任务。查询取消时，SDK 会丢弃任务。
- **Node 插件**。在 [package.json](node/package.json) 的 `fuyu` 里写 `"runtime": "node"`。`main` 指向 [node/src/index.ts](node/src/index.ts)。在 `definePlugin` 里实现 [`settingsOptions(state, query, cx)`](../../node/index.d.ts)。可以直接返回结果，也可以返回 Promise。示例用 `cx.service(ScreenV1).displays(null, { signal: cx.signal })`，让异步调用也能收到取消信号。

两份清单都在 `uses` 里列出 `screen/v1`，在 `settings` 里声明以下两项。两边的回调都用 `choices` 按 `query.key` 和 `query.options_from` 分派。

| 字段（`kind` 都是 `select`） | 清单里的声明 | 回调怎么答 |
| --- | --- | --- |
| `screen` | `options_from` 为 `"screens"`，不写 `depends_on`。默认值 `"primary"` 对应静态选项「跟随主屏」。 | `query.values` 为空。每块屏幕返回一项，用 ID 作 `value`，在 `zh` 和 `en` 里显示 ID 和尺寸。 |
| `layout` | `options_from` 为 `"layouts"`，`depends_on` 为 `["screen"]`。默认值和静态选项都是 `"1 × 1"`。 | Rust 从 `query.values.get("screen")` 取值，Node 读 `query.values.screen`。可用区域宽不小于高就给一至三列，否则给一至三行。 |

[`SettingsQuery`](../../api/src/settings_blocks.rs) 的 `values` 只含 `depends_on` 指定的普通设置。表单取上次读到或保存成功的值，没设过就用默认值。未保存的草稿不会传进来。返回 `SettingsOptions` 时照抄 `query.key`，把候选放在 `items` 里。候选格式和清单的 `options` 一样。[写回值要唯一](../../api/src/setting_value.rs)，数字 `1` 和字符串 `"1"` 也算重复。

每次查询都调用 [`screen/v1` 的 `displays`](../../system/capture/src/screen.rs)。`start` 里的 `cx.watch` 供预览用，首次查询不用等它。Windows 用物理像素，macOS 用点，都不用再乘缩放倍数。屏幕 ID 只保证本次连接有效。找不到原屏时先用主屏，再找不到就用第一块。布局不合用时预览暂用单格，不改已存值。[Rust 用例](rust/tests/options.rs)和 [Node 用例](node/test/options.test.mjs)里的横屏、竖屏都是模拟数据，不能证明真机枚举正常。

## 在旧设置窗里核对结果

两种插件在 Windows 和 macOS 上都按下表处理。**只刷新候选会保留同一张表单里其他字段的草稿**，也不会替用户保存选择。重读整张表单时，旧窗会把能取到的未保存输入列出来供核对，不会自动填回新表单。

| 场景 | 应看到的结果 |
| --- | --- |
| 依次保存 A → B → A | 每次等屏幕设置写完再查布局。回到 A 也要等新结果才能改布局。 |
| 旧请求晚回 | 只收当前请求的结果。第一次 A 或 B 的迟到回复都不能覆盖最后一次 A。 |
| 没有屏幕 | 成功返回 `{ key: query.key, items: [] }`。表单[可能补回原值和默认值](../../../app/shell/settings/src/store.rs)，所以下拉框未必为空。不会自动改选。 |
| 换包或重装 | 即使插件 ID 和版本没变，旧表单也不收旧回复，不替新包发查询。重读表单后再查。 |
| 屏幕写入失败 | 旧窗提示核对未保存的改动，重读已存设置后再查布局。不会拿被拒绝的值去查。 |

### 查询失败后怎么重试

查询出错时，Rust 返回 `Err` 并带上 `Failure`，Node 抛错或让 Promise 拒绝。不要用空列表掩盖错误。`bad-params` 先查字段类型、来源和依赖，`unsupported` 先查插件包有没有实现回调，`bad-result` 先查返回的键和候选格式。

旧窗保留原选择。首次没查成或当前查询收到 `cancelled` 时，字段要等查询成功才能改。超时或取消后不会自动重试。依赖没变时，点该字段「刷新选项」行的「刷新」再试。

- **拔插或旋转屏幕**后，如果已存的 `screen` 没变，分别刷新屏幕和布局，核对 ID 和尺寸。刷新屏幕列表不会顺带刷新布局。
- **别处改了已存的 `screen`**，旧窗还显示 A，实际已是 B。只刷新布局仍会带 A，可能再次收到 `cancelled`。先让已加载的旧窗失去焦点再切回来，等它重读设置。确认显示 B 后看布局，必要时再刷新。当前没有单独重读依赖的按钮。

## 宿主维护者看这里

### 旧窗怎样复用

[`Settings::show`](../../../app/fuyu/src/settings.rs) 再次唤起时优先把已有窗口带到前台，并调用 [`SettingsWindow::go`](../../../app/shell/settings/src/window/route.rs) 重读设置。[`Bridge::connect_settings`](../../../app/fuyu/src/plugins/settings_view.rs) 已接好视图和 [`connect_plugin_options`](../../../app/shell/settings/src/window/writes.rs)。[`Views::new`](../../../app/shell/settings/src/window/plugin_view.rs) 创建时订阅一次，同一内核重复连接会跳过。[新设置窗](../../../app/shell/settings/src/fresh/mod.rs)尚未接入这条候选查询路径。

[`spec`](../../../app/shell/settings/src/spec.rs) 为动态字段加刷新行。[表单](../../../app/kit/src/form/blocks.rs) 首次加载或刷新时发 `FormAction::Load`。[`OptionLoad`](../../../app/shell/settings/src/option_load.rs) 只处理当前可见的插件表单。内核接好或写入成功后，才发出之前推迟的有效查询。回包时再核对窗口、表单、请求编号、安装和依赖。

旧窗在 [`enqueue` 和 `reload`](../../../app/shell/settings/src/window/mod.rs) 里协调查询与写入。[`receive_patch`](../../../app/shell/settings/src/window/plugin_patch.rs) 处理保存结果。写入失败后先暂停新查询，等重读完成再恢复。换表时由 [`retire_inputs`](../../../app/shell/settings/src/window/plugin_patch/edits.rs) 收集草稿。

### 两个消费者怎样共享查询

再次唤起旧窗不会多出一个消费者。[两个消费者的用例](../../../app/shell/settings/src/option_load/tests/shared.rs)用两个不同窗口演示共享。[`Query::start`](../../../app/shell/settings/src/option_load/query.rs) 只合并同一次安装（同一个清单对象）、同一字段、同一来源、依赖值相同且仍在等待的查询。

- 离页或换插件时，`Form::on_leave` 取消本窗口对该请求的订阅。关窗也会退订。只要还有人等，请求就继续，离开的一方回来仍可加入。最后一方退出时取消请求。
- **8 秒从首次发出算起**，第 7 秒加入只剩约 1 秒。已完成、已取消或已超时的请求都不能再加入。重试会发新请求，其他消费者可以加入这次重试。

直接调用 [`Kernel::settings_options`](../../../app/kernel/src/kernel/settings_options.rs) 不经过上述共享逻辑。内核先按清单检查字段、来源和依赖。[实例队列](../../../app/kernel/src/unit/pump.rs) 先确认请求仍有人等、安装仍匹配，再比对实例当前的依赖值。依赖过期就回 `cancelled`，不会挤掉有效查询。通过后才取消同字段旧请求，再检查能否入队。[实例收到设置变更](../../../app/kernel/src/unit/mod.rs)也会取消依赖已变的查询。
