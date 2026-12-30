# 插件设置

在 `package.json` 的 `fuyu.settings` 里写设置项，浮屿自动画出设置页，插件只管读。

```json
"settings": [
  { "key": "goal", "kind": "choice", "title": { "zh": "目标", "en": "Goal" }, "options": [5, 8, 10], "default": 8 },
  { "key": "sound", "kind": "toggle", "title": { "zh": "响一声", "en": "Play a sound" }, "default": true },
  { "key": "volume", "kind": "slider", "min": 0, "max": 100, "title": { "zh": "音量", "en": "Volume" }, "default": 60, "show_if": { "key": "sound", "is": true } }
]
```

## 读设置

`cx.env.settings` 和 `view` 的 `env.settings` 里就是用户现在的选择。用户改了会调 `settingsChanged`，看得见的页自动重画。

```ts
view(state, _surface, env) {
  return view.text(`${state.cups} / ${env.settings.goal ?? 8}`)
}
```

想要带类型的值，用 `readSettings(env, fields)`，把设置数组用 `as const` 声明后传进去。

## 有哪些种类

| `kind` | 画成什么 | 要写的字段 |
|---|---|---|
| `toggle` | 开关 | |
| `number`、`slider` | 数字框、滑条 | 滑条要写 `min`、`max` |
| `choice`、`select`、`multi` | 单选、下拉、多选 | `options` 或 `options_from` |
| `text`、`multiline` | 单行、多行文字 | |
| `list` | 一行填好几项的列表 | `item_fields`、`id_key` |
| `color`、`file`、`folder`、`hotkey` | 颜色、文件、文件夹、快捷键 | |
| `time`、`date`、`weekday` | 时间、日期、星期 | 星期存数字数组，1 是周一 |
| `password` | 密码框 | 唯一的 `secret_id`，不写默认值 |

- 键是存储用的，发布后别改名。改文案只动 `title` 和 `help`。
- `password` 存进系统钥匙串，用 `secrets/v1` 按 `secret_id` 读，`env.settings` 里没有它。
- `show_if` 让一项只在另一项是某个值时出现。几个条件要同时成立就写成数组。
- 只在一个系统上有的项写 `"systems": ["windows"]`。还没做好的写 `"hidden": true`。
- 设置多了，用 `settings_groups` 分组，每项的 `section` 填组的 `id`。
