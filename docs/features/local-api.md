# 本地接口（Local API）

本地接口让脚本、AutoHotkey、Raycast、MCP 适配器等程序通过 HTTP 读写**今天的待办**和**每日笔记**、上报 AI Agent 状态，以及在岛上**弹一条消息**（2026-11-19 起，C142）。现为第 3 版内置插件 `local-api`（最早源自[旧版插件路线图](../architecture/history/v1-design.md) P1）。

## 开启

本地接口是一个**内置插件**（`local-api`，2026-11-16 起，E36.3.43；以前是旧版插件平台的 `focusd.local-api`）：它随岛屿一起安装，不需要下载。

1. 设置 → 本机接口，打开页面上的开关（或者在 设置 → 插件 里打开 **本机接口**，是同一个开关）。关掉时 HTTP 服务停止监听。
2. 设置 → **本机接口**（侧栏「扩展」组里单独的一页，2026-11-19 起，C141；以前是「通用」里的一个标签。侧栏里这一项一直在，不随接口开关隐藏；接口关着时页面上只有一张带开关的卡片，在这里打开和在插件页打开是一回事）。打开后页面有三组：
   - **本机接口**：
     - **地址** 旁边点「复制」。
     - **访问令牌** 不在界面上显示，点「复制」由岛直接写进剪贴板（不进系统和浮屿的剪贴板历史），粘贴到脚本里。
     - 点 **重新生成令牌** 会换一个新令牌，旧令牌立即失效：把令牌直接写在里面的脚本要换成新的；每次从 `local-api.json` 读令牌的脚本和 MCP 适配器不用改。新令牌没能写进配置文件时不换，旧令牌照常能用。主文件换好了、只有给旧工具读的那份副本没写成时，这一行会写明是哪个文件还留着旧令牌；重新生成一次或重启岛会再写它。令牌只在这里手动换，不会自动更换。
     - **配置文件** 一行显示 `local-api.json` 的位置，能在文件夹里打开。
   - **权限**：需要添加、修改或删除时，打开 **允许修改待办、笔记和 Agent 状态**，关闭时只能读取，写请求返回 403。下面列出现在开放的三样（待办和每日笔记、AI Agent 状态灯、剪贴板历史）各自能不能用：对应的功能关着时写明请求会回 503，并给一个去那一页的链接；剪贴板历史另有自己的开关，这一行只指路，不显示那个开关现在的状态。
     - **允许弹消息**（2026-11-19 起，C142）：和「允许修改」分开的一个开关，默认关；关着时 `POST /v1/notify` 回 403。下面的列表多一行「弹消息」。
     - **允许实时活动**（2026-12-01 起，C190.1）：又一个单独的开关，默认关；关着时 `/v1/activities` 下的路由回 403，关掉时岛上已有的活动一并清掉。下面的列表多一行「实时活动」。
   - **消息来源**：有来源弹过消息后才出现，一个来源一行开关。关掉的来源照常回 200，只是不弹出（`shown` 是 `false`）。
   - **试一下**：一段能直接复制的示例，调 `/v1/health`（打开「允许弹消息」后换成弹一条消息），令牌从配置文件里读（Windows 给 PowerShell，Mac 给 `sed` 加 `curl`）；右上角的链接打开这份文档。接口没在运行时不显示这一组。

默认关闭。地址只监听 `127.0.0.1`，优先使用端口 `39271`，被占用时自动换一个空闲端口。

> 从旧版本升级：第一次启动新版本时，旧版插件页上的开关和"允许修改"会自动搬过来（存进 `plugins-v3/plugins.yml`）；更早在"设置 → 待办"里打开过本地接口的也一样。地址、端口、令牌都不变，已有的脚本不用修改。

脚本也可以直接读取配置文件来获取端口和令牌，主文件是家目录（见 [data-home.md](data-home.md)，默认 `~\.fuyu`）里的 `local-api.json`。家目录不在 `%APPDATA%\com.tixxin.fuyu` 时，岛还在那里写一份同样内容的副本，给按旧路径读的脚本和 0.x 的 npm `fuyu-plugin` 用。所以 `%APPDATA%\com.tixxin.fuyu\local-api.json` 总是在，不管家目录换到哪里；下面的例子读的就是它：

```json
{ "enabled": true, "allowWrite": true, "allowNotify": false, "allowActivities": false, "port": 39271, "token": "64 位十六进制" }
```

`enabled`、`allowWrite`、`allowNotify`（2026-11-19 起）和 `allowActivities`（2026-12-01 起；旧文件里没有时都当作 `false`）由插件的开关和设置写入，只供脚本参考；直接改这个文件不会让接口开启或关闭。

## 安全

- 只接受本机请求。
- 每个请求都必须带 `Authorization: Bearer <令牌>`，否则返回 401。
- 带 `Origin` 头的请求（来自网页）一律拒绝，返回 403。
- `Host` 必须是 `127.0.0.1:<端口>` 或 `localhost:<端口>`，用来防止 DNS 重绑定攻击。
- 请求体最大 64 KB。
- 只开放待办、每日笔记、AI Agent 状态灯、弹消息和实时活动（后两样默认关，只收纯文本和内置图标名，见下面「弹消息」「实时活动」）。剪贴板历史默认不开放，要在「设置 → 剪贴板」打开「允许本地接口读取历史」才能读（只读文字记录，打码的密钥只给打码后的样子，C38）。邮件、消息、凭据都不开放。

## 接口

所有响应都是 JSON：成功时为 `{ "ok": true, "data": ... }`，失败时为 `{ "ok": false, "error": "..." }`，并带相应的 HTTP 状态码。

