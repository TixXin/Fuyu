---
status: active
last_reviewed: 2026-12-08
---

# 待办与笔记「实体—归档—循环—提醒」统一生命周期方案

> 状态：已落地（2026-12-08 复核），保留作待办与笔记生命周期现行规格说明。

任务：[D182](../tasks/0-archive/D/D182.md)（issue #1733；子任务 [D182.1](../tasks/0-archive/D/D182.1.md) / [D182.2](../tasks/0-archive/D/D182.2.md) / [D182.3](../tasks/0-archive/D/D182.3.md) / [D182.4](../tasks/0-archive/D/D182.4.md)），对应反馈集群 P1#4（覆盖 `FB-56~68` 及相关历史回归）。四个 Phase 已于 2026-12-07 全部完成并归档。

## 1. 背景与问题聚类

近期集中出现的待办与笔记反馈看似分散在交互、循环、提醒与归档四处，底层指向同一组生命周期割裂：

| 反馈 / Issue | 现象摘要 | 暴露的底层架构割裂 |
|---|---|---|
| `#1524`、`#1525`、`#1529`、`#1557`、`#1565`、`#1572` | 菜单分组、悬停信息、原位删除确认、收起联关 | 待办行状态与弹窗生命周期散在多个组件 hook，缺少统一元数据视图 |
| `#1531`（FB-59）、`#1564`（FB-58） | 循环停止次数 `remaining`、周/月/年/农历循环节点 + 挪期 | `TodoItem` 与 `ScheduledTodo` 字段不对称（挪期被迫加 `belongsToToday` 豁免防丢子任务/专注）；提醒时刻耦合在标题前缀 `HH:mm` |
| `#1381`（C195.1） | 进度环 / 本地接口勾掉重复待办不排下一次 | 循环派生全在前端 `completedRef` + `subscribeTodoCompletions`，Rust `calls.rs` 不理解 `recurrence` |
| `#1570`（FB-60）、`#1613`（FB-60 跟进） | 临期/到期/逾期三阶段强弱提醒、逻辑日与勿扰边界 | 提醒拆在 4 套 hook 与 4 个模块内存 `Set` 中，逻辑日边界、启动宽限与重弹去重各自实现 |
| `#1473` | 跨天重置后归档页看不到历史笔记与附图 | 笔记存在 `dailyNote`（单日重置并归档）与 `notes: TodoNote[]`（一次性 seed 的永久多笔记）双轨 |
| `#1500`（D146） | 归档不跟随 `todos.json` 更新，跨天/保存覆盖同步归档 | 跨天翻篇由前端分多次 `queueTodoChange` 写入，与 Rust `without_conflicts` 及 `sync/categories/todos.rs` 发生竞态 |

四个根因归纳：
1. **实体模型不对称**：今日 `TodoItem` 与未来 `ScheduledTodo` 缺字段对齐；笔记双轨并存。
2. **跨天无原子事务 + 同步键冲突**：`useTodoRollover.ts` 分步改 5 个字段；`sync/categories/todos.rs` 把 `todos` / `scheduled` / `archives[*].todos` 塞进同一按 `id` 索引的 `Doc.entries`，迫使顺延条目重生 UUID（`createTodoId()`），破坏实体连续性并导致双机同时跨天产生重复待办。
3. **循环派生多入口漂移**：缺少稳定 `seriesId`，靠 `(title, project, recurrence)` 文本去重；Rust 侧完成待办不能原地原子派生下一次。
4. **提醒调度碎片化**：15s / 30s 双轮询 + 独立告警时钟 + 易失内存 `Set`，且与日历会前提醒尚无共享去重键（见 [todos.md](../design/todos.md)）。

---

## 2. 统一实体模型与不变量

不改变 `todos.json` 顶层结构与 `localStorage` 键名，在领域层收口为两类一等实体（**待办实体**与**笔记实体**）加一类只读派生视图（**按日归档快照**）：

### 2.1 待办实体（`TodoItem` / `ScheduledTodo` 字段对齐）

