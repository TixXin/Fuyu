---
status: active
task: E113.11
last_reviewed: 2026-12-13
---

# 后台逻辑搬出岛窗口：分步计划

> [GPUI 版方案](history/gpui-shell-plan.md)的阶段 1，分两条线：`E113.11`（后台搬出岛，[#2013](https://github.com/TixXin/fuyu/issues/2013)）和 `E123`（内核抽成共享包）。2026-12-13 按当时的源码盘点后拆成下面的子任务。

## 一页结论

1. **岛窗口现在身兼两职**：既画界面，又管着 30 多个功能的后台。关掉它，提醒、推送、设置存盘都会停。
2. **底层大多已经在 Rust。** 待办换日、跨设备同步、消息监听、AI 会话采集都不用重写。要搬的主要是「什么时候触发、该不该提醒、弹到哪里」。
3. **先搬后台，再让岛能关。** 搬完一个功能就能合入一个，用户看不出变化；最后才打开「关掉岛」的开关。
4. **每个功能只留一个触发的地方。** 新的后台上线，同一个提交里删掉页面里旧的触发，否则会提醒两次。
5. **新写的后台代码不碰 Tauri**，这样以后搬进共享包时不用再改一遍。

词语说明：**内核**指不管画面的那一层，现在是 Rust 主进程加插件宿主（跑插件后台的 Node 进程）。**岛窗口**指标识为 `main` 的网页窗口。

## 盘点：岛窗口里有什么

| 类别 | 现在在岛窗口里做的事 | 关掉岛会怎样 |
|---|---|---|
| 设置 | `settings.json` 只有岛在写（`useSettingsFileSync`）；跨设备同步来的设置也由岛合并 | 设置页改的东西不落盘、不同步 |
| 提醒队列 | `reminders/v1` 的排队、稍后提醒、声音，都在页面内存里 | 休息、待办、节假日、插件的提醒全部消失 |
| 计时 | 计时本身在插件宿主；到点响铃、休息提醒、番茄钟结算在岛里 | 到点没声音，休息提醒和番茄钟停住 |
| 待办 | 换日和重复任务的算法在 Rust；触发换日、三种提醒、自动导出在岛里 | 不换日，不提醒，不导出 |
| 日历 | 定时刷新、会议横幅、节假日前夜提醒、入会快捷键 | 会议不提醒，快捷键没反应 |
| AI 会话 | 判断新提醒、音效、手机推送、用量和重置提醒、防休眠、钩子自动安装 | 不响、不推送；**审批没人接，只能等到超时** |
| 消息 | QQ、微信、邮件等的监听在 Rust；要不要弹、弹哪条在岛里 | 收得到，但不提醒 |
| 杂务 | 自动检查更新、空闲时安装、插件名单和插件数据的备份镜像 | 不更新，备份停在旧的 |
| 入口 | 快捷键、托盘菜单、通知点击、本地 API 的一部分，都是给岛发事件 | 按了没反应，本地 API 超时 |
| 其他窗口 | 侧边翼和桌面组件由岛负责打开 | 重启后它们不出现 |

另外三个事实会影响做法：

- **侧边翼和桌面组件窗口也会挂待办、日历的同一份后台代码。** 搬走以后，这些窗口只读数据，不再各自触发。
- **审批已经有「交回终端」的通道**（`Decision::Terminal`），关岛时直接用它。
- **目前没有拦住「最后一个窗口销毁后程序退出」**，关岛前必须补。

只为画面服务的逻辑不搬：动画、收起条排版、悬停预览、展开收起、大写锁定提示、音量提示这类。岛关了，它们本来就不需要。

## 岛关着时的表现

| 情况 | 做法 |
|---|---|
| 提醒和消息 | 改发系统通知，声音照旧；「暂停提醒」和游戏勿扰照样管用 |
| AI 审批和提问 | 有已连接的手机或插件能处理，就继续等；没有就立刻交回终端，不卡住 AI |
| 打开某一页（快捷键、托盘、点通知） | 有独立窗口的（剪贴板、翻译、设置）直接开；只有岛上才有的，临时把岛建起来，收起后再关掉 |
| 音量、大写锁定、设备连接的提示 | 不显示，系统自己的音量提示恢复 |
| 托盘图标 | 岛关着时不允许隐藏，否则用户找不到入口 |

默认不变：开机仍然显示岛。

## 做法

```text
设置、时钟、系统事件 → 功能的后台（纯逻辑）→ 提醒出口 → 岛 / 系统通知 / 手机
                                  └→ 数据变化事件 → 各窗口只读显示
```

- **放 Rust 还是插件宿主**：数据在哪边就放哪边。计时、插件市场在宿主，其余放 Rust。
- **写法**：纯逻辑收「设置 + 当前时间 + 输入」，返回「要做的事」，不引用 Tauri。发事件走 `E113.11.1` 定的接口。
- **算法照搬现有 TypeScript**，原来的单元测试用例一起搬过去，保证行为一致。
- **页面隐藏时的现有表现不变**：对外契约（命令名、事件名、`fuyu-*` 存储键）照根 `AGENTS.md` 的规矩走。

### 底座怎么用（`E113.11.1` 已做）

代码在 `src/desktop/tauri/crates/fuyu-kernel/src/`（下表的文件都在这里）；外壳的 `src/desktop/tauri/src/kernel/` 只剩转发和 `shell.rs` 的接线，不在那里加字段。照这几条接：

| 要做的事 | 写法 |
|---|---|
| 读 `fuyu-settings` 里的一项 | 在 `background.rs` 的 `BackgroundSettings` 加字段和默认值，`background_defaults.json` 同步加；用 `kernel::settings().read::<BackgroundSettings>()` 读。有测试核对默认值和页面一致 |
| 读别的 `fuyu-*` 键 | 给它定义一个结构体，实现 `Stored`，把键加进 `settings.rs` 的 `KEPT`。只有 `KEPT` 里的键留在内存，也只有它们变了才通知 |
| 设置变了要做事 | `Kernel::on_settings` 登记，参数里有变了哪些键。内置插件在宿主里用 `ctx.rust.call("settings.background")` 读，听 `settings.changed` |
| 界面语言 | `kernel::locale()`，不另存一份 |
| 发事件 | `kernel::send(Target::…, 名字, 数据)`，纯逻辑收 `&dyn EventSink`，测试里用 `RecordedEvents` |

### 设置怎么存（`E113.11.2` 已做）

| 要做的事 | 写法 |
|---|---|
| 页面改设置 | 照旧写 `localStorage`，`lib/settings-backup/` 会把改动交给内核；不要自己写 `settings.json` |
| 加一个要保存的 `fuyu-*` 键 | 加进 `BACKUP_KEYS` 和 `sync/settings_whitelist.json`（有测试核对两边一致） |
| Rust 里知道设置变了 | 用上面的 `Kernel::on_settings`，页面改的和同步来的都会通知 |

### 提醒出口怎么用（`E113.11.3` 已做）

| 要做的事 | 写法 |
|---|---|
| Rust 里发提醒 | `kernel::outlet::push(Reminder { … })`；一个来源的提醒整批换用 `replace_source`。岛在不在、暂停、全屏、游戏勿扰都不用自己判断 |
| 内置插件在宿主里发提醒 | 照旧用 `reminders/v1` 的 `push` |
| 插件经 `messages/v1` 发的提醒 | 不用改写法。`messages` 的宿主部分（`features/messages/host/delivery.mjs`）先问岛；岛不在、刚关或还没就绪时调宿主方法 `messages.notify`，内核按同一个出口的规则决定：岛开着就回「交给岛」（宿主等页面就绪再交，最多 12 秒），暂停或游戏勿扰时不发，其余发一条系统通知。这种提醒不进队列：岛重新打开时不收回、不重发 |
| 岛关着时第三方插件的提醒长什么样 | 标题前加插件名；锁屏时不带按钮，系统设了锁屏不显示内容时只写插件名和「有一条新提醒」；点正文打开它的岛页面，没有页面就打开岛；点按钮发 `messages/v1` 的 `action` 事件。`layout: "inline"` 又不带按钮的是一闪而过的短提示，只在岛上显示，岛关着时不发系统通知、`shown` 回 `false`（2026-12-13 定；按提醒自己的字段判断，不看是哪个插件） |
| 岛上已经有专门的提示条（计时到点、番茄钟） | 提醒的 `source` 以 `@` 开头：岛开着时不重复显示，岛关着时变成系统通知 |
| 放提示音 | 宿主里 `ctx.rust.call("sounds.play", { name })`，Rust 里 `platform::sound::play`。暂停提醒时 `sounds.play` 不响 |
| 用户点了完成、稍后、跳过 | 现在由岛页面按提醒的 `id` 执行（事件 `island-reminder-action`）。把触发搬进内核的任务（`.4`–`.6`）同时在 `shell.rs` 的 `act` 里接上自己的处理，岛关着时「完成」才会真的勾掉待办 |

一个插件 10 秒内用 `messages/v1` 和 `reminders/v1` 发了同样的话（闹钟就是这样），岛关着时后一条静音顶掉前一条，只留带「5 分钟后再提醒」的那条。

macOS 还没授权通知时，第一条会弹出授权框；15 秒内没人答，这条先回「没显示」并留着，10 分钟内点了允许就补发（最多留 8 条），点了不允许就丢掉（`fuyu-platform` 的 `waiting_notices.rs`）。

#### 官方插件在岛关着时的提醒

| 插件 | 走哪条 | 岛关着时 |
|---|---|---|
| 番茄钟、倒计时、健康提醒、天气、GitHub、待办摘要 | `messages/v1` | 系统通知 |
| 外部存储、手机连接的配对请求 | `messages/v1`，带按钮 | 系统通知，按钮照样能按；锁屏时不带按钮 |
| 换歌提示、窗口吸附、书签 | `messages/v1`，`layout: "inline"`，不带按钮 | 不显示，短提示只在岛上显示 |
| 闹钟 | 先 `messages/v1` 再 `reminders/v1` | 合成一条，可以稍后提醒；铃声由岛窗口播，岛关着时只有系统通知自己的提示音 |
| 下班倒计时的气泡 | 岛上插槽 `island.overlay/v1` | 不显示，本来就只画在岛上 |
| 其余官方插件 | 不发提醒 | — |

待办现在会同时发岛上提醒和系统通知（`todo_notify`）；`E113.11.5` 搬的时候，岛关着只能留一条。

### AI 会话的提醒和审批怎么走（`E113.11.7` 已做）

| 要做的事 | 写法 |
|---|---|
| 会话的新情况要提醒 | 判断都在 `agent_status/notices/`：`watch.rs` 收「会话列表 + 设置 + 看过没有」，返回要弹的卡片、系统通知、声音和推送。岛开着发 `agent-alerts` 给页面弹卡片，岛关着用来源 `@agents` 的提醒出系统通知 |
| 会话列表从哪来 | 岛页面在读时直接用它读到的那份（`notices::feed`），页面 5 秒没读才自己扫，不会扫两遍 |
| 看过的会话 | `attention.rs` 说了算，页面点开会话时报给它 |
| 岛关着时的审批和提问 | `agent_approval/audience.rs` 判断有没有人能处理，没有就交回终端。`E113.11.13` 关岛时不用另做处理：只要窗口真的销毁，排队的请求在 250 毫秒内交回，岛上登记的审批快捷键也会撤掉 |

岛上标题行的「插播」（`useAgentInterjection`）和全屏时的系统通知（`useFullscreenAgentAlerts`）只在岛开着时有意义，留在页面。

### 统一入口怎么用（`E113.11.11` 已做）

| 要做的事 | 写法 |
|---|---|
| 快捷键、托盘、通知点击要在岛上打开页面或执行操作 | Rust 里 `island::entry::open(app, Reveal::…, 事件名, 数据)`，页面里用 `listenIslandEntry` 监听。页面没就绪时操作排队，不会丢 |
| 给岛看的数据变化和提示 | `island::entry::tell`。岛不在就丢掉，页面启动时要能自己读到现状；新用的文件写进 `scripts/check/island-event-allowlist.json` 并说明原因 |
| 打开设置某一页 | `settings_window::open_section(app, 页名)`，不经岛；插件宿主里的 `ctx.settings.open()` 经宿主方法 `settings.openPlugin` 走同一个入口 |
| 别的窗口里用户点了「在岛上看」 | 页面里 `openIslandEntry(事件名, 数据)`（`lib/island-entry/api.ts`，命令 `open_island_entry`），事件和来源窗口先登记进 `entry.rs` 的 `OPENABLE`；岛上用 `listenIslandEntry` 监听 |
| 插件打开自己的岛页面 | 插件宿主（`packages/plugin-base/src/app/island.mjs`）：岛连着就经 `island.request` 直接说；没连着就调宿主方法 `island.pluginRequest`（`island/plugin_requests.rs`），它用 `entry::open` 把同一份请求以事件 `island-plugin-request` 交给岛，岛页面连上宿主、等到这个插件的页面注册好再切过去，结果照旧走 `island.result` 回给插件。每个插件一分钟最多让关着的岛出来 3 次 |
| 能直接做的事 | 直接做：插件命令发给插件宿主，本地 API 读写 Rust 里的数据 |
| 要靠岛页面回答的请求 | 先确认 `island::entry::is_open`，没有岛就直接回「岛没开」，不等超时 |

`E113.11.13` 只需要改 `entry::ensure`（没有岛时建一个）和在关掉岛窗口时保证 `page_gone` 被调到。页面里直接 `emitTo("main", …)` 的只剩岛不在就该丢的几处：用量条和岛镜像（问岛当前的画面）、安装后的聚光、打开开关时的大写锁定演示。

### 伴随窗口怎么开（`E113.11.12` 已做）

侧边翼、桌面组件画布、任务栏歌词条由 `src/desktop/tauri/src/companion_windows/` 开关：`plan.rs` 是纯逻辑（收设置原文、岛停靠的那条边、是否游戏勿扰、歌词条开关，返回要做的几步），`mod.rs` 执行。要重新核对时调 `companion_windows::refresh()`；现在的时机是启动、设置变化、内置插件开关、岛贴边变化、全屏和前台程序变化、岛窗口销毁。`E113.11.13` 重建岛之后也要调一次（贴边状态没变时 `island/edge.rs` 不会发）。

歌词条窗口自己取播放状态和歌词，窗口不在就没有人抓歌词。桌面组件里的「打开岛上页面」和歌词条的「打开」仍发给岛，岛关着时没有反应，由 `E113.11.11` 的统一入口接手。

功能开关（待办、日历等开没开）不在 `BackgroundSettings` 里，以插件开关为准。岛窗口的后台插槽有名单 `scripts/check/island-runner-allowlist.json`，搬走一个就删一条，新增会报错。

### `fuyu-kernel` 与命令表（`E123.3`）

`E123.2` 已抽出 `crates/fuyu-base` 和 `crates/fuyu-platform`。`E123.3` 在此之上建立 `src/desktop/tauri/crates/fuyu-kernel/`，把「名字 + JSON 进 + JSON 出」的命令表模式跑通，并用待办完整打样。

#### 包边界

- **位置与安全**：`src/desktop/tauri/crates/fuyu-kernel/`，与主包同在 `src/desktop/tauri/Cargo.toml` 工作区；顶层加 `#![forbid(unsafe_code)]`（`unsafe` 只留在 `fuyu-platform` 和 `sherpa-runtime`）。
- **依赖方向**：严格禁止直接或传递依赖 `tauri*`、`wry`、`tao`，由 `tests/unit/settings/feature-boundaries.test.mjs` 解析 `Cargo.toml` 与 `Cargo.lock` 传递闭包守住。本阶段只依赖 `fuyu-base` 和纯 Rust crate（`chrono`、`getrandom`、`serde`、`serde_json`、`sha2`），`fuyu-base` / `fuyu-platform` 不得反向依赖 `fuyu-kernel`；`E123.4` 搬入需要系统能力的模块时再按需依赖 `fuyu-platform`。
- **类型导出**：可选 feature `ts-rs` 只在主包 `[dev-dependencies]` 启用，让搬入内核的类型（如 `HolidayMark`）在主包测试和 `pnpm gen:rust-types` 里继续实现 `ts_rs::TS`，不进正式构建产物。

#### 命令表长什么样

代码在 `fuyu_kernel::commands`：

- **统一签名**：`Fn(Value, &CommandContext) -> Result<Value, CommandError> + Send + Sync`。
- **显式注册**：由 `CommandTable` 实例按名字登记（`register` / `register_typed`），重复名字报错。不依赖跨 crate 的链接期 `inventory` 自动收集，避免独立二进制或测试漏登记，也让单元测试能并行建多个隔离实例。
- **上下文与错误**：
  - `CommandContext { caller: Option<String> }`：带调用方窗口标识，供变更广播跳过回声（无头调用和 GPUI 按需传 `None` 或视图标识）。
  - `CommandError { code, message, status }`：统一错误码（`bad-params` / `not-found` / `unavailable` / `failed`）与 HTTP 状态码（`400` / `404` / `503` / `500`），`Display` 直接返回给用户的原文；支持从 `fuyu_base::user_error::UserError` 转换。
- **两类命令同一张表**：
  - 窗口命令保留既有命令名与参数/返回结构（待办 6 条：`migrate_todos`、`get_todos_state`、`apply_todos_change`、`rollover_todos_day`、`set_todo_holiday_marks`、`get_todo_shortcut_problem`），主包 `#[tauri::command]` 只留一行转发，未来 GPUI 的网页桥直接拦截 `invoke` 调同一张表、前端零改动。
  - 领域 / 插件 / 本地 API 命令沿用点分命名（待办 10 条：`todos.list`、`todos.get`、`todos.days`、`todos.add`、`todos.update`、`todos.remove`、`note.get` / `todos.note`、`note.set` / `todos.setNote`、`todos.creditFocus`、`todos.setHolidayMarks`）。
- **`#[host_service]` 保持薄壳**：宏登记与 `pnpm gen:rust-types` 扫描留在主包 `src/desktop/tauri/src/`，每个 `#[host_service]` 只转调 `fuyu-kernel`。

#### 事件、设置、提醒与宿主能力怎么注入

通过 `fuyu_kernel::runtime::KernelEnv` 一次性注入，Tauri 壳、GPUI 壳、无头测试各提供自己的实现：

| 依赖 | 内核接口 | Tauri 壳怎么接 | 无头测试 / 未来 GPUI |
|---|---|---|---|
| 事件推送 | `events::EventSink` + `Target`（`Window`、`Everywhere`、`PluginHost`、`Group { name, exclude }`） | `kernel::shell::AppEvents` 把 `Group { name: "todos", exclude }` 转给原有 `emit_filter`（只发岛、侧边翼、桌面组件并排除调用者） | `events::RecordedEvents` 直接收集事件；GPUI 按 `Target` 分发给页面模型 |
| 设置与语言 | `settings::SettingsReader` + `settings::SettingsHub`（`text(key)`、`read::<T>()`、`locale()`、`on_settings`、`on_locale`） | `todos::service::init` 直连 `fuyu_kernel::settings::global_reader()` 与 `settings::try_global()`，零双份快照 | `KernelEnv::headless_with_foundation` 内置隔离 `SettingsHub`，或单测用 `settings::MemorySettings` |
| 提醒出口 | `reminders::ReminderSink` + `outlet::OutletRunner`（实现 `ReminderSink`，按 `outlet::Desk` 分流岛横幅与系统通知） | 直连 `fuyu_kernel::outlet::global()`，`kernel::shell::Desktop` 实现 `outlet::Desk` | `KernelEnv::headless_with_foundation` 内置隔离 `OutletRunner`（可接假 `Desk`），或单测用 `reminders::RecordedReminders` |
| 内置插件开关 | `builtins::BuiltinRegistry`（`list`、`is_enabled`、`config`、`switch`、`configure`、`register` 后台启停、`plugins.yml` 保格式读写） | 直连 `fuyu_kernel::builtins::global()`，`plugin_kernel::builtins::init` 绑定 `plugins.yml` 路径与变更广播 | 每个 `KernelEnv` 默认带独立 `BuiltinRegistry`，可绑定临时目录 `plugins.yml` |
| 宿主钩子 | `runtime::KernelHooks`（`is_feature_enabled`、`notify_sync_change`、`notify_synced_settings`、`play_completion_sound`、`shortcut_problem`，均有默认无害实现） | 分别接 `builtins::is_enabled`、`sync::notify_local_change`、`settings_file::tell_a_window`、`platform::sound::play`、`todos::shortcut::problem` | 默认全启用、空回调，不触发音频、窗口唤醒或全局快捷键 |

#### `E123.4.1` 底座怎么用（供其余批次接命令表）

`E123.4.1` 已把设置文件核心、设置快照与后台设置、提醒出口与暂停、内置插件开关表及底座命令收进 `fuyu-kernel`，去掉了待办打样阶段在 `src/desktop/tauri/src/todos/service.rs` 里的 `ShellSettings` / `ShellReminders` 临时适配器。其余批次接第 3 步（`KernelEnv` + `CommandTable`）时直接复用：

- **读设置、后台偏好与界面语言**：优先从注入的 `env.settings`（`Arc<dyn SettingsReader>`）调 `text(key)`、`read::<BackgroundSettings>()`（或自定义 `DeserializeOwned + Default` 类型）、`locale()`；需要监听设置或语言变化时，从 `env.settings_hub`（`Option<Arc<SettingsHub>>`）调 `on_settings` / `on_locale`。仍在过渡期的模块也可调 `fuyu_kernel::settings::global_reader()` / `fuyu_kernel::settings::try_global()`。
- **读写 `settings.json` 与宿主镜像键**：`fuyu_kernel::settings_file` 持有跨命令统一写锁、字段级三方合并、内置插件开关镜像以及 `c077faa7e` 损坏保护（`settings.json` 缺失或损坏时拒绝 `complete = false` 的局部写入与 `settings.writeKey`，只在页面提交 `complete = true` 完整恢复快照时先把坏文件备份为 `settings.json.damaged` 并留存 `original-settings/`）。`FoundationService`（`kernel.foundation()`）已在 `CommandTable` 登记 `read_settings_file`、`keep_original_settings`、`save_settings_changes`、`settings.readKey`、`settings.writeKey`、`settings.background`。
- **发提醒与接提醒出口**：模块只管调 `env.reminders.push(reminder)`、`env.reminders.replace_source(source, reminders)` 与 `env.reminders.paused()`。主循环在 `fuyu_kernel::outlet::OutletRunner`（命令表已登记 `push_island_reminder`、`set_notice_pause`、`get_island_reminders`、`act_on_island_reminder`），窗口在不在、全屏与系统通知展示由外壳实现 `fuyu_kernel::outlet::Desk` 注入。
- **查内置插件开关、读配置与挂后台任务**：从 `env.builtins`（`Arc<BuiltinRegistry>`，壳层全局实例为 `fuyu_kernel::builtins::global()`）调 `is_enabled(id)`、`config(id)`、`register(plugin_id, bg_name, Arc<dyn Background>)`。命令表已登记 `get_builtin_plugins`、`set_builtin_plugin_enabled`、`set_builtin_plugin_config`，改开关会自动同步镜像回 `settings.json`。
- **无头集成测试写法**：用 `let env = KernelEnv::headless_with_foundation(events);` 加 `let kernel = Kernel::headless(temp_dir, env)?;` 即可在零 Tauri 环境下联调设置、插件开关、提醒出口与各业务命令（示例见 `src/desktop/tauri/crates/fuyu-kernel/tests/headless_foundation.rs`）。

#### 待办打样：搬哪些、留哪些

| 归属 | 文件 | 说明 |
|---|---|---|
| 迁入 `fuyu-kernel`（底座） | `sync/{clock, record, device}`、`locale`、`events`、`reminders` | 同步 HLC 时钟/墓碑/设备标识、语言枚举、事件目标与接收器、提醒队列；主包旧路径用 `pub(crate) use` 保持兼容，共享同一份时钟/设备状态 |
| 迁入 `fuyu-kernel`（待办纯逻辑） | `todos/{model, store, migration, history, merge, stamps, rollover, recurrence, calls, focus, markdown, prefs, reminder_state, reminders}` | 全部数据模型、原子持久化、迁移、归档、冲突合并、同步戳、换日、重复、CRUD、专注、Markdown 导出、偏好解析与提醒计算；旧路径 `pub use` 保持原测试和调用方零改动 |
| 迁入 `fuyu-kernel`（待办运行态与命令） | `todos/{service, worker, commands}` | 独立可实例化的 `TodoService`（不再依赖 `tauri::AppHandle` 或全局单壳）、后台定时换日/提醒循环 `TodoWorker`、命令表登记 `register_commands` |
| 留在 Tauri 壳 `src/desktop/tauri/src/todos/` | `mod.rs`、`host.rs`、`shortcut.rs`、`hotkey.rs`、`hotkey_macos.rs` | `mod.rs` 负责路径解析、构造 `KernelEnv`、启动默认实例和 6 个一行转发的 `#[tauri::command]`；`host.rs` 留 `#[host_service]` 薄包装；全局快捷键依赖窗口入口与快捷键录制，暂留壳层 |

**跨包的测试条件**：`cfg(test)` 只在测 `fuyu-kernel` 自己时成立，跑主包测试时不成立。内核里「测试时换一种行为」的判断写成 `any(test, feature = "test-support")`，这个 feature 只由主包的 `[dev-dependencies]` 打开；只给主包测试用的函数写成 `#[doc(hidden)] pub`。

#### 搬其余模块的步骤与清单（据此拆 `E123.4`）

每批单独合入，保证每一步之后 Tauri 版照常构建与发布，按固定四步走：

1. **清依赖、补接口**：列出目标模块对 `crate::` 和 `tauri` 的全部引用，把跨壳层依赖收进 `KernelEnv` / `KernelHooks`（不让壳层类型反向进入 `fuyu-kernel`）。
2. **纯搬迁提交（`refactor(tauri)`）**：先把不含 Tauri 的模型、存储、算法搬进 `crates/fuyu-kernel`，旧路径用 `pub use` / `pub(crate) use` 重导出，保证行为不变、原测试全过。
3. **改写与接命令表提交（`feat(kernel)`）**：把 `service` / `worker` 改接 `KernelEnv` 并登记进 `CommandTable`，主包 `#[tauri::command]` 改为一行转发，`#[host_service]` 留薄转发；补不含 Tauri 的集成测试。
4. **守卫与文档**：确认 `feature-boundaries.test.mjs` 守住非 Tauri 边界，同步更新 `src-tauri-map.md`、`overview.md`，跑 `pnpm test:changed` 后提交。

按依赖与纠缠度建议将 `E123.4` 拆成 6 批，同时明确不搬进内核的壳层模块：

| 建议子任务 | 搬入模块 | 前置 / 注意事项 |
|---|---|---|
| `E123.4.1` 内核底座收口 | `settings_file` 核心、`kernel/{settings, background, notice_pause, outlet, ui_language}`、插件启停状态表 | 让 `fuyu-kernel` 自己持有设置和提醒出口主循环，去掉待办打样阶段的 Tauri 设置适配器 |
| `E123.4.2` 独立数据与工具模块 | `claude_usage`、`lyrics`、`calendar`、`reset_feed`、`custom_fonts`、`theme_market`、`integration_health`、`uninstall_cleanup`、`platform_support`、`startup_trace`、`device_use`、`ocr_language`、`dev_lane`、`rename_migration`、`profile`、`pets` | 多为纯数据或网络/文件任务，零或极少窗口依赖，可拆成若干小提交并行 |
| `E123.4.3` AI 会话与审批 | `agent_status`、`agent_approval`、`cc_connect`、`phone_push`、`ssh_tunnel`、`mcp_client` | `agent_status` 与 `agent_approval` 互相引用，同批搬；打开页面/通知动作走壳层钩子 |
| `E123.4.4` 同步、邮件与消息 | `sync`（引擎、文件夹/WebDAV/LAN、加密与各类适配器）、`mail`、`messages_plugin`、`wechat_reminders`、`qq_notifications`、`im_sources`、`app_notices`、`messenger_activation`、`notification_diagnostics`、`toast_notifications` | 跨设备同步保持前后版本数据格式兼容，原有双设备测试随搬；消息弹窗动作走钩子 |
| `E123.4.5` 系统能力、媒体与插件内核 | `media_control`、`system_levels`、`system_widgets`、`device_events`、`bluetooth_access`、`caps_lock`、`wallpaper`、`recording`、`shell_integration`、`shortcut_capture`、`coexist`、`timer`、`voice_input`、`computer_control`、`local_api`、`plugin_kernel`、`system`（更新器除外） | 本批起 `fuyu-kernel` 按需依赖 `fuyu-platform`（仍零 Tauri）；`local_api` 改为直接分发 `CommandTable` |
| `E123.4.6` 半拆模块（数据/服务进内核，弹窗留壳） | `clipboard_history`、`translation`、`screenshot`、`file_shelf` | 存储、索引、翻译请求、抓屏与拼接进 `fuyu-kernel`；选区/预览/弹窗窗口留各自外壳 |

**留在外壳、不搬进 `fuyu-kernel` 的模块**（与窗口、托盘、WebView 或 Tauri 打包强绑定）：`main.rs`、`lib.rs`、`island/`、`settings_window/`、`onboarding_window/`、`tray.rs`、`tray_menu/`、`tray_mark.rs`、`tray_visibility.rs`、`side_dock/`、`desktop_widgets/`、`companion_windows/`、`taskbar_host/`、`taskbar_lyrics/`、`plugin_try_window/`、`app_identity/`、`emit_diagnostics.rs`、`webview_*`、`system/updater`（Tauri 更新器），`kernel/shell.rs`（`AppEvents` 调 `AppHandle::emit*`、`Desktop` 查 Tauri `main` 窗口/前台全屏并弹系统通知按钮、`toast_clicked` 与依赖 `&AppHandle` 的跨模块提醒动作分发），`settings_file.rs` 薄壳（`#[tauri::command]`、`#[host_service]` 宏登记与唤醒挂起 WebView 推送 `settings-sync-applied` 的 `tell_a_window`），`plugin_kernel/{v2_builtins.rs, v2_migration.rs}`（旧版 v2 一次性迁移）与 `plugin_kernel/builtins.rs` 薄壳，以及 `win32/`、`macos/` 中直接引用 Tauri/WebView2/NSPanel 的壳层封装。

**留壳原因补充清单（逐模块核对，不含已在搬迁中的六块）**：

| 模块 | 留壳具体原因 |
|---|---|
| `app_identity/` | 主线程系统界面接口与窗口菜单：构建 macOS 菜单栏、在主线程更新 Dock 名称/图标，并管双击 `Cmd+Q` 退出确认 |
| `companion_windows/` | 窗口编排：随设置与全屏状态统一调度侧边翼、桌面小组件与任务栏歌词等伴随窗口的显隐 |
| `desktop_forms.rs` | 窗口与托盘联动：读写 `desktop-forms.json`，控制主岛窗口开关生命周期及关闭主岛时的托盘图标防失联 |
| `dev_lane.rs` | 窗口、WebView 与打包通道隔离：隔离开发通道 WebView 存储目录，调 `island::refit` 避让已安装正式版主岛，并在启动前拷贝正式版种子数据与凭据 |
| `rename_migration/` | 打包安装迁移：目录迁移纯逻辑已进内核，外壳保留旧版 `FocuSD`/`fly-island` 进程终止、静默卸载器调用及跨模块凭据/自启/钩子重装编排 |
| `coexist/` | 窗口热键礼让与双实例协调：纯状态机已进内核，外壳保留开发版/正式版命名互斥体抢占轮询、刷新 11 处窗口与全局热键及 Tauri 命令包装 |
| `app_notices/` | 主线程系统界面接口与外部应用激活：状态机已进内核，外壳保留 Windows Toast 订阅桥接、UWP 应用图标读取、外部应用启动与 Tauri 命令包装 |
| `device_use/` | 系统接口采集与 Tauri 命令包装：外壳按平台读取 Windows `ConsentStore` 注册表与 macOS CoreMediaIO/CoreAudio 摄像头/麦克风占用并经命令表转发 |
| `messenger_activation.rs` | 外部窗口系统接口辅助：通过 Win32 `HWND` 检查外部 IM 窗口是否可交互并置顶激活，供 `im_sources` 与 `qq_notifications` 共用 |
| `toast_notifications/` | 主线程系统界面接口与通知订阅桥接：`access.rs` 的 WinRT `RequestAccessAsync` 需主线程调用，`poller.rs` 与 `ToastHub` 运行在后台 MTA 线程，暂随 `im_sources`/`qq_notifications` 留壳 |
| `tray_menu/` | 托盘与 WebView 窗口：除自定义托盘菜单 WebView 窗口管理与动作执行外，当前与托盘窗口耦合的卡片 View IR 清洗与注册表（`card_view.rs`、`cards.rs`）一并暂留外壳 |
| `sync/`（剩余外壳部分） | `engine.rs`（`SyncPlatform` 的外壳实现：把已打开的 `TodoService`、`HistoryCore`、`LinkStore` 和 `SystemVault` 递给内核的各个分类，库没打开时这一轮跳过，不当成空数据）、`categories/settings.rs`（`store_from_sync` 写完 `settings.json` 后要从岛、设置、翻译、首次引导四个窗口里挑一个开着的发 `settings-sync-applied`，还要切插件开关）、`crypto/keychain.rs` 与 `webdav/secret.rs`（系统钥匙串、剪贴板、下载目录）、`lan/`（收到剪贴板后写系统剪贴板）和 Tauri 命令 |
| `screenshot/`、`translation/`（半拆余项） | 窗口、全局热键与平台接口耦合：除选区/贴图/翻译独立窗口与全局热键外，`screenshot` 的 `hdr`/`ocr_layout`/`qr`/`kept` 与 `translation/selection.rs` 因依赖壳层平台抓屏、OCR 或划词接口暂留外壳 |
| `fs_write.rs`、`integration_health/`、`platform.rs` | 搬迁兼容纯转发门面：分别重导出 `fuyu_base::fs_write`、`fuyu_kernel::integration_health` 与 `fuyu_platform::platform` 加壳层 4 个平台子模块，零业务逻辑 |
| `win32/` 下 10 个无 Tauri 文件（`desktop_ax`、`desktop_duplication`、`display_config`、`graphics_capture`、`input`、`managed_windows`、`ocr`、`ocr_worker`、`video_writer`、`win_key_hook`） | 是系统接口实现，因引用内核类型暂留外壳，以后下沉到 `fuyu-platform`（`desktop_layer`、`window_frame`、`webview_shared_buffer` 属窗口/WebView 留壳） |
| `macos/` 下 5 个无 Tauri 文件（`desktop_ax`、`dock_badges`、`input`、`managed_windows`、`screen_capture`） | 是系统接口实现，因引用内核类型暂留外壳，以后下沉到 `fuyu-platform`（`island_panel`、`island_glass`、`notch`、`quick_look`、`share`、`tray_panel`、`webview_frame_rate` 等属窗口/WebView/主线程系统界面接口留壳） |

**`home_dir` 留在外壳的部分（`E123.4`）**：迁移、换目录、崩溃日志、前端错误日志和脱敏诊断都在 `fuyu_kernel::home_dir`。外壳留 `home_dir.rs` 的 `init`（便携版要先看商店打包身份，家目录被别的电脑占用时弹原生提示框并退出进程）和 `home_dir/commands.rs`（五条 Tauri 命令：`AppHandle` 取目录、`tauri::webview_version()`、系统剪贴板、窗口 label）；`CommandTable` 只登记 `get_data_home`，`set_data_home` 要 Tauri 的应用数据目录来写指针文件，不登记。

**消息线留在外壳的部分（`E123.4`）**：`wechat_reminders/` 整个留外壳——Windows 下靠 `HWND` 和 UI Automation（`win32::uia_list`）读微信窗口、会话列表和任务栏按钮，Mac 下靠辅助功能和 Dock 角标，没有窗口就没有数据来源。`qq_notifications/` 只搬了通知快照类型、历史缓冲、自动清除状态、通知转换、诊断 toast 过滤和 7 条单测（`fuyu_kernel::qq_notifications`）；`UserNotificationListener` 监听、QQ 窗口激活（`launcher.rs`）、注册修复脚本和 Tauri 命令留外壳。`im_sources/` 只搬了八个来源的规格表和状态机（`fuyu_kernel::im_sources`，含 8 条单测）；服务本体（读岛窗口可见性、`coexist`、向设置窗口和岛发事件、Windows 的 Shell 订阅、Mac 的 Dock 角标）和命令留外壳。`messages_plugin` 搬了引擎、验证码提取和 HTML 清洗（`fuyu_kernel::messages`）；`background.rs` 依赖 `plugin_kernel`、`mail`、`wechat_reminders`、`im_sources` 和设置窗口的动作分发，待上面几块接上 `KernelEnv` 后再搬。`mail/` 依赖 `system::proxy` 的原始 TCP 代理连接、`keyring` 钥匙串和 `dev_lane`，还要给内核加 imap、lettre、mailparse 依赖，尚未搬。

**剪贴板怎么拆（`E123.4`）**：数据都在 `fuyu_kernel::clipboard_history`，`HistoryCore` 管历史，`LinkStore` 管书签，都从 `KernelEnv` 发事件、从 `KernelHooks::notify_sync_change` 通知同步。改这里要守住四条：

- **一个库只能有一个写入方**：`clipboard-history.db` 的写入按内存里的上一份算差异，同一目录建第二个 `HistoryCore` 会用旧列表盖掉新列表。所以 24 条命令用 `clipboard_history::commands::register(table, history, links, downloads)` 单独登记，传进已有的那个实例，不放进 `Kernel::new`。
- **入库顺序**：认出密钥 → 打码或跳过 → 入库 → 交给写盘线程 → 发 `clipboard.captured`、`clipboard-history-changed`、`clipboard.changed` → 外壳才把文字推给别的设备（密钥、应用标了私密的、别的设备来的都不推）。「跳过」时原文不进库、事件和日志；「打码」时预览、事件和同步里没有原文，但库里仍存原文，因为之后还要能粘贴。
- **锁**：`last_edit` → `state` → 写盘线程的 `worker` → `queue`，`sink` 单独拿；同步时钟和暂停状态是在 `state` 里拿的末端锁。发事件和通知同步之前要放掉全部锁。取 `state` 会先载入磁盘上的历史，没载入时不会有写入。
- **落盘**：防抖 200 毫秒，连续改动最多拖到 5 倍；监听停下时外壳调 `flush`，退出时调 `shutdown`，升级备份前调 `checkpoint`。写失败留在 `last_error`，下一次 `flush` 报出来，下一次改动连同上次没写进去的一起写。

留在外壳的：读写系统剪贴板、监听与轮询、粘贴和目标窗口、快捷键、弹窗与预览窗口、复制后的卡片、识字（依赖截图的排版）、图片协议、拖出、`#[host_service]`、局域网推送的触发。没进命令表的命令都要用到上面这些：改设置（要跟着切插件开关、预热窗口、换快捷键）、复制和粘贴、`add_clipboard_history_text`（要弹卡片）、暂停记录、图片编辑（原始请求体和识字）、链接预览。

**本机接口怎么搬（`E123.4`）**：HTTP 服务、鉴权、路由、限频、活动、提问、插件工具都在 `fuyu_kernel::local_api`，外壳经 `LocalApiHost` 给它四样东西：岛开没开和往岛发请求、命令表所在的 `Kernel`、剪贴板历史和写系统剪贴板、跑着的插件宿主。改这里要守住三条：

- **路由是唯一的入口**：只有 `routes.rs` 写死的路径能变成方法名，`bridge.rs` 的 `TABLE_COMMANDS` 再列一遍能走 `CommandTable` 的 8 条待办和笔记命令。表里不少命令在 `caller` 为空时不查窗口（例如 `set_plugin_system_grant`），HTTP 请求的 `caller` 就是空的，所以不能按名字把请求直接转给表。`crates/fuyu-kernel/tests/headless_local_api.rs` 拿表里的每个名字去请求，要求和不存在的路径一样回 404。
- **错误文字**：表里的待办命令出错时带 `todos.add: ` 这样的前缀，给 HTTP 的要去掉；`unavailable` 表示待办还在岛页面手里，转给岛。
- **令牌**：只进 `local-api.json` 和系统剪贴板（`token_to_copy`，由外壳写），不进事件、命令返回值和日志。

留在外壳的：`host.rs`（查岛窗口、唤醒 WebView 并发事件、写系统剪贴板）、`settings.rs` 的 `copy_local_api_token`（系统剪贴板的「不进历史」标记）、Tauri 命令薄壳，以及只在开发版编译的 `lab.rs`、`dev_island.rs`（改岛窗口、刘海、假媒体）。

**`E123.4.5`（`media_control`、`computer_control`、`system` 非更新器、`plugin_kernel` 非 `builtins*`）留壳明细与原因**：
- `media_control/` 留壳：`mod.rs` 负责从 `AppHandle` 取 `fuyu_home` 与 macOS 打包 `resource_dir` 注入内核、桥接 `ShellEvents`（含开发版 `dev_override::emit_change`）及 15 个 `#[tauri::command]` 异步薄转发，`host.rs` 保留 6 个 `#[host_service("media.*")]` 宏登记薄壳（`pnpm gen:rust-types` 只扫主包）。
- `computer_control/probe_tests.rs`：依赖本机 UIA/AXUIElement 实窗探针，保留忽略测试在壳层。
- `system/` 留壳：`updater.rs`、`update_runtime.rs`（`Runtime<tauri_plugin_updater::Update>` 全局实例和 `updater-state-changed` 事件）、`update_background.rs`（后台循环，要调 Tauri 更新器检查、下载、安装，并读岛窗口开合状态）、`update_channel.rs` / `update_rollback.rs`（`updater_builder()` 和安装后重启）、`update_notifications.rs`（系统通知点开设置窗口）；判断、状态机、通道和回退规则、备份与恢复都在 `fuyu_kernel::system::{update, update_backup}`。`update_backup.rs` 只留命令和「备份前让剪贴板落盘」。`network_cost*.rs` 是平台网络计费查询，只有更新器用。开机自启、商店身份、浏览器识别、防休眠到期线程已进内核，外壳留同名命令；其余是 `proxy` 中 WinRT 网络变更监听线程及各模块 `#[tauri::command]` / `AppHandle` 事件发射薄包装。
- `plugin_kernel/` 留壳：`mod.rs`（主宿主的启动：要把只在主包登记的 `#[host_service]` 表和 `AppHandle` 交给宿主、按安装包资源目录找宿主脚本，并把宿主事件分发给托盘、窗口和快捷键；`tauri::Builder` 协议挂载）；`builtins*`（归 `E123.4.1`）；`plugin_windows_driver.rs`（直接创建/置层 Tauri `WebviewWindow`）；`tray_cards.rs`（直接写 `tray_menu::cards` 并刷新托盘窗口）；`methods.rs`（`Serve::registered()` 只收得到主包里的 `#[host_service]`，还要管理 `AppHandle`）；`notice_services.rs`、`sound_service.rs`（查岛窗口在不在、前台是不是全屏游戏）；`system_control.rs`（授权窗口校验、`AppHandle` 广播、防休眠和显示器列表）；以及各子模块保留的 `#[tauri::command]`、`#[host_service]` 与 Tauri `http::Response` 协议适配器（`protocol`）。
- `recording/` 留壳：`mod.rs`（9 个 `#[tauri::command]` 薄包装与预览二进制 `ipc::Response` 返回）、`control.rs` 与 `exclusion*.rs`（录制前后遍历浮屿自身 `WebviewWindow` 设置防捕获保护、联动剪贴板窗口防录屏，以及向岛窗口推送倒计时/录制状态 `recording-state` 与 `recording-finished`）。
- `device_events/` 留壳：`mod.rs` 仅留 `get_peripheral_batteries` Tauri 命令薄包装、macOS `AppHandle::run_on_main_thread` 首次 HID 预热回调与向岛窗口推送 `device-alert` / `peripheral-batteries` 的 `DeviceEventsHost` 薄桥接。
- `voice_input/` 留壳：`mod.rs`、`background.rs` 与 `hotkey*.rs` 保留 8 个 Tauri 命令薄包装、内置插件 `shortcuts` 全局热键注册（Windows 隐藏消息窗口 `WM_HOTKEY` 与 `coexist` 礼让、macOS 主线程 `global-hotkey`）及 `voice-input-shortcut-status` 事件推送。

- **`E123.4.3`（`phone_push`、`mcp_client`、`agent_approval`、`agent_status`）内核边界与留壳原因**：四个模块的核心逻辑、存储、凭据接口、127.0.0.1 审批端点与授权审计、21 家 AI 代理钩子安装与会话扫描、SSH 远程镜像、花费估算（`cost/`）、会话历史转录与增量订阅（`transcript/`）、L1 会话控制与 VS Code 桥接（`control/`）、会话提醒纯状态机（`notices/{attention, detect, filters, sounds, toast, watch, push}`）、潮汐采样（`tide`）、钩子自动安装判定（`auto_hooks`）及 60 条 `CommandTable` 命令（`phone_push` 6、`mcp_client` 7、`agent_approval` 6、`agent_status` 41）均已迁入 `crates/fuyu-kernel/`。留在 `src/desktop/tauri/src/` 外壳的仅四类薄胶水：① `#[host_service]` 宏登记（`mcp_client/host.rs`、`agent_approval/{host, submit}.rs`、`agent_status/{host, transcript, control}.rs`，`pnpm gen:rust-types` 只扫主包）；② 窗口提示、系统打开器与全局热键（`focus_agent_window` 调 `island::entry::tell`、`open_sound_pack_folder` 调 `tauri_plugin_opener`、`approval_hotkeys*.rs` 调全局快捷键插件与 `macos::hotkeys`）；③ 依赖 `AppHandle`、岛窗口开关或音效服务的后台线程（`agent_approval/audience.rs` 查 `island::entry::is_open`、`agent_status/notices/{mod, push}.rs` 及 `adopt_agent_seen_turns` / `mark_agent_session_seen` / `report_agent_hidden_sessions`）；④ `agent_status/quota.rs`：`get_quota_reset_subs` / `set_quota_reset_subs` / `get_agent_tide` 命令、点提醒后打开岛、设置窗口或网页，以及经外壳凭据服务名和应用版本发 Bark（`AgentStatusShellEnv::send_bark`）；额度提醒、潮汐与防休眠的后台线程、状态轮询线程和多来源用量合并都已进内核（`quota/`、`status_watch`、`merged_usage`）。

### 岛窗口怎么开关（`E113.11.13` 已做）

| 要做的事 | 写法 |
|---|---|
| 关掉、重建岛 | `island::lifecycle::close` / `open`，不要在主线程上调；从主线程触发的用 `entry::open` 或 `show_island`，它们会另起线程 |
| 让岛留着，不自动关 | `island::lifecycle::keep()`。没调过它、又是被请求临时打开的岛，收起 10 秒后关掉；那一刻正开着悬停预览或在拖岛，就每 10 秒再看一次 |
| 给岛加后台循环 | 启动时拿到 `generation`，循环条件写 `lifecycle::alive(generation)`，窗口关了就退出 |
| 缓存岛窗口的句柄 | 连同 `lifecycle::generation()` 一起存，编号变了就重取 |
| 试一下 | 开发版 `PUT /v1/dev/island/window`；启动时不建岛用 `FUYU_START_WITHOUT_ISLAND=1` |

### 给用户的开关（`E113.11.14` 已做）

| 要做的事 | 写法 |
|---|---|
| 问用户要不要岛 | `desktop_forms::island_on(app)`；岛窗口现在在不在用 `island::entry::is_open` |
| 开关岛 | `desktop_forms::switch_island`（不在主线程调），它会存盘、处理托盘图标、通知设置页。只是临时打开岛时不要动它 |
| 加一个全局快捷键 | 由内核从设置里读了注册，不要在岛页面里注册。例子见 `island/shortcuts.rs`、`screenshot/preferences.rs` |

## 任务

### 第一条线：后台搬出岛（`E113.11`）

| 编号 | 做什么 | 大小 | 先等 |
|---|---|---|---|
| `E113.11.1` | 底座：内核能读设置、知道界面语言、有统一的事件接口 | 中 | — |
| `E113.11.2` | 设置改由内核保存，页面只负责读和改 | 大 | 1 |
| `E113.11.3` | 提醒出口：统一决定弹岛上、发系统通知还是不打扰，包括声音 | 中 | 1 |
| `E113.11.4` | 休息提醒、番茄钟、计时到点 | 中 | 3 |
| `E113.11.5` | 待办：换日、提醒、自动导出 | 大 | 3 |
| `E113.11.6` | 日历：刷新、会议和节假日提醒、入会快捷键 | 中 | 3 |
| `E113.11.7` | AI 会话：提醒、音效、手机推送，审批没人接时交回终端 | 大 | 3 |
| `E113.11.8` | AI 用量、预算和重置提醒，防休眠，钩子自动安装 | 中 | 3 |
| `E113.11.9` | 消息和应用通知 | 大 | 3 |
| `E113.11.10` | 自动更新、插件名单和数据镜像等杂务 | 中 | 2、3 |
| `E113.11.11` | 快捷键、托盘、通知点击、本地 API 的统一入口 | 中 | 1 |
| `E113.11.12` | 侧边翼、桌面组件、任务栏歌词不再靠岛打开 | 中 | 1 |
| `E113.11.13` | 岛窗口能销毁、能重建，程序不跟着退出 | 大 | 2、11、12 |
| `E113.11.14` | 设置里的桌面形态开关 | 中 | 4–10、13 |
| `E113.11.15` | 两台真机验收和内存对比 | 中 | 14 |

### 第二条线：内核抽成共享包（`E123`）

| 编号 | 做什么 | 大小 | 先等 |
|---|---|---|---|
| `E123.1` | Rust 从 1.99.1 升到 1.100 | 小 | — |
| `E123.2` | 抽出 `fuyu-base` 和 `fuyu-platform` | 大 | 1 |
| `E123.3` | 建 `fuyu-kernel` 和命令表，用待办打样 | 大 | 2、`E113.11.1`、`E113.11.5` |
| `E123.4` | 其余功能分批搬进 `fuyu-kernel` | 大 | 3 |

`E123.4` 已按模块拆成六批做完（2026-12-13，随 0.3.18-beta.1 发出）。`E113.11` 不依赖 `E123` 的任何一项，单独做完就有用。

## 先后顺序

| 波次 | 可以同时做的 | 做完的效果 |
|---|---|---|
| 1 | `E113.11.1`、`E123.1` | 打底，用户看不出变化 |
| 2 | `E113.11.2`、`.3`、`.11`、`.12`，`E123.2` | 设置改由内核管，**单独随一个测试版观察** |
| 3 | `E113.11.4`–`.10` | 提醒不再依赖岛，岛还是照常开着 |
| 4 | `E113.11.13` → `.14` → `.15`；`E123.3` → `.4` | 用户能真正关掉岛 |

`E123.2` 会移动 `win32/`、`macos/` 里的大量文件，开工前先和正在改这两个目录的会话对时间，尽快单独合入。

## 风险

| 风险 | 对策 |
|---|---|
| 设置搬家丢数据或被旧值盖掉 | 迁移前留一份原文备份；先随测试版单独发；旧版本仍读得懂 `settings.json` |
| 新旧两处同时触发，提醒两次 | 每个任务的验收都要查：同一件事只提醒一次 |
| Rust 和 TypeScript 算出来不一样 | 搬同一批测试用例，两边结果要相同 |
| 开发期间别的会话又往岛里加后台逻辑 | `E113.11.1` 加一条检查：岛的后台插槽只减不增 |
| 和 `E122` 撞车 | `E113.11.11` 负责托盘命令直接调宿主，`E122.18` 接着做界面协议，不重复造 |

## 完成标准

- 关掉岛窗口后，提醒、计时、同步、AI 会话监控全部照常。
- 关掉岛时 `main` 网页窗口真正销毁，再开时按需重建。
- `fuyu-kernel` 编译时不依赖 Tauri。
- 默认体验不变。
