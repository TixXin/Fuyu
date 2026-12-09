# 剪贴板历史改存 SQLite：分步计划

任务：[D144](../../tasks/0-archive/D/D144.md)（issue #1493）。调研依据：[剪贴板下一步](../../research/features/clipboard-next-steps.md)。方案三点经总控会话 2026-12-05 确认并改过四处（本文已按改后的写）。D144 不进 0.3.16 的 beta：先在一份真实历史的拷贝上跑通迁移、回退、升降级，用户看过后进下一个 beta。

## 上线方式（2026-12-05 总控会话定）

默认存储最初为 JSON：`settings.storage` 默认 `"json"`，用户在设置「历史存储方式」里选「数据库（新）」才迁移；库存在时以库为准，JSON 里写的存储方式只在没有库时起作用。默认值翻成数据库已在 [D147](../../tasks/0-archive/D/D147.md) 完成（2026-12-09 起默认 `"sqlite"`，仍保留 7 天 JSON 备份窗口与切回 JSON 选项）。下文「启动时怎么选」写的是启用数据库后的行为。

## 现状

- 内存里是一整份 `ClipboardHistoryState`（条目 `Vec`、设置、常用短语、同步墓碑），服务的逻辑都直接改它。
- `persist_locked` 每次变化把整份克隆成 `PersistedClipboardHistory`，`persist.rs` 的写入线程防抖 200ms 后整份序列化，原子替换 `clipboard-history.json`。500 条约 5.4 MB（缩略图已不内联）。
- 图片在 `clipboard-images/`，文件名是哈希，JSON 和数据库都只存路径。

## 分步

1. **本文**。
2. **导出**：已有 `export_clipboard_history`（`fuyu-clipboard-<日期>.json`，见 `transfer.rs`），格式不变，回退时照样能用。
3. **迁移 + 按条写入 + 回退**（这一步，见下文）。内存模型不动，只换写入：和上次写下的内容比，按条增删改，一个事务。
4. 之后再拆提交：按时长保留 + 可选条数上限（固定和收藏不删）；trigram 全文索引（查询里有不到 3 个字的词走 `LIKE`）；图片按内容哈希去重。

## 文件和表

数据目录里：

| 文件 | 说明 |
|---|---|
| `clipboard-history.db`（WAL，另有 `-wal`、`-shm`） | 新的主存储 |
| `clipboard-history.db.tmp` | 迁移时的临时库，提交并关闭后原子改名成 `.db`；启动时发现残留就删 |
| `clipboard-history.json` | 迁移后作为**备份**留一个窗口期，旧版本照旧读它 |
| `clipboard-history.db.broken-<时间>` | 打不开的库改名留证，不删 |

表：

- `items(id TEXT PRIMARY KEY, hash TEXT NOT NULL, copied_at INTEGER NOT NULL, body TEXT NOT NULL)`：`body` 是一条记录的 JSON（和 JSON 文件里一条的格式相同，不含缩略图 data URL）。
- `meta(key TEXT PRIMARY KEY, value TEXT NOT NULL)`：`schema`（1）、`settings`、`snippets`、`snippetTombstones`、`favoriteTombstones`、`order`（条目 id 的顺序）、`createdAt`，以及下面的备份窗口和恢复记录。

写入：写入线程记着上次写下的每条 `body`，每次只对新增、变了的条目 `INSERT OR REPLACE`、对没了的 `DELETE`，再更新变了的 `meta`，一个事务。顺序存在 `meta.order`（500 条约 10 KB），不用每条带位置。

## 启动时怎么选

1. 有 `.db`：打开并检查 `meta.schema`。
   - 正常 → 用它；再按「备份窗口」和「从旧版本升回来」处理 JSON。
   - 打不开、`schema` 缺失或读条目出错 → 把 `.db`（和 `-wal`、`-shm`）改名为 `.db.broken-<时间>` 留证，在 `meta.recovered` 记下（剪贴板窗口顶上显示一条说明，用户点掉才消失）；还有备份 JSON 就从它起一个新库，没有就从空开始。**不会**拿旧 JSON 悄悄重迁覆盖。