- 逻辑上「今日待办」与「已安排待办」是**同一实体在不同阶段**（`today` ↔ `scheduled`），不再因为改期或改循环节点丢失数据：
  - `ScheduledTodo` 追加可选兼容字段：`subtasks?: TodoSubtask[]`、`carriedFrom?: string`、`seriesId?: string`、`timeOfDay?: string`（`HH:mm`）。
  - `TodoItem` 追加可选兼容字段：`seriesId?: string`、`timeOfDay?: string`、`entityId?: string`（仅归档快照携带，指向原活跃实体 `id`）。
  - 挪期（今天 ↔ 未来、`anchorMove.ts`）保留全部结构字段（除今日运行时态 `startedAt`、`focusMinutes`、`focusedAt`、`completed`）。
- **提醒时刻解耦（兼容标题前缀）**：新增可选结构化字段 `timeOfDay?: "HH:mm"`。读取时若 `timeOfDay` 缺失则回退 `parseLeadingTodoTime(title)`；写入时保持与现有面板体验一致（兼容期可继续保留标题前缀或由单一格式化函数决定展示，确保旧版与 Markdown 导出不丢失时间）。

### 2.2 顺延实体连续性与同步键隔离（关键不变量）

现行 `src/desktop/tauri/crates/fuyu-kernel/src/sync/categories/todos.rs` 将 `todos`、`scheduled`、`archives[*].todos` 与 `notes` 统一放入 `Doc.entries` 并以 `id` 为主键、`place` 区分位置。若同一 `id` 同时出现在昨日归档和今日列表，旧版同步对端会发生键覆盖。

- **推荐方案（方案 A — 活跃保 `id`、快照隔离键）**：
  - 未完成待办跨天顺延时，**今日活跃待办保留原 `id`**（仅重置 `startedAt` / `focusMinutes` / `focusedAt`，按规则设置 `carriedFrom`）。
  - 写入昨日 `archives[date].todos` 的只读历史条目，使用确定性快照键 `id = "<originId>@<YYYY-MM-DD>"`，并记录可选字段 `entityId = "<originId>"`（已完成并停留在归档里的条目可直接沿用原 `id`，或统一快照键策略）。
  - **收益**：① 顺延后插件/MCP 持有的 `id` 不断链；② 双机各自跨天对同一未完成待办产生**相同 `id`**，同步合并天然收敛为 1 条，不再双份克隆；③ 归档快照与活跃实体 `id` 互不冲突，**100% 兼容旧版 `sync/categories/todos.rs`**；④ 本周小结与历史回看可按 `entityId ?? id` 追溯全轨迹。
- **备选方案（方案 B — 沿用换新 `id` + 追加 `lineageId`）**：改动更小，但无法解决双机跨天重复条目与外部引用断链。

### 2.3 笔记实体与图片引用单一图谱

- 确立 `notes: TodoNote[]` 为**唯一用户交互主存**；新增可选字段 `dailyDate?: "YYYY-MM-DD"` 标记某条笔记是否对应某日「当日笔记」视图。
- `dailyNote`（顶层字段）与 `archives[date].dailyNote` 降级为**兼容投影**：
  - 本地接口 `note.get` / `note.set`、MCP、Markdown 导出及旧版同步继续透明读写，Rust 侧在写入 `dailyNote` 时同步更新对应 `dailyDate == data.date` 的 `TodoNote`（反之亦然，单向主写、事务内同步投影）。
  - 跨天时，昨日对应 `dailyDate` 的内容冻结进 `archives[yesterday].dailyNote`（保障 `#1473` 归档回看与附图展示），同时保留在 `notes[]` 中可按需检索/置顶；`noteTemplate` 仅在新一天开始且无内容时初始化今日笔记投影。
- **图片 GC 单一图谱**：`screenshots/kept/` 的引用检查统一扫描 `{ todos, scheduled, notes, unexportedArchives }` 四源；已导出 Markdown 的归档（`savedToDisk || filePath`）按既定契约豁免清理；编辑器内正在编辑的笔记继续保留剪切/粘贴宽限，仅在显式移除附图、删除实体或未导出归档过期时回收。