| 方法 | 路径 | 请求体 | 说明 |
|---|---|---|---|
| GET | `/v1/health` | — | `{ app, version, apiVersion, allowWrite, allowNotify, allowActivities }` |
| GET | `/v1/todos` | — | `{ date, todos, scheduled, activeTodoId }`；可选查询参数 `?date=YYYY-MM-DD`（查指定未来日期的「以后」待办或历史归档，历史不存在回 404）、`?source=<来源>` 与 `?source=<来源>&externalId=<外部 id>`（按外部同步来源/外键过滤） |
| GET | `/v1/todos/days?from=YYYY-MM-DD&to=YYYY-MM-DD` | — | `{ days: [{ date, total, completed, hasNote, archived }] }`：日期范围内已归档与今日的待办/笔记摘要 |
| GET | `/v1/todos/{id}` | — | 按 id 查询单条待办（同时查今日列表和「以后」列表），不存在回 404 |
| POST | `/v1/todos` | `{ "title": "...", "date"?: "YYYY-MM-DD", "project"?: "...", "note"?: "...", "deadline"?: "YYYY-MM-DD", "source"?: "...", "externalId"?: "..." }` | 添加到今天列表的顶部；`date` 晚于今天时加入「以后」列表；`project` 多于 20 字截断；`note` 最多 1000 字；同时提供 `source`（1–32 位小写字母、数字或 `-`）与 `externalId`（1–128 位非空白字符）时按 `(source, externalId)` 在活跃待办（今日 + 以后）内幂等 upsert |
| PATCH | `/v1/todos/{id}` | `{ "title"?: "...", "completed"?: true, "date"?: "YYYY-MM-DD", "project"?: "..." \| null, "note"?: "..." \| null, "deadline"?: "YYYY-MM-DD" \| null, "addFocusMinutes"?: 25 }` | 同时支持今日与「以后」列表的待办，只修改给出的字段；`project` / `note` / `deadline` 传 `null` 或空串清除；`date` 可在今日与「以后」间同 id 迁移（不能早于今天，已完成待办不能推迟到未来）；「以后」待办不能直接设 `completed` 或 `addFocusMinutes`（回 400），需同时传 `date` 为今天移入今日后再完成；`addFocusMinutes` 是 1–600 的整数（0.3.11 起） |
| DELETE | `/v1/todos/{id}` | — | 删除（同时查今日与「以后」列表，并正常写入同步 tombstone） |
| GET | `/v1/note` | — | `{ date, note }`；可选 `?date=YYYY-MM-DD` 查历史归档笔记（未来日期回 400，无归档回 404） |
| PUT | `/v1/note` | `{ "note": "..." }` 或 `{ "append": "..." }` | `note` 整体替换；`append` 追加一行 |
| GET | `/v1/clipboard?limit=20` | — | `{ items: [{ id, text, truncated, copiedAt, favorite }] }`：最近的文字记录（最多 50 条，每条最多 4000 字），打码的密钥只给打码后的样子。**默认关**，要在「设置 → 剪贴板」打开「允许本地接口读取历史」，否则 403（C38） |
| POST | `/v1/clipboard/{id}` | `{ action: "copy" \| "pin" \| "unpin" \| "delete", source?, name? }` | `{ status: "allowed" \| "denied" \| "unanswered", changed }`：把这一条放回剪贴板、收藏、取消收藏或删除。**每次都先在岛上问用户**（走 `/v1/ask` 的流程，卡片写是谁、要做什么和这一条的预览，打码的只给打码后的样子，等 2 分钟），同意了才改，拒绝或没人答都不改。开关同上一行；`source` 第一次也要用户允许提问（C207） |
| PUT | `/v1/agent-status/{source}` | `{ "phase": "running", "name"?: "Aider", "title"?: "...", "taskId"?: "...", "host"?: "dev-box", "agent"?: "claudeCode", "cwd"?: "..." }` | 上报一个 AI Agent 的状态，见下文 |
| DELETE | `/v1/agent-status/{source}` | — | 移除这个来源 |
| POST | `/v1/notify` | `{ "source": "ci", "title": "...", "body"?: "...", "name"?: "CI", "durationMs"?: 5000 }` | 在岛上弹一条消息，回 `{ shown, receivedAt }`，见下文「弹消息」。**默认关**，要在 设置 → 本机接口 打开「允许弹消息」，不需要「允许修改」 |
| GET | `/v1/activities` | — | `{ activities }`：岛上现在的实时活动，最近更新的在前。见下文「实时活动」 |
| PUT | `/v1/activities/{id}` | `{ "source": "ci", "title": "...", "progress"?: 0.4, "state"?: "running", "buttons"?: [...] , ... }` | 新建或更新一个活动，回 `{ activity, created }`。**默认关**，要打开「允许实时活动」 |
| DELETE | `/v1/activities/{id}` | — | 结束并移除，回 `{ removed, state }` |
| GET | `/v1/activities/{id}/wait?timeout=60` | — | 挂着等用户点按钮（最长 300 秒），回 `{ event: "pressed", button }`、`{ event: "ended", state }` 或 `{ event: "timeout", state }` |
| POST | `/v1/ask` | `{ "source": "mcp-claude-code", "title": "...", "name"?: "...", "cwd"?: "...", "body"?: "...", "options"?: [{ "id", "label" }], "allowText"?: true, "timeoutSeconds"?: 300 }` | 在岛上问用户一个问题，挂着等答完，回 `{ status: "answered", option, text }` 或 `{ status: "unanswered" }`；用户不允许这个调用方提问时 403。见下文「向用户提问」 |
| GET | `/v1/mcp/tools` | — | 列出正在运行的插件注册的 MCP 工具（用户关掉的不列），给 `fuyu mcp` 用：`{ tools: [{ name, title?, description, inputSchema, annotations?, plugin }] }`；插件宿主没在跑时 503。见下文「插件提供的工具」 |
| POST | `/v1/mcp/tools/call` | `{ "name": "fuyu_weather__forecast", "arguments"?: { ... } }` | 调一个插件工具，回 `{ text }`；没有这个工具 404，用户关掉了 403，插件自己报错 502（带插件的错误信息），最长等 120 秒 |

