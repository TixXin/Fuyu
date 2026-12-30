# 保存数据

先看数据有多大，再决定放哪：

| 数据 | 放哪 |
|---|---|
| 计数、开关、几十条记录 | 状态，自动保存 |
| 用户在设置页里选的 | 清单的 `settings`，自动保存 |
| 几 MB 的文本、导出的文件 | 数据目录里的文件 |
| 上千条要查询的记录 | SQLite |
| 密码、令牌 | 系统钥匙串 |

## 状态

`initial` 返回的对象就是状态。每次动作之后浮屿自动保存，重启、更新后读回来。

- 最多 1 MB，只放能存成 JSON 的值。大整数先转成字符串。
- 加新字段时，读的地方要能接受它不存在，旧存档里没有。
- 没存进磁盘（盘满、文件被占用）会调 `stateSaved(state, false, cx)`。用户亲手写的内容，要在页面上说一声没存上。
- 只想留在内存里的用 `cx.remember(值)` 和 `cx.memory`，浮屿退出就没了。

## 文件

`fs/v1` 的相对路径就是插件自己的数据目录，也能写完整路径。

```ts
import { FsV1 } from '@fuyu-app/plugin'

const fs = cx.service(FsV1)
cx.run(
  fs.write({ path: 'notes.txt', content: { text: state.draft } }),
  () => ({ saved: true }),
  error => ({ failed: String(error) })
)
```

## SQLite

```ts
import { DbV1, type Context } from '@fuyu-app/plugin'

async function titles(cx: Context<Act>) {
  const db = cx.service(DbV1)
  const { db: handle } = await db.open({ path: 'notes.db' })
  const found: string[] = []
  await db.query(
    { db: handle, sql: 'SELECT title FROM notes WHERE day = ?', params: [1n] },
    { onPart: page => { for (const row of page.rows) found.push(String(row[0])) } }
  )
  return found
}

cx.run(titles(cx), found => ({ titles: found }))
```

- 整数用 `1n` 这样的 `bigint`，写成 `1` 会存成浮点数。
- 几条语句要么全成要么全不成，用 `transaction`。
- 打开别的程序的数据库时加 `readOnly: true`。

## 密钥

```ts
import { SecretsV1 } from '@fuyu-app/plugin'

const secrets = cx.service(SecretsV1)
cx.run(secrets.set({ name: 'token', value: token }), () => ({ saved: true }))
```

存在系统钥匙串或凭据管理器里，不进备份和同步。让用户自己填的，用设置里的 `password` 项更省事。