---

## 3. 原子跨天与归档状态机

```mermaid
stateDiagram-v2
    [*] --> Scheduled: "创建未来待办 / 循环派生"
    Scheduled --> Today: "逻辑日 <= targetDate（原子并入）"
    Today --> Scheduled: "改期 / 循环节点对齐未来"
    Today --> InProgress: "开始任务（支持多项并行）"
    InProgress --> Today: "结束 / 暂停（记入 focusMinutes）"
    InProgress --> Completed: "勾选完成（结转专注 + 原子派生下次）"
    Today --> Completed: "勾选完成（原子派生下次）"
    Completed --> Today: "取消勾选（不删已派生下次，保留 seriesId）"
    Today --> CarriedOver: "逻辑日翻篇且开启顺延（保留 id，昨日写快照）"
    CarriedOver --> Today: "落入新逻辑日列表"
    Today --> Archived: "逻辑日翻篇且未开顺延（若为循环则原子派生下次）"
    Completed --> Archived: "逻辑日翻篇冻结进 archives[date]"
    Archived --> [*]: "超过 archiveRetentionDays 清理"
```

### 原子翻篇事务（Rust `todos::service::rollover`）

将当前分散在前端 `useTodoRollover.ts` + `useTodos.ts::startDay` + `useScheduledTodos.ts` 的多步写操作，收口为**单条 Rust 命令** `rollover_todos_day(params)`（`todos.json` 单次 `revision + 1` 原子落盘）：

```mermaid
flowchart LR
    T["前端触发器\n(启动 / focus / 逻辑日边界定时器)"] --> CMD["Rust rollover_todos_day\n(expectedDate, targetDate, prefs, holidays)"]
    CMD --> CHK{"data.date == expectedDate\n且 data.date < targetDate ?"}
    CHK -- "否（已被同步或他处翻篇）" --> NOOP["返回当前快照（幂等无操作）"]
    CHK -- "是（持锁单事务）" --> TX["1. 归档昨日快照（与已有归档合并）\n2. 未开顺延时派生遗留循环\n3. 顺延未完成（保 id、清 focus/startedAt）\n4. 并入到期 scheduled（返回 dueList）\n5. 重置 activeTodoId 与 dailyNote 模板\n6. 推进 date = targetDate + HLC 重签"]
    TX --> SAVE["原子写 todos.json + 广播 todos-changed"]
    SAVE --> SIDE["前端收到回执后执行副作用：\n按需导出昨日 Markdown + 推到期提醒"]
```

- **幂等与防覆盖**：若跨天前同步已将远端 `archives` 合并进来，`TX` 第 1 步在 Rust 锁内调用统一的 `merge_archives`，彻底消除前端 `useTodoArchives.ts` 与 Rust `service.rs` 双套合并逻辑造成的覆盖风险（`#1500`）。
- **失败隔离**：Markdown 写盘（用户外部目录可能不可用/权限受限）放在事务落盘之后作为可重试副作用，不阻塞状态机推进；写盘成功后仅回填对应归档的 `savedToDisk` / `filePath`。

---

## 4. 循环待办单源派生

- **统一标识 `seriesId`**：首次为待办挂载 `recurrence` 时生成 UUID 写入 `seriesId`，后续每次派生的下一次 `ScheduledTodo` 继承同一 `seriesId`。
- **单源引擎下沉 Rust（`src/desktop/tauri/crates/fuyu-kernel/src/todos/recurrence.rs`）**：
  - 统一实现 `daily` / `workdays`（支持调休节假日表）/ `weekly`（`weekdays`）/ `monthly`（`monthDay`）/ `yearly` 与 `lunarYearly`（`month` + `monthDay`），以及 `remaining` 递减归零停止（`#1531`、`#1564`）。
  - 去重判定优先匹配 `scheduled` 中同 `seriesId` 且日期晚于基准日的条目；无 `seriesId` 的旧数据回退现行 `(title, project, recurrence)` 匹配。
  - **所有完成入口同源**：UI 勾选、本地 HTTP API / MCP（`todos.update`）、插件 `todos/v1`、子任务全勾自动完成，全部在 Rust 变更事务内同步完成「标记 `completed = true` + 派生下一条 `ScheduledTodo`」，**单次 revision 原子提交**。前端不再依赖 `subscribeTodoCompletions` 二次补写，从根本上消灭 `#1381` 类丢派生缺陷。
  - 节假日数据：复用现有日历节假日源，变更时通过轻量命令同步缓存到 Rust 侧供 `workdays` 调休计算（无缓存时降级周一至周五，与现行契约一致）。

