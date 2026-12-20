# 闲置占用第 6 轮：大会话库与常驻轮询（#2137）

> 日期：2026-12-17。起因：[#2137](https://github.com/TixXin/fuyu/issues/2137)（外部用户报告大会话库下收起闲置时 `fuyu.exe` 约占单核 23%，提议把扫描窗口和历史保留拆开）。范围：会话扫描链路逐行核对 + 合成数据实测；Rust 常驻线程、前端定时器与插件宿主的全量代码盘点（agy 只读审计，Claude 抽查）。总任务 [D218](/docs/tasks/0-archive/D/D218.md)，历史插件与设置拆分 [B123](/docs/tasks/0-archive/B/B123.md)。前几轮见 [idle-usage.md](idle-usage.md)。

## 结论

1. **#2137 的根因找到了，不是「时间窗太宽」本身，是会话缓存上限太小。** `session_scan.rs` 的解析缓存最多留 128 个文件（`MAX_CACHED_SESSIONS`），而且只给最后显示出来的前 12 条刷新「最近用过」。时间窗里的会话文件一多过 128 个，每轮扫完都要淘汰一批，下一轮再把它们整段重读重解析，一直循环。合成数据实测：时间窗 24 小时、400 个近期文件时**每轮扫描 1.68 秒**，1 小时窗只要 11 毫秒；收起闲置时每 3 秒扫一轮，就是单核 50% 上下。报告人的 23% 落在这个区间里（约 200 多个文件）。修法见 [D218.1](/docs/tasks/0-archive/D/D218.1.md)，修完后窗口宽窄对开销影响就小了。
2. **不新增「扫描窗口」这个设置。** 岛上要显示一个会话就得扫到它，扫描窗口只能等于显示范围；单独开放给用户只会多一个看不懂的选项。缓存修好后，显示范围选 24 小时也不贵。
3. **要看几天前的会话，做成官方插件「会话历史」**（[B123](/docs/tasks/0-archive/B/B123.md)）：订阅现有的 `agents.watch` / `agents.sessions`，把列表级字段记到插件自己的数据目录，**不新增任何扫描**；保留天数、记录哪些代理、要不要记标题都是这个插件的设置。这就是用户说的「把这个选项拆成多个设置」：岛上显示范围（原设置）+ 历史保留天数 + 历史记录范围。
4. **全量盘点还有三类可省的常驻开销**：会话扫描有 3–4 路各扫各的（[D218.2](/docs/tasks/0-archive/D/D218.2.md)）；Rust 侧十几条轮询没接省电、没按静止降频（[D218.3](/docs/tasks/0-archive/D/D218.3.md)）；前端收起后仍跑 30 秒一次的 12 路用量读取、2 秒一次的设备占用读取，收起后 2 分钟保活期里动画和定时器不停，插件宿主零插件时也有 250 毫秒的看门狗（[D218.4](/docs/tasks/0-archive/D/D218.4.md)）。

## 一、#2137：会话缓存上限导致反复重解析

### 链路

收起闲置时，岛页面每 3 秒（有会话在跑时 1 秒）调一次 `list_agent_sessions`，Rust 侧走 `host::local_and_remote` → `session_scan::scan`：

1. `session_files::recent_session_files_for` 列出 `~/.claude/projects`、WorkBuddy `projects`、Codex 最近两天目录下的 `.jsonl`。目录树用 `TreeWatch` 只盯新增、删除、改名，没变化时复用上次的列表，最多 10 秒（`FULL_RESCAN`）整树重列一次；按修改时间筛出时间窗内的文件。
2. 每个时间窗内的文件进 `SessionCache::summary`：长度和修改时间没变就用缓存；否则读尾部 256 KB（必要时 2 MB）和开头（找第一句话，最多 4 MB），逐行解析 JSON。
3. 按「在跑/等你优先、再按更新时间」排序，只留前 12 条（`MAX_SESSIONS`）。
4. `prune`：只有这 12 条会刷新 `last_seen_ms`；超过 10 分钟（`SESSION_CACHE_TTL_MS`）没刷新的删掉；再超过 128 条（`MAX_CACHED_SESSIONS`）的，按 `last_seen_ms` 从旧到新删到 128。

时间窗内文件数 N 超过 128 时，第 4 步每轮删掉 N−128 个，第 2 步下一轮又把它们当成没缓存过的整段重读，一直循环。N 不超过 128 时也有个小问题：不在前 12 条里的文件每 10 分钟过期一次，集中重解析一遍。

报告人的说法里，「时间窗只在解析前按修改时间筛，所以缩短窗口能少解析」是对的，但他没看到缓存这一层：窗口宽了并不是线性变贵，而是文件数过了 128 就突然变得很贵。

### 实测（合成数据）

`idle_probe.rs` 新加的 `probe_many_recent_session_files_cost`：临时目录里造 Claude Code 会话文件（每个约 300 KB，修改时间每个间隔 1 分钟，最新的在 1 分钟前），分别用 1 小时和 24 小时窗口连续扫 15 次，取中位数。winrel（Windows 11，debug 测试构建）：

| 近期文件数 | 1 小时窗（窗内约 59 个） | 24 小时窗（全部在窗内） |
|---|---|---|
| 64 | 6.2 ms | 6.5 ms |
| 120 | 10.9 ms | 20.4 ms |
| 200 | 10.6 ms | **458.8 ms** |
| 400 | 11.1 ms | **1676.7 ms** |

过了 128 就从十几毫秒跳到几百毫秒以上。D218.1 修后同一探针 400 个文件 24 小时窗 19.8–20.5 ms、200 个 10.9 ms（细节见 [idle-usage.md](idle-usage.md)「大会话库」）。收起闲置时每 3 秒一轮：200 个文件约占单核 15%，400 个约 56%。自己量：

```bash
pnpm heavy -- cargo test --manifest-path src/desktop/tauri/Cargo.toml -p fuyu-kernel --lib agent_status::idle_probe::probe_many_recent_session_files_cost -- --ignored --nocapture --test-threads=1
```

本机（Mac）`~/.claude/projects` 有 923 个会话文件、7.3 GB，但近 24 小时只有 15 个，所以碰不到；Codex 自动化、WorkBuddy 多项目、一天开几十上百个会话的用户才会碰到。

### 改法（D218.1）

- 缓存条目跟着「本轮扫到的文件」走：扫到就刷新 `last_seen_ms`，不只前 12 条；上限改成跟时间窗内文件数走（设个硬顶，例如 2000），条目里只放摘要和开头信息，不放读过的原文。动手前读 `fuyu-memory` skill 定上限。
- 更进一步：按修改时间倒序，只解析能进前 12 条的候选（最新的若干个，加上等你回复、注册表里还活着、运行标记里在跑的），其余只记长度和修改时间，用到时再解析。排序规则「在跑/等你优先」不能因此变。
- 验收：上面的探针 400 个文件、24 小时窗口中位数降到 20 ms 以内；岛上列表、排序、提醒、手机端列表不变；补单测「窗内 200 个文件连扫两轮，第二轮不重读」。

## 二、设置怎么拆

| 设置 | 归谁 | 选项 | 说明 |
|---|---|---|---|
| 岛上显示最近 N 小时 `agentSessionHours` | 内置 Agent 页（不变） | 1 / 2 / 6 / 24，默认 24 | key 和格式是对外契约，不改。文案改成「岛上显示最近…」，说明更早的看「会话历史」插件。后台提醒、手机端列表、托盘菜单、用量后台都用这一个窗口（托盘和用量后台现在写死 2 小时，D218.2 一起统一） |
| 历史保留天数 | 会话历史插件 | 关 / 3 / 7 / 30 / 90，默认 7 | 只影响插件自己的数据文件，不影响扫描 |
| 记录范围 | 会话历史插件 | 哪些代理、是否记远程主机的会话、是否记标题和第一句话 | 标题和第一句话可能有敏感内容，给开关；默认跟随 Agent 页的「隐藏的代理」 |

不拆出来的：**扫描窗口**（只能等于显示范围，见结论 2）；**提醒窗口**（等你批准的会话如果因为窗口短被扫丢，提醒就没了，跟随显示范围最稳）。

## 三、会话历史插件（B123）

- 位置：`plugins/v3/official/agent-history/`，照 `fuyu-official-plugin` skill 做。
- 数据来源：订阅 `agents.watch`，有变化时取 `agents.sessions`，把每个会话的 `provider`、`sessionId`、远程主机、标题、目录、第一次看到和最后更新时间、最后状态写进 `ctx.dataDir`（按天分文件的 JSONL，启动和跨天时按保留天数清理）。不用 `ctx.storage`：历史可能很大，也不该跨设备同步。
- 界面：按天分组的列表，可搜标题和目录、按代理筛；点开用 `agents.transcript.tail` 现读尾部，会话还开着时用 `agents.focus` 跳过去。
- 限制：只记浮屿开着时扫到过的会话；装插件之前的历史第一期不补。第二期再考虑加一个只读文件元数据、按天回填的宿主服务（`agents.history.backfill`），它不进高频扫描。
- 第一期不做手机端；以后经 `mobile-bridge` 暴露。

## 四、全量盘点：还能省的常驻开销

来源：agy（gemini-4-neon-high）对 `src/desktop/tauri/`、`src/desktop/ui/`、`packages/plugin-base/`、`plugins/v3/official/` 的只读审计，已排除前几轮修好的项。打「已核」的是 Claude 对照代码确认过的，其余动手前先核实。

### 会话扫描各扫各的（D218.2）

| 项 | 现状 | 改法 |
|---|---|---|
| 多路扫描 | 前端 `list_agent_sessions` 每 3 秒 / 1 秒；`fuyu-agent-notices` 在岛页面不喂数据时自扫；`agents-host-watch` 在插件订阅时自扫；`fuyu-agent-background`（用量后台）每 30 秒按**写死的 2 小时**扫一遍（已核：`quota/runner.rs:207`） | Rust 侧一个调度源扫描，变化时推事件，前端、提醒、插件、用量后台都读它；前端去掉轮询 |
| 窗口不一致 | 托盘菜单和用量后台用 2 小时，岛上用 1–24 小时，部分读取器（dsh、antigravity、codex_threads 等）窗口变宽时整份缓存作废 | 统一用岛上显示范围 |
| 一轮里重复读 | `agent-notifications/` 一次扫描读 3 遍 | 读一次往下传 |
| 整树重列 | `TreeListing` 每 10 秒整树重列（Mac 上每个文件一次 `lstat`）；`claude_desktop`、`cost/ledger`、`cursor`、`kimi_code`、`grok` 遍历时用 `fs::metadata` 而不是 `DirEntry::metadata()`（Windows 上前者每个文件一次独立系统调用） | 改用带路径的变化通知（Windows `ReadDirectoryChangesW`、Mac FSEvents 文件级事件）增量更新，溢出时才整树重列；遍历改用 `DirEntry::metadata()` |

**D218.5 结果（冷热分层，方案 A）**：`TreeListing` 两次整树重列之间只对修改时间在最近 10 分钟内的文件做 `fs::metadata`，更早的留到每 10 秒的整树重列。阈值取 10 分钟：正在跑的代理几乎每分钟都写会话文件，10 分钟没动的基本是已结束的会话；被恢复的老会话（`claude --resume` 往旧文件追加）最多晚 10 秒被看到。发布版实测（winrel，`probe_many_recent_session_files_cost`，每轮中位）：

| 场景 | 改前 | 改后 |
|---|---|---|
| 400 个文件 / 24 小时窗口 | 14.9 ms | 4.2 ms |
| 200 个文件 / 24 小时窗口 | 7.8 ms | 4.3 ms |
| 400 个文件 / 1 小时窗口 | 3.0 ms | 2.0 ms |

剩下的几毫秒是会话解析缓存命中路径，不再随文件数线性涨。方案 B（tree_watch 带路径的增量更新，要同时改 Windows 和 Mac）没做：A 之后每轮扫描只剩热文件的几次 stat，收益不够抵两个平台的风险。

### Rust 常驻轮询（D218.3）

| 项 | 现状 | 改法 |
|---|---|---|
| 笔记本亮度 | Windows 每 400 ms 一次 WMI 查询（已核：`system_levels/mod.rs` `BRIGHTNESS_POLL`） | 订阅 `WmiMonitorBrightnessEvent`；不支持时按省电模式放慢到 1–2 秒 |
| 插件宿主心跳 | 每个 Node 宿主每 2 秒一次 JSON-RPC ping（已核：`plugin-base/src/supervisor.rs` `ping_every`） | 2 秒内有别的 RPC 往来就免 ping；收起闲置时放宽到 10–30 秒 |
| 三条光标轮询 | `island-passthrough` 48 ms、`side-dock-hover` 36 ms（侧边翼全关后仍 120 ms 空转）、`desktop-widgets-watch` 52 ms | 鼠标静止超过 1 秒放慢；侧边翼全关时线程挂起 |
| 系统通知 | Windows `toast-notifications` 200 ms 空醒 + 每秒拉取；开了 QQ 时每秒新建两次 WinRT 读 QQ 通知设置 | 改按截止时间睡；QQ 设置缓存 60 秒；能用 `NotificationChanged` 就用事件 |
| 大写锁定 | 150 ms 轮询；大写锁定亮着时每 300 ms 重建 COM + UIA 查密码框 | 复用 UIA 实例或改焦点事件；省电时放慢 |
| 其他 | 局域网同步 150 ms 非阻塞 `accept`；没在放音乐时媒体仍 1.2 秒读一次峰值；微信提醒 50 ms 主循环；更新、待办、日历每分钟醒 | 逐项按审计报告处理，单项收益小，合在一个任务里做 |

### 前端与插件宿主（D218.4）

| 项 | 现状 | 改法 |
|---|---|---|
| 用量读取 | `useAgentUsages` 收起时仍每 30 秒并发 12 个命令（含遍历目录算费用），数据只在展开的 Agent 页用 | 门控到 Agent 页打开，或改读 Rust 用量后台推的结果 |
| 收起后保活期 | 收起后 120 秒（`KEEP_WARM_AFTER_CLOSE_MS`）展开层只是透明隐藏，波形 rAF、卡片动画、歌词和计时定时器都还在跑 | 收起时给展开层暂停动画，定时器统一接 `panelAwake` |
| 设备占用 | `get_device_use` 每 2 秒轮询（Windows 读 4 棵注册表子树） | Rust 侧监听注册表变化后推事件（D218.6 已做：`device-use-watch` 线程，没有订阅时不存在） |
| 兜底轮询 | `get_agent_status` 每 5 秒、`get_media_state` 每 30 秒，Rust 已经在推事件 | 拉长到 60 秒或去掉 |
| 悬停放大 | `useHoverGrow` 光标离岛很远时每次移动仍读样式、挂一帧 rAF | 远离且没在放大时直接返回 |
| 插件宿主 | 零插件时主宿主仍有 250 ms 看门狗（已核：`worker-pool.mjs` `DEFAULT_WORKER_HEARTBEAT_MS`，是否在没有 worker 时也启动待核）、2 秒状态序列化、5 秒广播、常开 V8 堆采样 | 有 worker、开发插件或设置页连着时才开 |
| 插件收起栏 | `externalSlotProps` 没把 `paused` 传给外部插件；世界时钟、行情、倒计时在 `showInBar: false` 时仍计时 | 透传 `paused`；不显示时停定时器 |

## 五、实测清单

本机测不到、要在真机补的（记在各任务里）：

1. winrel：造 400 个近 24 小时的 Claude Code 会话文件，岛收起、按 [idle-usage.md](idle-usage.md)「测法」采样整棵进程树 60 秒，D218.1 前后各一次。
2. 报告人的机器：请他在修复版上用 24 小时窗口复测（已在 #2137 请他帮忙，并请他统计各目录近 24 小时的文件数）。
3. D218.3、D218.4 合入后，winrel 60 Hz 和 120 Hz 两种显示输出下各复测一次收起闲置。
