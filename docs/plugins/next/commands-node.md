# 命令和快捷键

命令能被快捷键、统一搜索、托盘菜单和侧边翼触发。在 `package.json` 的 `fuyu.commands` 里声明：

```json
"commands": [
  { "id": "drink", "title": { "zh": "记一杯", "en": "Log a cup" }, "key": "Ctrl+Alt+D" },
  { "id": "quote", "title": { "zh": "摘一句", "en": "Quote" }, "key": "Ctrl+Alt+Q", "takes_selection": true }
]
```

用户触发后，插件收到命令的 `id`：

```ts
command(state, command, cx) {
  if (command === 'drink') cx.post('add')
}
```

## 字段

| 字段 | 作用 |
|---|---|
| `key`、`mac_key` | 默认的全局快捷键，用户能改。除了功能键，都要带修饰键 |
| `opens_island`、`view` | 按下就打开岛，`view` 填要开哪一页的 id |
| `takes_selection` | 带上用户选中的文字，从 `cx.value` 读 |
| `only_in` | 只在某些程序里生效，填程序名数组 |
| `in_tray` | 也出现在托盘菜单里 |
| `opens_files` | 接收双击或「打开方式」送来的文件，填 `.` 开头的后缀，合计最多 8 项。只收 64 KB 以内的 UTF-8 文本，插件拿到文件名和正文 |
| `opens_links` | 接收 `fuyu://` 链接，填 `fuyu://` 后面、`?` 前面那一段 |
| `accepts` | 能接收别的插件递来的内容，填 `text`、`files`、`image`、`url` |

- 两个插件要同一个键时，归先装的那个。
- 网页和别人发来的文件都不可信，先给用户看，确认了再动手。
- 在界面上提到快捷键时别写死，用户可能改过。用 `CommandsV1` 的 `list` 查现在绑的是哪个键。

## 打开和收起岛

```ts
import { IslandV1 } from '@fuyu-app/plugin'

cx.run(cx.service(IslandV1).open({ page: 'main' }), () => undefined)
```

只有用户动过手引出来的打开才会抢键盘。