---

## 5. 统一提醒调度与时钟模型

将现行 4 处分散调度（`useTodoStagedReminders`、`useTodoWrapUpReminder`、`useTodoAlertClock`、`useScheduledTodos` 到期推送）收敛为**单一调度器 `TodoReminderScheduler`**：

1. **单一逻辑日时钟**：统一由 `getLogicalTodoDate(now, dayStartHour)` 与 `nextLogicalDayBoundaryMs` 驱动；采用「精确下一次边界 `setTimeout` + `focus` / `visibilitychange` / 系统休眠唤醒复检」，替代并行的 15s + 30s 轮询定时器，降低空闲唤醒。
2. **纯函数评估管线**：`(todos, duePromoted, logicalDate, nowMs, prefs) -> { uiAlerts, dispatches }`
   - 统一覆盖 4 类提醒：`due-promoted`（到期并入）、`timed-staged`（带时刻临期/到达/逾期）、`deadline-staged`（截止日临期/到达/逾期）、`wrap-up`（每日收尾）。
   - UI 行高亮、角标等级与弹窗推送读取**同一份评估结果**，避免界面状态与弹窗触发口径漂移（`#1570` / `#1613`）。
3. **稳定去重键与轻持久化**：
   - 去重键统一格式：`<kind>:<logicalDate>:<entityId>:<stage>[:<timeKey>]`（收尾提醒为 `wrap-up:<logicalDate>`）。
   - 借助方案 A 顺延保留 `entityId`，跨天顺延不会在同一逻辑日误重弹；已触发键缓存于轻量本机键 `fuyu-todo-reminder-seen`（不进 `BACKUP_KEYS`、不同步、仅留最近 2 个逻辑日），WebView 重载或崩溃恢复后不重复轰炸，冷启动仍保留 `TIMED_REMINDER_STARTUP_GRACE_MS`（2 分钟）防历史补弹。
4. **统一投递路由与跨模块去重预留**：
   - `weak` 仅驱动岛内视觉状态；`strong` 经单一投递器统一判断 `gameDoNotDisturb` 与全屏勿扰，按需同时发 `reminders/v1` 卡片与 `todo_notify` 系统通知（`tag` 规范化 `todo:` 前缀）。
   - 暴露统一关联键 `todo-timed:<logicalDate>:<entityId>:<timeKey>`，为后续与日历「会前 1 分钟提醒」去重预留对接点（见 [todos.md](../design/todos.md)）。

---

## 6. 存储契约与零破坏兼容迁移

| 契约项 | 兼容策略 | 说明 |
|---|---|---|
| `localStorage` 全部 `fuyu-todo-*` / `fuyu-todos*` / `fuyu-archives` / `fuyu-notes*` / `fuyu-daily-note` 键 | **零变更**（不改名、不删除） | 严格保留 [contracts.md](contracts.md) 与 [data-storage.md](data-storage.md) 清单；新增去重缓存 `fuyu-todo-reminder-seen` 仅限本机且不进 `BACKUP_KEYS` |
| `todos.json` 版本号与顶层字段 | **保持 `version: 2`** | 仅在条目内追加可选字段（`seriesId`、`timeOfDay`、`entityId`、`dailyDate`、`ScheduledTodo.subtasks/carriedFrom`），旧数据缺字段按默认兼容读取 |
| `sync/categories/todos.rs` 同步格式 | **零格式破坏** | 仍走 `Doc.entries`（`place` 标位置）+ `Doc.notes` + `tombstones`；借助方案 A 的归档快照键隔离与 Rust `keep_unknown`，新旧客户端混同步不覆盖彼此数据 |
| `todos/v1` 插件与本地 HTTP / MCP 接口 | **向后兼容** | 原请求/响应字段不变；`todos.update` 勾选完成在 Rust 侧原地派生下次，对外更一致；后续可按需增补可选 `recurrence` / `notes` 接口 |
| 降级回旧版本 | **安全降级** | 旧版忽略新增可选字段；回退后仅失去 `seriesId` 精匹配与结构化 `timeOfDay`（因兼容期仍保标题时间），不丢待办、归档或笔记内容 |

