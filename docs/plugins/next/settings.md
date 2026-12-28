# 给插件加设置

普通选项交给浮屿画。先做一个开关，能读到值以后，再决定要不要分组或加列表。清单里的键是存储用的，改文案时保留原键。

## 先让问候语跟着开关变

用 `fuyu plugin new greeting --template settings --sdk "$SDK"` 建 Rust 示例。运行 `fuyu plugin dev greeting --app "$APP"`，等调试版载入。打开插件设置，关掉「使用敬语」，回到岛页，问候语从「您好」变成「你好」。对照[文案](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/new.rs#L38-L44)和[切换样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/settings/test.rs.tmpl#L6)。

Rust 在 `Cargo.toml` 的 `[package.metadata.fuyu]` 下写[这一项](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/settings/metadata.toml.tmpl#L1-L3)。

```toml
settings = [
  { key = "formal", kind = "toggle", title = { zh = "使用敬语", en = "Formal greeting" }, default = true },
]
```

Node 的 `package.json` 里，在 `fuyu` 对象内加同名的 `settings` 数组。下面把同一模板的字段换成 JSON，保留原来的 `points`。Node 脚手架只带计数器，没带敬语模板。

```json
[
  { "key": "formal", "kind": "toggle", "title": { "zh": "使用敬语", "en": "Formal greeting" }, "default": true }
]
```

| 要做什么 | Rust | Node |
|---|---|---|
| 在 `view` 里读开关 | `env.setting::<bool>("formal")` | `env.settings.formal === true` |
| 在动作里读开关 | `cx.setting::<bool>("formal")` | `cx.env.settings.formal === true` |
| 值变了要重做后台工作 | `settings_changed(&mut self, cx)` | `settingsChanged(state, cx)` |

Rust 读不到或类型不符会给类型默认值。Node 先检查键和值的类型。见 [Rust 模板](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/settings/lib.rs.tmpl#L13-L16)、[读设置](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/env.rs#L40-L59)和 [Node 环境及回调](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/index.d.ts#L41-L55)、[`settingsChanged`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/index.d.ts#L74-L86)。

## 选控件，再决定什么时候显示

| 想让用户填什么 | `kind` | 要点 |
|---|---|---|
| 是或否 | `toggle` | 默认值用布尔值 |
| 数量或范围 | `number`、`slider` | 滑条写 `min`、`max`，`step` 大于 0 |
| 单选或多选 | `choice`、`select`、`multi` | `options` 放候选。单选存一个值，多选存数组 |
| 短句、长文、几行名字 | `text`、`multiline`、`list` | `max_length` 限字数，普通列表存字符串数组 |
| 颜色、时间、日期、星期 | `color`、`time`、`date`、`weekday` | 星期存 1 到 7 的数组，周一是 1 |
| 路径或快捷键 | `file`、`folder`、`hotkey` | 路径多选用 `multiple`。快捷键的 `command` 要在清单里声明 |

看[控件清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/manifest.rs#L68-L113)、[值的类型](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/setting_value.rs#L80-L117)和[字段限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_check.rs#L113-L169)。`password` 另走专用接口，要求唯一的 `secret_id`，不能填默认值。用户在设置窗填的内容[存进系统钥匙串](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/fresh/plugin_edit/secrets.rs#L145-L162)，不出现在设置值里。别把敏感内容存在普通文本项里。

[世界时钟](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/Cargo.toml#L64-L69)先问是否在收起条显示，再问样式。`barStyle` 上的 `show_if = { key = "showInBar", is = true }` 控制第二项。显示文字用 `zh` 和 `en`，保存的是 `value`。想保留这行但让它暂时不能改，用 `disabled_if` 和双语 `disabled_reason`。依赖键必须存在，别互相依赖。

## 设置多了，分成几组

动态选项有[现成的例子](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/examples/settings-options/README.md)，分组和对象列表没查到。下面按字段说明怎么填，链接指向读取和校验这些字段的代码。

1. 在 `settings` 旁边加 `settings_groups` 数组。每组填唯一的 `id` 和双语 `title`。`order` 小的在前，`collapsed` 控制初始折叠。
2. 在要放进去的设置项上填 `section`，值就是该组的 `id`。不要把 `settings` 嵌进组里。
3. 组内先排 `primary = true` 的项，再按 `order` 排。组里没有可见项就不画标题。分组不会在左边多出导航页。

见[组结构](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_blocks.rs#L8-L17)、[组名校验](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_check.rs#L103-L112)和[显示顺序](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/spec.rs#L141-L154)。

## 一行要填好几项，改用对象列表

只填一串名字，用[剪贴板排除名单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/clipboard-history/Cargo.toml#L93)那样的 `list` 就够了。如果每行还有自己的开关和选项，按下面的顺序扩展。

| 在 `kind = "list"` 这项上填 | 怎么填 |
|---|---|
| `item_fields` | 非空数组。每列像普通设置一样填 `key`、`kind`、双语 `title` 和合适的默认值 |
| `id_key` | 指向其中一列，类型必须是 `text`。每行的标识非空且唯一。界面新增时生成，不能当普通列编辑 |
| `default` | 空表用 `[]`。预填时给每行一个对象，带上标识列。改已有字符串列表前先处理旧数据 |
| `unique_by` | 可选，再指定一个值不能重复的单值列 |
| `min_items`、`max`、`sortable` | 控制条数和排序。`max` 省略按 100 条。要允许调整顺序就打开 `sortable` |

Rust 用 `env.try_setting::<Vec<T>>(键)` 读整张表，`T` 的字段对应各列，需实现 `Deserialize`。Node 从 `env.settings` 取数组，先检查行结构。见 [Rust 读取方法](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/env.rs#L39-L51)和 [Node 设置类型](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/index.d.ts#L41-L50)。

行里不能再套列表，也不能放密码、文件、文件夹、动态候选或命令绑定。见[列限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_check.rs#L134-L193)、[整行校验](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/setting_value.rs#L59-L77)、[增删和排序](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/spec.rs#L356-L383)。

## 选项要等插件回答

固定候选先照[时间格式](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/Cargo.toml#L45-L49)写 `options`。候选需要现场查询时，清单和设置窗口已有以下约定。

- `choice`、`select`、`multi` 才能写 `options_from`。填查询名，`depends_on` 列出查询要用的其他普通设置键。
- 查询带 `key`、`options_from` 和 `values`，返回同一个 `key` 和 `items`。候选格式和 `options` 一样。窗口会丢弃过期答复，失败保留原选择。
- Rust 在 `settings_options` 里回答，Node 在 `settingsOptions` 里回答。两种写法都在[例子](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/examples/settings-options/README.md)里。

见[查询格式](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_blocks.rs#L146-L159)、[结果核对](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/store.rs#L161-L191)和[窗口的查询入口](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/option_load.rs#L162-L164)。

## 想自己画一块

1. 在 `points` 声明 `settings.page/v2`。参考[讲稿管理](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/teleprompter/Cargo.toml#L39)，在 `view` 里[按接入点分开画](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/teleprompter/src/page.rs#L289)。Node 用 `surface.point` 和 `surface.id` 区分。
2. 不写 `settings_blocks` 时，窗口会[把接入点补成自绘块](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/store.rs#L79-L102)。要控制排序或分组，就在 `settings_blocks` 数组里填唯一 `id`、`kind` 和 `view_id`。`kind` 选 `view` 或 `preview`，`view_id` 指向上一步的 id，只能引用一次。可填 `section`、`order`、`fallback`，`height` 范围 80 到 360。预览通过 `watch` 列出要跟随的设置键。
3. 说明、状态、按钮可分别用 `note`、`status`、`action`。这几种要写双语标题，按钮的 `command` 要指向自己的命令。块本身不保存设置值。

见[块校验](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/settings_check.rs#L230-L277)。设置窗[加载自绘区](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/view_mount.rs#L253-L291)，插件没运行时显示「启动并重试」。完整写法见[例子](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/examples/settings-view/README.md)。