2. 没有 `.db`：
   - 有 JSON 且它的 `settings.storage` 不是 `"json"` → 迁移：删残留 `.tmp`，在 `.tmp` 里一个事务导入，提交、关闭后改名成 `.db`；JSON 一字不改，`meta` 记下它的 sha256、大小、当时全部条目的 `hash` 清单（`backupHashes`）和短语 id 清单（`backupSnippets`）。
   - JSON 写着 `storage: "json"`（用户改回过 JSON）→ 照旧用 JSON。
   - 都没有 → 建一个空库，没有备份窗口。

断电：任何一步断掉，下次启动要么还是「没有 `.db`、JSON 原样」（重迁一次），要么是一个完整的 `.db`。

## 备份 JSON 的窗口期

- 库成功打开满 7 天且至少 3 次启动后，删掉备份 JSON（`meta.backupOpenCount`、`meta.backupSince`）。之后要回旧版本，走「改回 JSON 存储」或导出。
- 窗口期内，新版本里删掉的条目（删除、清空、按保留规则清理、改了文字后的旧内容）和删掉的短语，都要同步从备份 JSON 里去掉：每次写入后，`backupHashes` 里有、当前已经没有的，重写一次备份 JSON 把它们去掉，更新 sha256 和清单。备份 JSON 只会变少，不会把新复制的内容写进去。

## 从旧版本升回来

旧版本只认 JSON，它改的是备份 JSON。再用新版本启动时，JSON 的 sha256 和 `meta` 记的不一样，就合并：

- JSON 里有、`backupHashes` 里没有的条目 → 加进库（库里已有同 `hash` 的跳过）；
- `backupHashes` 里有、JSON 里没有的 → 在库里删掉（旧版本里删掉的不复活）；
- 两边都有、JSON 那条 `copiedAt` 更新的 → 用 JSON 那条的收藏、备注、标签、`copiedAt`；
- 库里迁移后新增的 → 保留。
- 短语按 id 同样处理。合并后用 JSON 当前的 sha256 和清单更新 `meta`。

窗口期过后旧版本再写出一份新 JSON：库里没有备份记录，就只把 JSON 里多出来的加进库，并把它当新的备份 JSON，窗口期重新算。

## 改回 JSON

设置里的 `storage`（`"sqlite"` 默认 / `"json"`）。改成 `"json"`：写入线程先把当前全部内容整份写成 `clipboard-history.json`（带 `storage: "json"`），再删掉库文件，之后照旧整份写 JSON。改回 `"sqlite"` 就按「没有 `.db`」迁移。升级前备份（D58）的清单加上 `clipboard-history.db`，备份前先把 WAL 合进主文件。

## 测试

样本按各版本 `PersistedClipboardHistory` 的真实字段造（`store/sqlite_tests.rs`）：

- 没有 `version` 的最初格式（C22）；带 `html`、`files`、`source`、`tags`、`ocrText`、`masked`（C24）；`version` < 3（`hideFromCapture` 迁移，C38）；带 `truncated`（C84）；带 `editedAt`、改过的图片（C101.3、C101.4）；现行 v3 带短语、墓碑、收藏同步字段；带 `private`、`fromSync`、`pinKey`、`pinOrder`、`note`；500 条夹 20 张图。
- 坏样本：截断的 JSON、空文件、未知字段。
- 每个样本：迁移后读出来和旧的 `load_history` 读出来逐字段相等；回退成 JSON 后 `load_history` 读得回来。
- 断电：残留 `.tmp`、提交前断（只有 `.tmp`）、改名后断，各自再启动的结果。
- 窗口期内删一条后，备份 JSON 里确实没有它；7 天、3 次启动后备份被删。
- 库损坏：改名留证、有 `meta.recovered`、从备份 JSON 起新库，不会无提示重迁。
- 旧版本删了一条再升回来，那条不复活；旧版本新加的进库。

## 对外契约

`contracts.md`、`data-storage.md` 同提交更新：新文件、`settings.storage`、快照多 `storage`（当前存储、恢复说明）、新命令 `dismiss_clipboard_storage_notice`。`clipboard-history.json` 的格式不变。