待办对象的格式为 `{ id, title, completed, createdAt, project?, note?, deadline?, source?, externalId? }`（「以后」列表项含 `date` 而无 `completed`）；`project` 是待办所属的项目（2026-11-12 起，issue #44），没有项目时不出现这个字段，接口和插件新建的待办默认不带项目；`source` + `externalId` 用于外部同步幂等标识（issue #1784），跨天顺延和今日/以后迁移时保留，重复任务生成下一期时不复制。标题不能为空，最长 500 个字符。

状态码：`400` 参数错误，`401` 令牌错误，`403` 被拒绝（网页请求、Host 不对、未允许修改、未允许弹消息、未允许实时活动、用户不允许这个调用方提问），`404` 路径、待办或活动不存在，`405` 方法不对，`409` 活动属于别的来源，`413` 请求体太大，`429` 弹消息或活动更新太频繁、来源或活动太多、同时等待的请求太多、岛上排队的提问满了，`503` 这条路由要用的功能关着（见下）、岛没开（提问、改剪贴板、等活动按钮和弹消息要靠岛上的页面回答，`error` 是 `The island is not open.`）或岛屿暂时没有响应，`504` 岛屿没有及时响应。

### 功能关着时

一条路由转给哪个功能，那个功能的内置插件关着（设置 → 插件），就回 `503`，`error` 写明是哪个功能关了（2026-11-16 起，E36.3.43）：

| 路由 | 看哪个插件 | `error` |
|---|---|---|
| `/v1/todos`、`/v1/todos/{id}`、`/v1/note` | 待办 `todos` | `Todos are switched off in Fuyu.` |
| `/v1/agent-status/{source}` | AI Agent `agents` | `AI Agent is switched off in Fuyu.` |
| `/v1/clipboard`、`/v1/clipboard/{id}` | 剪贴板 `clipboard` | `The clipboard is switched off in Fuyu.` |
| `/v1/clipboard/{id}` | AI Agent `agents`（要在岛上问用户，问题没地方显示） | `AI Agent is switched off in Fuyu, so nobody can be asked to allow clipboard changes.` |
| `/v1/notify` | 消息 `messages` | `Messages are switched off in Fuyu.` |
| `/v1/activities`、`/v1/activities/{id}`、`/v1/activities/{id}/wait` | 消息 `messages` | `Messages are switched off in Fuyu.` |

先查开关再查「允许修改」「允许弹消息」和「允许实时活动」，所以关着的功能上写请求也是 503。`/v1/health` 不看这些开关。数据不受影响，打开插件后照常读写。以前（E36.3.38 起）待办关着时接口照旧读写待办，文件中转、音乐关着时旧版插件接口却回 503，现在统一成一条。

## 开发模式（已删除）