---

## 7. 分阶段落地计划与验收测试

| 阶段 | 交付范围 | 关键验证（单元测试 + Rust 测试 + 回归页） |
|---|---|---|
| **Phase 1：实体对齐 + 原子跨天** | `ScheduledTodo` 字段对齐；方案 A 归档快照键；Rust `rollover_todos_day` 单事务与幂等守卫；前端 `useTodoRollover` 瘦身 | Rust 单测覆盖跨天幂等、并发 sync 归档合并、顺延保 `id` + 昨日快照不冲突；双机跨天同步单测（无重复条目）；`pnpm test:changed` |
| **Phase 2：循环单源下沉 Rust** | `seriesId` 补齐；Rust `todos/recurrence.rs` 统一计算（含节假日缓存、农历、`remaining`、循环节点）；UI/API/MCP/跨天全走单源 | 前后端算法一致性对照表测试（覆全 6 种周期 + 农历闰月/月底 + 调休 + `remaining=1`）；API/MCP 完成直接断言下次已入 `scheduled` |
| **Phase 3：统一提醒调度与结构化时刻** | `TodoReminderScheduler` 单一时钟与评估器；`fuyu-todo-reminder-seen` 重载防重弹；`timeOfDay` 兼容读写桥接 | 覆盖 `dayStartHour` 跨午夜、三阶段强弱切换、游戏全屏勿扰、WebView 重载不重弹、收尾提醒窗口单测；待办面板回归页快照核验 |
| **Phase 4：笔记双轨收口与图片 GC 统一** | `dailyDate` 投影联动 `dailyNote` 与 `notes[]`；统一图片 GC 四源图谱；补齐归档历史笔记回看边界 | `note.set` / UI 编辑双写一致性测试；跨天归档历史笔记与附图只读回看测试；已导出 Markdown 归档过期不误删图片测试 |

---

## 8. 已拍板决策（2026-12-07 总管定）

1. **顺延实体 ID 策略（方案 A）**：未完成待办顺延时活跃实体保留原 `id`，昨日归档快照使用确定性键 `<originId>@<date>` 并附带 `entityId: "<originId>"` 隔离，兼顾双机同步防重、外部引用连续性与旧同步对端兼容。
2. **循环派生下沉边界**：Phase 2 将循环步进计算与节假日缓存统一迁入 Rust `todos::service` 作为单一真相，消除插件 / MCP / 离线完成漏排下一次。
3. **笔记双轨收口口径**：Phase 4 确立 `notes[]` 为唯一交互主存，`dailyNote` 收敛为绑定 `dailyDate` 的兼容投影（保留 `note.get` / `note.set`、Markdown 导出、归档回看与旧同步兼容）。

### 落地硬性约束（总管定）
- 每个 Phase 一组提交、一次 land；按序推进，每完成一个 Phase 汇报后再开下一个（先做 [D182.1](../tasks/0-archive/D/D182.1.md)）。
- 每个 Phase 均须提供**旧数据读入兼容测试**（现行 v2 `todos.json` 与脱敏旧 `localStorage` 样本迁移前后逐项对比）与**旧同步对端可读单测**（证明旧版 `sync/categories/todos.rs` 读得懂新产出数据）。
- 跨天原子事务必须具备**幂等与并发 Rust 单测**（同一天重复触发、两个窗口同时触发）。