旧版插件的开发模式路径 `/v1/dev/plugins…`（给旧版 `fuyu-plugin` 1.x 的 `dev` 用）随旧版插件宿主一起删除（E36.6.5，2026-11-18）。现在插件的开发联调见[命令行](../plugins/cli.md#dev)。

## 开发版专用：岛屿实验台

只在开发版（`pnpm tauri dev`）里有，正式版里是 404；不需要「允许修改」。给 `pnpm lab` 的实验台网页用，见 [island-lab.md](island-lab.md)。

| 方法 | 路径 | 请求体 | 说明 |
|---|---|---|---|
| POST | `/v1/dev/island/emit` | `{ "event": "device-alert", "payload": {...} }` | 把这个事件发给岛，载荷和真后端发的一样 |
| POST | `/v1/dev/island/action` | `{ "action": "open", "page": "agents" }` | `open`（要 `page`）、`collapse`、`tuck`、`reveal` |
| PUT | `/v1/dev/island/window` | `{ "open": false }` 或 `{ "enabled": false }` | `open` 关掉或重建岛窗口；`enabled` 和设置里的「灵动岛」开关一样，会存盘；都不写只返回状态 |
| PUT / DELETE | `/v1/dev/island/notch` | `{ "width": 208, "height": 37.5 }` | 把刘海当成这个尺寸（逻辑点）；`DELETE` 取消 |

## AI Agent 状态

除了内置的 Codex 和 Claude Code，任何工具都可以通过这个接口点亮状态灯，并在折叠的岛上显示会话标题（没有品牌图标时显示机器人图标）：

- `source`：来源名，1–32 个小写字母、数字或 `-`，例如 `aider`。在设置里显示的 id 是 `local-api/<source>`。
- `phase`：`running`（蓝灯）、`waiting`（在等用户）、`failed`（黄灯）、`completed` 或 `idle`（不亮）。`running` 超过 10 分钟没有再次上报时显示为 `stale`（黄灯）。
- `name` 是显示名称，第一次上报时默认用 `source`。`title` 最长 120 个字符，`name` 最长 40 个字符。`name`、`title`、`host`、`agent`、`cwd` 省略时沿用上次的值。
- 另一台电脑上的会话：同时给出 `host`（机器名，最长 64 个字符）和 `agent`（`claudeCode` 或 `codex`）时，它会和本机会话一起列在 Agent 页上，显示机器名，点击时不找本地窗口；`cwd` 是它的目录（最长 260 个字符）。经 SSH 隧道上报的做法见 [agent-status-hooks.md](agent-status-hooks.md#sessions-on-other-computers)。
- 这些状态只保存在内存里，岛屿重启后就没有了。最多同时存在 16 个来源。

```powershell
# 在 Aider 等工具的开始 / 结束钩子里调用
Invoke-RestMethod "$api/agent-status/aider" -Method Put -Headers $headers -ContentType "application/json; charset=utf-8" `
  -Body ([Text.Encoding]::UTF8.GetBytes((@{ phase = "running"; name = "Aider"; title = "重构解析器" } | ConvertTo-Json)))
Invoke-RestMethod "$api/agent-status/aider" -Method Put -Headers $headers -ContentType "application/json" -Body '{"phase":"completed"}'
```

## 弹消息

`POST /v1/notify`（2026-11-19 起，C142）让脚本在岛上说一声：构建跑完了、下载好了、门铃响了。

- `source`：来源名，规则和上面的 Agent 状态一样（1–32 个小写字母、数字或 `-`）。在岛上的来源 id 是 `local-api/<source>`，设置 → 本机接口 →「消息来源」里按这个名字列出、按来源静音。
- `title` 必填，最长 120 个字；`body` 可省略，最长 500 个字；超了回 400，不截断。只收纯文本，不带按钮，不收图标地址（岛不去拉外面的图片）。
- `name` 是岛上显示的来源名，最长 40 个字；省略时沿用这个来源上次给的，第一次默认用 `source`。
- `durationMs` 是停留多久，1000–30000 的整数，默认 5000。
- 认不得的字段回 400，不忽略：以后加字段时，旧版本的岛会明确说不认识，而不是悄悄丢掉。
- 回 `{ "shown": true, "receivedAt": 1763540000000 }`。`shown` 是 `false` 的几种情况：这个来源在设置里被静音了；免打扰、游戏模式这类情况下岛不弹（和插件弹的消息同一套规则）。两种都回 200。
- 限频：每个来源每分钟最多 10 条，超了回 429；同时最多 16 个来源，满了以后新来源会顶掉最久没发、且最近一分钟没发过的那个，都在发就回 429。被静音的来源发的也计数。计数只在内存里，接口关掉或岛重启后清零。
- 弹出来的是岛上的临时消息，停留几秒后消失，不在消息页留记录（消息页只列 QQ、微信、邮件这类登记过的消息源，和插件的 `notify` 一样）。
- 岛关着时（设置里关掉了灵动岛）回 503 `The island is not open.`：这条路由只往岛上弹，不转系统通知；要在岛关着时也提醒，用插件的 `messages/v1`。
- 消息（内置插件 `messages`）关着时回 503。

```bash
curl -X POST -H "Authorization: Bearer $TOKEN" \
  -d '{"source":"ci","name":"CI","title":"构建通过","body":"main 分支 3 分 12 秒"}' \
  http://127.0.0.1:39271/v1/notify
```

```powershell
Invoke-RestMethod "$api/notify" -Method Post -Headers $headers -ContentType "application/json; charset=utf-8" `
  -Body ([Text.Encoding]::UTF8.GetBytes((@{ source = "ci"; name = "CI"; title = "构建通过" } | ConvertTo-Json)))
```

## 实时活动

`/v1/activities`（2026-12-01 起，C190.1）让脚本把一件**正在进行的事**放到岛上：下载、编译、CI、部署。和「弹消息」不同，活动会一直留着，可以反复更新进度，带最多 3 个按钮，用户点了哪个按钮会传回给脚本。

**开关**：设置 → 本机接口 打开「允许实时活动」（默认关，和「允许修改」「允许弹消息」分开）；消息（内置插件 `messages`）关着时回 503。

**新建或更新**：`PUT /v1/activities/{id}`。`id` 是 1–64 个字母、数字或 `- _ .`，由调用方自己定，同一个 `id` 再 `PUT` 就是更新。

| 字段 | 说明 |
|---|---|
| `source` | 来源名，规则和弹消息一样（1–32 个小写字母、数字或 `-`）。新建时必填；更新时可省略，给了就必须和原来的一样，否则回 409 |
| `title` | 新建时必填，最长 120 个字，不能为空 |
| `body` | 最长 500 个字，岛上鼠标悬停时显示；`null` 或空字符串清掉 |
| `name` | 岛上显示的来源名，最长 40 个字；`null` 改回用 `source` |
| `progress` | 0 到 1 的数；`null` 或不给表示不知道进度 |
| `state` | `running`（默认）、`waiting`（在等用户）、`success`、`failed` |
| `icon` | 内置图标名：`download`、`upload`、`build`、`test`、`deploy`、`sync`、`terminal`、`bell`；不收图片地址 |
| `buttons` | 最多 3 个 `{ "id": "retry", "label": "重试" }`；`id` 是 1–32 个小写字母、数字、`-` 或 `_`，同一个活动里不能重复，`label` 1–24 个字；`[]` 或 `null` 清掉 |

更新时没给的字段保持原样。认不得的字段回 400。回 `{ "activity": {...}, "created": true }`。

**岛上怎么显示**：收起的岛上，最该看的一项（先「在等用户」，再「进行中」，最后刚结束的）占一行，显示图标、标题和百分比（不知道进度时显示状态），下面一条细进度条，有多项时标「还有 N 项」。没结束、带按钮或状态是 `waiting` 的活动会在岛上弹出一条提示，按钮就在上面；点了之后按钮换成「已发送」，直到这项活动下一次更新。被静音的来源（设置 → 本机接口 →「消息来源」，和弹消息共用）照样收下，只是不显示。

**等用户点按钮**：`GET /v1/activities/{id}/wait?timeout=60` 一直挂着，直到：

- 用户点了按钮：回 `{ "event": "pressed", "button": "retry" }`。在没人等的时候点的按钮会排队（每项最多 8 次），下一次 `wait` 立刻拿到。同一个活动挂着几个 `wait` 时，点击只给最后来的那个，被顶替的不再拿点击，只等活动结束或超时：脚本中断后重跑，断开的旧请求不会把点击取走。服务端看不出请求断没断开，所以最后来的那个断开后、下一个 `wait` 之前点的那一下仍会丢；两个脚本同时等同一个活动时，点击也只给后来的；
- 活动结束（状态变成 `success` / `failed`，或被删掉、到时清掉）：回 `{ "event": "ended", "state": "..." }`；
- 到了 `timeout` 秒（默认 60，最长 300）：回 `{ "event": "timeout", "state": "..." }`，脚本自己决定再等还是放弃。

浮屿不会替用户点任何按钮。

**结束**：`DELETE /v1/activities/{id}`；或者 `PUT` 成 `success` / `failed`，岛上显示 10 秒后自动清掉。1 小时没有更新的活动也会清掉。

**限额**：经本机接口来的活动同时最多 16 项（所有来源合计，再新建回 429，更新已有的不受限）；每个来源每分钟最多 300 次更新；同时挂着的 `wait` 最多 32 个。活动只存在内存里，接口关掉、关掉「允许实时活动」或岛重启后就没了。

**和插件的活动**：插件经 `ctx.activities` 放的活动（见 [服务、接缝与插槽参考](../plugins/services-and-slots.md)「七」）和这里的显示在同一处，但分开记：`/v1/activities` 列不出、改不了、等不到插件的活动，插件用同一个 `id` 也碰不到脚本的；限额也分开算（每个插件 8 项）。关掉接口或「允许实时活动」只清本机接口来的，插件的跟着插件停用走。

```bash
curl -X PUT -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"source":"ci","name":"CI","title":"构建 main","icon":"build","progress":0.4,"buttons":[{"id":"cancel","label":"取消"}]}' \
  http://127.0.0.1:39271/v1/activities/build-42
curl -H "Authorization: Bearer $TOKEN" "http://127.0.0.1:39271/v1/activities/build-42/wait?timeout=120"
curl -X PUT -H "Authorization: Bearer $TOKEN" -d '{"state":"success","progress":1,"buttons":[]}' \
  http://127.0.0.1:39271/v1/activities/build-42
```

### 命令行

不想自己读令牌、拼 JSON 的话，用随安装包带的 `fuyu` 命令（在哪见下面「给 AI 工具用：MCP」，2026-12-01 起，C190.2）。它每次从 `local-api.json` 读端口和令牌：

```bash
fuyu activity start build-42 --title "构建 main" --icon build --progress 0 --button cancel=取消
fuyu activity update build-42 --progress 60% --body "12 / 20 个 crate"
fuyu activity end build-42            # 成功：进度拉满、按钮清掉，10 秒后离开岛
fuyu activity end build-42 --failed   # 失败
fuyu activity end build-42 --remove   # 立刻拿掉
fuyu activity wait build-42 --timeout 600
fuyu activity list
```

| 选项 | 说明 |
|---|---|
| `--title`、`--body`、`--name`、`--icon` | 同上表；`--body ""` 清掉 |
| `--progress` | `0.6` 或 `60%` |
| `--state` | `running`、`waiting`、`success`、`failed` |
| `--source` | 来源名，默认 `cli`；静音按来源算，几个脚本想分开静音就各给一个 |
| `--button id=文字` | 最多 3 个；`--no-buttons` 清掉 |
| `--wait-button [--timeout 秒]` | 只跟 `start`：放上去后一直等到用户点按钮，把按钮 id 打到标准输出 |
| `--config <路径>` | 指定 `local-api.json` |

`start` 必须有 `--title`；`update` 只发给了的字段；`end` 默认 `success` 并把进度设成 1。`wait` 和 `--wait-button` 没给 `--timeout` 时一直等（每 5 分钟重新挂一次）。退出码：0 成功（等按钮时是点了按钮），1 浮屿拒绝或连不上（原因打在标准错误，例如「Fuyu's local API is switched off…」「Turn on "Allow live activities"…」），2 参数不对，3 等按钮时活动先结束了，4 等按钮超时。

```bash
case $(fuyu activity start deploy --title "部署到生产？" --state waiting --button go=部署 --button no=算了 --wait-button --timeout 300) in
  go) ./deploy.sh && fuyu activity end deploy || fuyu activity end deploy --failed ;;
  *) fuyu activity end deploy --remove ;;
esac
```

编译、下载、CI 三个完整的接入脚本见 [live-activity-examples.md](live-activity-examples.md)。

## 向用户提问

`POST /v1/ask`（2026-12-01 起，C190.4）让代理在岛上问用户一个问题，并**挂着等**用户答完再返回，用户不用切回终端。它主要给 MCP 的 `ask_user` 工具用（见下一节），任何拿到令牌的脚本也能直接调。

- **字段**：`source`（必填，规则同弹消息）、`title`（必填，问题，200 字以内）、`name`（显示名，40 字以内，默认同 `source`）、`cwd`（调用方的工作目录，1024 字以内）、`body`（说明，1000 字以内）、`options`（2–4 个 `{ id, label }`，id 是 1–32 个小写字母、数字、`-`、`_`，不能重复；不给就是「是 / 否」，id 为 `yes` / `no`）、`allowText`（允许用户写一句回复，最多 2000 字）、`timeoutSeconds`（1–600，默认 300）。多余的字段回 400。
- **返回**：`{ status: "answered", option, text }`：`option` 是选中的 id 或 `null`，`text` 是写的回复或 `null`；`{ status: "unanswered" }`：到点没答，或用户点了「稍后」。**超时从不替用户选任何选项**。
- **首次允许**：调用方按「`source` + `cwd`」区分。岛上第一次看到这个调用方时，卡片先问「允许 X 在 <项目> 里向你提问吗」：「允许这一次」只放行这个问题；「总是允许」记进 `localStorage` 的 `fuyu-agent-ask-callers`，以后直接出问题，在 设置 → AI Agent → 在岛上审批 的「可以向你提问的代理」里能逐个撤销；「拒绝」让接口回 403（`The user did not allow X to ask questions here.`），不记住，下次照样再问。
- **卡片**：和阶段 1 的提问卡同一套外观，排在 Agent 审批之后、一次一张，卡上写「还有 N 个」；自动展开到 Agent 页、打字时推迟、处理完收起都和审批一样。前台正在看的会话、「在岛上审批」关着、免打扰、游戏模式下**照样弹**：是代理主动在等。
- **限制**：岛上最多排 8 个，满了回 429；AI Agent 内置插件关着时回 503（问题没地方显示）；关掉本机接口时排着的提问都按「没答」返回。

## 给 AI 工具用：MCP

浮屿的安装包里带一个小命令 `fuyu`（2026-12-01 起，C190.3），`fuyu mcp` 是一个走标准输入输出的 MCP 服务器：Claude Code、Codex、Cursor 这类 AI 代理把它拉起来，每调一次工具它就向本机接口发一次请求。它没有自己的权限：本机接口关着（默认）就什么都做不了，令牌、「允许修改」「允许弹消息」、剪贴板的「允许本地接口读取历史」、限频和来源静音全照上面的规矩来。

**在哪**：

| 系统 | 位置 |
|---|---|
| Windows | 安装目录下的 `bin\fuyu.exe`（安装目录里的 `fuyu.exe` 是岛本身，所以命令单独放进 `bin`） |
| macOS | `Fuyu.app/Contents/MacOS/fuyu-cli`（和应用一起签名；`Contents/MacOS/fuyu` 是岛本身） |

设置 → 本机接口 →「给 AI 工具用（MCP）」第一行显示它的完整路径，可以复制。开发版（`pnpm tauri dev`）旁边没有它，要先编译 `fuyu-cli` 这个 crate；只在发版构建里打进安装包。

**一键配置**：同一组里 Claude Code、Codex、Cursor 各一行，「添加」把浮屿写进它的 MCP 配置，「移除」只删这一条。改完重开那个代理生效。

| 代理 | 配置文件 | 写进去的内容 |
|---|---|---|
| Claude Code | `~/.claude.json`（设了 `CLAUDE_CONFIG_DIR` 时是那里的 `.claude.json`） | `mcpServers.fuyu = { "type": "stdio", "command": "<fuyu 的路径>", "args": ["mcp"], "env": {} }` |
| Codex | `~/.codex/config.toml`（或 `CODEX_HOME`） | `# BEGIN Fuyu MCP` 和 `# END Fuyu MCP` 之间的 `[mcp_servers.fuyu]`，`command` 和 `args = ["mcp"]` |
| Cursor | `~/.cursor/mcp.json` | `mcpServers.fuyu = { "command": "<fuyu 的路径>", "args": ["mcp"] }` |

- 只动名为 `fuyu` 的那一条，别的服务器和设置原样留着；文件不存在时新建，内容没变时不写。改之前把原文件复制成同目录的 `<文件名>.fuyu-backup`（每次覆盖成改前那一份）。
- 已经有一条 `fuyu` 但指向别处（例如下面旧的 `npx fuyu-plugin mcp`），那一行显示「指向别处」，「更新」把它改成这里的。Codex 里手写的 `[mcp_servers.fuyu]` 表（连同 `[mcp_servers.fuyu.*]` 子表）会换成浮屿管的那一块，免得同一个表写两遍让 Codex 读不了配置。
- 配置文件不是合法的 JSON，或 `mcpServers` 不是对象时不改，报错让你先修。
- Windows 上卸载浮屿时（不是升级），三家配置里的 `fuyu` 一并删掉，免得代理去启动一个已经不在的程序。
- 本机接口关着时这一组变灰，也不去读这三个文件。

其他支持 MCP 的工具，命令填 `fuyu` 的完整路径，参数填 `mcp`；也可以手动 `claude mcp add fuyu -- "<fuyu 的路径>" mcp`。

**工具**（名字和参数是对外契约，见 [contracts.md](../architecture/contracts.md)）：

| 工具 | 参数 | 转成 | 需要 |
|---|---|---|---|
| `notify` | `title`（必填，120 字以内）、`body`（500 字以内）、`durationMs`（1000–30000） | `POST /v1/notify` | 允许弹消息 |
| `list_todos` | `date`（`YYYY-MM-DD`）、`source`、`externalId`（需配 `source`） | `GET /v1/todos` | 待办内置插件开着（只读） |
| `add_todo` | `title`（必填，500 字以内）、`date`（`YYYY-MM-DD`）、`project`、`note`（1000 字以内）、`deadline`（`YYYY-MM-DD`）、`source`、`externalId`（成对提供时幂等 upsert） | `POST /v1/todos` | 允许修改 |
| `update_todo` | `id`（必填）、`title`、`completed`、`date`、`project`、`note`、`deadline`、`addFocusMinutes`（至少给一项） | `PATCH /v1/todos/{id}` | 允许修改 |
| `delete_todo` | `id`（必填） | `DELETE /v1/todos/{id}` | 允许修改 |
| `append_note` | `text`（必填） | `PUT /v1/note`（`append`） | 允许修改 |
| `read_clipboard` | `limit`（1–50，默认 20）、`query`（不分大小写的包含）；每条带 `id`（C207 起） | `GET /v1/clipboard` | 剪贴板的「允许本地接口读取历史」 |
| `change_clipboard` | `id`（来自 `read_clipboard`）、`action`（`copy` / `pin` / `unpin` / `delete`） | `POST /v1/clipboard/{id}` | 同上，另外每次都要用户在岛上点「允许」；工具最多等 135 秒（C207） |
| `ask_user` | `question`（必填，200 字以内）、`detail`（1000 字以内）、`options`（2–4 个 `{ id, label }`，不给就是「是 / 否」，id 为 `yes` / `no`）、`allowText`、`timeoutSeconds`（1–600，默认 300） | `POST /v1/ask` | AI Agent 内置插件开着；第一次由用户在岛上允许 |
| `activity` | `action`（必填：`start` / `update` / `end` / `wait` / `remove`）、`id`（必填）、`title`、`body`、`progress`、`state`、`icon`、`buttons`、`timeoutSeconds`（`wait` 用，1–300，默认 60） | `PUT` / `DELETE /v1/activities/{id}`、`GET /v1/activities/{id}/wait` | 允许实时活动 |

- `notify` 的来源是 `mcp-<代理报的名字>`（例如 `mcp-claude-code`），显示名用代理报的标题，所以「消息来源」里每个代理各一行，可以分开静音。被静音或免打扰时工具照样成功，但会明说「收到了、没弹出」。
- 参数不对回 JSON-RPC 错误 `-32602`；接口没开、浮屿没在运行、令牌不对、被拒（403）、功能关着（503）、太频繁（429）都回 `isError` 的结果，文字写明该去哪里打开哪个开关，不会悄悄成功。
- `activity`（2026-12-01 起，C190.2）的来源和显示名同 `notify`；`end` 默认 `success`、进度拉满、按钮清掉；`wait` 回「用户点了某个按钮」「活动已结束」或「没等到」，代理可以据此决定下一步（比如问用户要不要部署）。
- `ask_user`（2026-12-01 起，C190.4）带上 `fuyu mcp` 所在的工作目录，用户选了什么就原样告诉代理（「选了 X（id x）」「写了：…」）；没答就说「没人回答，什么都没选，自己决定，别当成同意」，**从不替用户选**。为了不被 Codex 默认 60 秒的工具超时掐断（`activity` 的 `wait` 最长 300 秒也一样），一键配置给 Codex 写上 `tool_timeout_sec = 630`（已经配过的显示「指向别处」，点「更新」换成新的）。
- 插件提供的工具排在这 10 个内置工具后面，见下一节。

### 插件提供的工具

2026-12-01 起（C190.6）插件可以用 `ctx.mcp.tool(...)` 给 AI 代理提供自己的工具（写法见 [插件文档](../plugins/services-and-slots.md)「给 AI 代理提供工具」）。

- **名字**：官方插件的工具是 `<插件 id>__<工具名>`，id 转成小写字母、数字和 `_`（`@fuyu/weather` 的 `forecast` 是 `fuyu_weather__forecast`）；其他插件的多一段由完整 id 算出来的标记：`<插件 id>-<12 位标记>__<工具名>`。所以第三方插件拿不到官方工具的名字，两个 id 只差标点的插件也不会同名；官方插件没装或停用时，它的名字空着，不会归别人。总长不超过 64。浮屿自己的内置工具名字里没有 `__`。
- **说明**：代理读到的说明以 `[From the Fuyu plugin "<显示名>" (<插件 id>)]` 开头，最多 1000 字；非官方插件的标题后面带插件 id，也不转告它自称的「只读」（有的代理会因此不问用户）。标题和说明（参数说明里的也算）去掉控制字符和看不见的字符，按完整字符截断。参数名、可选值、正则这类要精确对上的，不改写：带隐藏字符、单段超过 500 字、参数名超过 80 字，或者整份超过 6000 字、32 层时，这个工具不登记，日志里写明是哪一处，插件和别的工具照常。工具属于哪个插件由主宿主认定，插件自己改不了。
- **链路**：`fuyu mcp` 回 `tools/list` 时先列自己的内置工具，再问 `GET /v1/mcp/tools` 补上插件的（接口没开、浮屿没在运行时就只有自己的内置工具）；名字带 `__` 的 `tools/call` 转成 `POST /v1/mcp/tools/call`，Rust 在这次请求自己的线程上把调用交给插件宿主执行，最长等 120 秒，不经过岛窗口。插件跑在工作线程或独立进程里时由主宿主转过去（C327，0.4.2-beta.1 起；以前列不出来）：列工具时各插件同时问，每个最多等 2 秒，没答的这次不列。插件停用、重启或崩溃时，等着的调用马上回错误。代理发 `notifications/cancelled` 时，`fuyu mcp` 调 `POST /v1/mcp/tools/cancel` 把那次调用停掉。
- **开关**：不另设总开关，本机接口开着就能用。官方插件的工具默认开，其他插件的（含开发中的）默认关，要用户逐个打开（C327，0.4.2-beta.1 起）。设置 → 本机接口最下面「插件提供的工具」列出每个正在运行的插件工具（本机接口关着或没有插件注册工具时这一组不显示），可以逐个开关：关掉的记在 `plugins.yml` 里 `local-api` 的配置 `toolsOff`，打开的第三方工具记在 `toolsOn`（都是 `"插件 id/工具名"` 的 JSON 数组字符串，两边都有时算关）。关掉的不出现在 `tools/list`，直接调回 403。 `toolsOn`、`toolsOff` 只有设置窗口能改；卸载插件时它的记录一起删掉。默认关防的是没留意就多出工具，不是安全屏障：工作线程里的插件和插件宿主权限相同，能改 `plugins.yml`（边界见 [v3-boundary.md](../architecture/plugins/v3-boundary.md)）。
- **结果**：插件返回的字符串原样给代理，别的值转成 JSON，什么都没返回时是「Done.」；超过 10 万字截断。插件抛出的错误以 `isError` 的结果交给代理，带插件自己的错误信息。
- 代理一般只在启动时读一次工具列表，插件装好、启用或开关改过之后要重开代理。

`fuyu health` 查本机接口通不通：打印 `/v1/health` 的结果，失败时打印原因并以 1 退出。端口和令牌每次调用都从 `local-api.json` 重新读，岛换了端口或重新生成令牌也不用改代理的配置。找配置文件的顺序：`--config <路径>`、环境变量 `FUYU_HOME`、程序旁边（或上一层）有 `fuyu-portable.txt` 时的 `data` 文件夹、系统数据目录（Windows `%APPDATA%\com.tixxin.fuyu`，Mac `~/Library/Application Support/com.tixxin.fuyu`；数据目录换到别处时岛会在这里留一份）、`~/.fuyu`。开发版写进配置的会带 `--config`，指向开发版自己的文件。

### 旧的 npm 版

`fuyu-plugin mcp`（C43、E59）是 npm 包里的 Node 版，要先装 Node，工具名不一样：`clipboard_history`、`todos_today`、`daily_note`、`todo_add`、`todo_update`、`todo_delete`、`daily_note_set`、`agent_status_report`、`agent_status_clear`、`island_notify`。它还能用（`npx -y fuyu-plugin mcp`），新装的用上面的 `fuyu mcp` 就行。

## 示例

PowerShell：

```powershell
$config = Get-Content "$env:APPDATA\com.tixxin.fuyu\local-api.json" | ConvertFrom-Json
$api = "http://127.0.0.1:$($config.port)/v1"
$headers = @{ Authorization = "Bearer $($config.token)" }

Invoke-RestMethod "$api/todos" -Headers $headers
Invoke-RestMethod "$api/todos" -Method Post -Headers $headers -ContentType "application/json" `
  -Body (@{ title = "写周报" } | ConvertTo-Json)
Invoke-RestMethod "$api/note" -Method Put -Headers $headers -ContentType "application/json; charset=utf-8" `
  -Body ([Text.Encoding]::UTF8.GetBytes((@{ append = "10:30 开会" } | ConvertTo-Json)))
```

curl：

```bash
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:39271/v1/todos
curl -X PATCH -H "Authorization: Bearer $TOKEN" -d '{"completed":true}' \
  http://127.0.0.1:39271/v1/todos/<id>
```

## 实现说明

AI Agent 状态由 Rust 直接处理（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/external.rs`）。待办和笔记存放在家目录的 `todos.json` 中（2026-11 起；更早的版本存在主窗口的 `localStorage`，首次启动时由主窗口迁移过来）。请求的处理流程是：

1. Rust（`src/desktop/tauri/crates/fuyu-kernel/src/local_api/`）校验请求并转换成方法名，例如 `todos.add`。路由是写死的清单（`routes.rs`）：命令表（`CommandTable`）里有、清单里没有的命令调不到，和不存在的路径一样回 404。
2. 岛屿刚启动、主窗口还没完成迁移时，待办请求最多等 10 秒。
3. 待办在 `todos.json` 时，由 Rust 经命令表直接读写（`src/desktop/tauri/crates/fuyu-kernel/src/todos/calls.rs`，规则与 `src/desktop/ui/features/todos/apiCommands.ts` 相同），再通知主窗口刷新界面。主窗口卡住或没有显示时也能正常读写。
4. 只有迁移失败、这次运行仍在用 `localStorage` 时，才像以前一样通过事件 `local-api-request` 交给 `main` 窗口执行（2026-11-16 起由岛上的桥接住，经窗口里的 `todos/v1` 服务交给待办，E36.3.38）；窗口 5 秒内没有回应时返回 504。

界面会实时刷新，修改也会和手动操作一样被保存。待办插件关着时这些路由回 503（见上面「功能关着时」）。

HTTP 服务是内置插件 `local-api` 的后台 `server`（`src/desktop/tauri/crates/fuyu-kernel/src/local_api/background.rs`），由插件开关表起停；「功能关着时」的规则在同目录的 `switches.rs`；岛窗口、系统剪贴板、插件宿主和开发版调试路由由外壳的 `src/desktop/tauri/src/local_api/host.rs` 提供；设置页的命令（`get_local_api_info`、`reset_local_api_token`、`copy_local_api_token`）在 `local_api/settings.rs`，页面在 `src/desktop/ui/features/local-api/`（`LocalApiSettings.tsx` 组装各组，`LocalApiAccess.tsx` 是权限，`LocalApiSenders.tsx` 和 `senders.ts` 是消息来源，`LocalApiExample.tsx` 和 `example.ts` 是示例），令牌只由 Rust 写进剪贴板，不回窗口。岛上接 `local-api-request` 的桥已并入主体 `src/desktop/ui/features/plugin-kernel/island-bridge/`（由 `plugin-kernel/plugin/runners.tsx` 以 `builtin` 拥有者登记，不是插件、不可关闭）：这座桥还给岛屿实验台用，所以不归本机接口，关掉本机接口不撤它。

弹消息（内核 `local_api/notify.rs`）：Rust 校验字段、查「允许弹消息」、按来源限频并记住显示名，再经 `local-api-request`（方法 `notify`，参数 `{ source: "local-api/<source>", name, title, body, durationMs }`）交给岛；岛上的桥（`src/desktop/ui/features/plugin-kernel/island-bridge/notice.ts`）记下这个来源、查它有没有被静音，没静音就调窗口里的 `island-notices/v1` 弹出，和插件的消息走同一个出口。静音和来源列表用的是插件消息那一套存储（`fuyu-plugin-notice-mutes`、`fuyu-plugin-notice-senders`，`src/desktop/ui/lib/plugin-notice-mutes/`）。
