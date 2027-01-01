# 空闲时的 CPU 和内存（路线图 D1）

2026-11-06，fly-island-fe（lane 4）。

## 测法

- 构建：`pnpm tauri build --debug --no-bundle`，加 `CARGO_PROFILE_DEV_OPT_LEVEL=3`、`CARGO_PROFILE_DEV_DEBUG=0`。前端是正式打包的产物，Rust 按 release 的级别优化，CPU 接近正式版。用 debug 构建是为了能带 `FOCUSD_DEV_LANE=4` 以 `com.focusd.island.lane-4` 的身份运行：单独的数据目录和单实例锁，可以和用户正在用的岛屿同时开，默认设置、没有插件。
- 统计：岛屿进程和它启动的全部子进程（WebView2、插件），启动 20 秒后采样 60 秒，CPU 为这 60 秒里占用的处理器时间除以 60 秒（单核占比）。私有内存为 `PrivateMemorySize64`，工作集为 `WorkingSet64`，WebView2 的数字每次相差几十 MB。
- 机器：Windows 11，20 个逻辑核，60 Hz 显示输出，WebView2 156。

## 结果（收起、闲着）

| | CPU（单核） | 私有内存 | 工作集 |
|---|---|---|---|
| 优化前，在放音乐 | 24% | 284 MB | 606 MB |
| `cef6251` 后，不放音乐 | 15% | 376 MB | 653 MB |
| `376c9cb` 后，不放音乐 | **10%** | **330 MB** | 634 MB |

`376c9cb` 后各进程：Rust 主进程 4.9%、16 MB；WebView2 合计约 5%，其余内存都在 WebView2。用户本机装的 4 个示例插件（PowerShell）各占约 63 MB 私有内存、CPU 几乎为 0。

## 各项定时读取（release 构建，单次耗时）

| 读取 | 单次 | 频率 | 单核占比 |
|---|---|---|---|
| Agent 会话列表（8 个会话） | 1.2 ms | 每秒 | 0.12% |
| Claude 用量快照 | 0.05 ms | 30 秒 | 可忽略 |
| 系统音量峰值 | 3.6 ms | 0.5 秒，只在播放时（`cef6251` 前一直在读） | 0.7% |
| 媒体状态 | 5.5 ms | 1.5 秒 | 0.4% |

媒体的两项贵，是因为每次都新开一个线程并初始化 COM（`media_control/session.rs` 的 `on_media_thread`）。改成常驻线程能再省，但一次卡住的读取会堵住之后所有读取，暂未做。

## 做了的优化

- `cef6251`：收起岛屿上的音乐按钮只在播放时动（以前播放器暂停时也每 180 ms 重绘），播放时 10 帧/秒；0.5 秒的音量读取只在播放时运行。
- `376c9cb`：鼠标穿透循环（每 12 ms）每次调用的 `window.hwnd()` 在 Tauri 里要和主事件循环往返一次，主线程每秒被叫醒约 83 次；改为循环开始前取一次。

## 还能做的

- 鼠标穿透循环在光标离岛屿很远时放慢（例如 50 ms）。会影响光标移进岛屿时的反应，要实际试手感。
- 媒体读取改成常驻线程，见上。

## 动作插件 `actions`（E84，2026-12-01）

查的是代码，没在真机采样。没有动作在跑时，`actions` 不起任何定时器，也不轮询：

- 只有执行一次动作时才起定时器：`launch.mjs` 的整次超时，`steps.mjs` 的单步超时。动作结束或失败时清掉。
- 统一搜索里，动作结果的等待定时器只在用户输入关键词、要跑动作时才起（`searchSource.mjs`，经 `ctx.setTimeout`）。
- 动作文件只在启动、保存、导入时读，不监视目录。
- 市场动作的自动更新挂在 `updater` 插件原有的定时刷新上（`updater/host/marketActions.mjs`），每 6 小时一次，`actions` 自己不另起定时器。

真机空闲采样等下次按上面的「测法」整体复测时一起做。

## Windows 正式包复测（C191.6，2026-12-02）

- 包和机器：0.3.15-beta.4 官方安装包，不是上面的 debug 构建。winrel：Windows 11，20 个逻辑核，60 Hz 虚拟显示器，WebView2 158.0.4370.45。
- 数据和设置：用的是这台机器上日常那份，装了官方插件（多一个 node 插件宿主进程），本机接口开着。
- 状态：没打开任何 AI 功能（「截图问 AI」关着，快问、划词动作条没开），没配模型密钥；没放音乐。
- 测法：岛收起、设置窗口关着，同上面「测法」，统计岛屿进程和它的全部子进程，采样 60 秒。

| | CPU（单核） | 私有内存 | 工作集 |
|---|---|---|---|
| 2026-11-06 `376c9cb` 后（上表：debug 构建、没有插件） | 10% | 330 MB | 634 MB |
| 0.3.15-beta.4，连插件宿主 | 6.4% | 428 MB | 771 MB |
| 同上，不算插件宿主（node 66 MB） | 6.3% | 361 MB | 678 MB |

- 各进程：Rust 主进程 4.1%、33 MB；WebView2 合计约 2.1%、328 MB 私有内存。
- 设置窗口开着时多一个 WebView2 渲染进程，合计变成 11.6%、553 MB。
- 结论：CPU 比 11-06 低，不算插件时私有内存多约 30 MB，在 WebView2 每次几十 MB 的波动内。没看到阶段 3（C191）让闲置变重；AI 功能没开时它们不跑。

## 截图选区窗口复用（C204.10，2026-12-05）

Windows 上截完图不再销毁选区窗口，隐藏着留给下一次，最后一次截图后 3 分钟销毁（为什么、耗时变化见 [screenshot-latency.md](screenshot-latency.md)「复用」）。测试机 winrel，单屏 2560×1440 @ 60 Hz，自建 release exe，日常那份数据和插件；统计岛屿进程和它的全部子进程，采样 60 秒（「隐藏着」那行 30 秒）。

| | 进程数 | CPU（单核） | 私有内存 | 工作集 |
|---|---|---|---|---|
| 复用前，刚启动 | 12 | 约 6% | 449 MB | 752 MB |
| 复用前，截了 10 次之后 | 12 | 约 6% | 462 MB | 717 MB |
| 复用后，刚启动 | 12 | 5.9% | 448 MB | 760 MB |
| 复用后，截完图、选区窗口隐藏着 | 13 | 7.2% | 541 MB（岛收起）；569 MB（岛展开） | 759–790 MB |
| 复用后，3 分钟到了销毁之后 | 12 | 6.8% | 469 MB | 537 MB |

- 隐藏着的选区窗口多一个 WebView2 渲染进程，私有内存多 80–120 MB，CPU 没有明显变化。
- 销毁后回到复用前截过图的水平。没截过图时和以前一样，不多占。

## 显示器刷新率口径与高刷屏收起闲置优化（#1522，2026-12-06）

上面的 6.4%–10% 单核占比都是在 **60 Hz** 显示输出下测的。macOS 的 WKWebView 默认把页面渲染压在近 60 fps（见 [expansion-performance.md](expansion-performance.md)「第二轮」），Windows 的 WebView2 没有这层默认上限，只要页面里有正在跑的 `infinite` CSS 动画或每帧重挂的 `requestAnimationFrame`，合成与回调频率就会跟着显示器刷新率走。用户在 2560×1440 @ 164 Hz 显示器上按上面同一口径实测 0.3.16-beta.4：岛收起无操作时整棵进程树占单核 76%，把页面 `requestAnimationFrame` 节流到 60 fps 后回落到 11%，隐藏窗口或冻结页面后为 14%–15%。

已做的收起闲置无感优化（不改视觉节奏、不加设置开关）：

- 水母状态灯（`JellyfishMark`）空闲态的游动（10 秒一次）和眨眼（5.8 秒一次），以及中心图案（`CenterPattern`）的眼睛眨动、小鸟歪头/啄食/扑翅、小猫歪头/眨眼/抖耳，原来是 80%–96% 时间停在原位但一直挂着 `running` 的 `infinite` CSS 动画；改为静止段保持 `paused`，只按原周期触发单次动作，播完立即停回静止帧。
- `CenterPattern` 渲染水母图案（`pattern="mark"`）时补传 `paused`，展开面板、贴边收起、游戏免打扰和设置缩略图里一并停下矢量与像素水母的闲置计时。
- 液态玻璃着色器（`IslandGlassShader`）由每帧空转 `requestAnimationFrame` 再丢帧，改为按 30 fps 间隔定时请求单次 `requestAnimationFrame`，并在暂停或岛收起时彻底停掉循环。

144 Hz / 164 Hz+ 实体高刷屏上的复测数据待真机采样后补入。

## 页面驱动的主进程开销（D153，#1563，2026-12-06）

#1522 的复测（165 Hz 屏，0.3.16 测试版）更正了上一节的判断：应用收起时并不调 `requestAnimationFrame`。`fuyu.exe` 正常收起闲置中位约 21% 单核，冻结页面后从 45.9% 降到 13.4%，最小化窗口不降：主进程的大头是页面的常驻调用带出来的。

收起闲置时页面常驻两个调用，每次一趟 IPC 加一次阻塞线程池任务：

| 调用 | 改前 | 改后 |
|---|---|---|
| `get_agent_status`（读状态文件和运行标记） | 每 200 ms | Rust 线程每 200 ms 在进程内读一次，有变化才发 `agent-status-changed`；前端只留 5 秒一次兜底 |
| `list_agent_sessions`（扫所有 agent 近 24 小时的会话） | 每 1 s | 有会话在跑或等你时每 1 s，否则每 3 s；收到 `agent-status-changed` 立刻重读 |

单次耗时用 `src/desktop/tauri/src/agent_status/idle_probe.rs`（忽略的测试，读本机真实数据）量，在 winrel（Windows 11，日常数据，近 24 小时没有会话）上：

| 项 | 改前 | 改后 |
|---|---|---|
| 状态：读 `agent-status.json` + 运行标记 | 0.3 ms | 同左（改在 Rust 线程里读，不再走 IPC） |
| 会话扫描：Cursor 读取器 | **21.5 ms** | 2.5 ms |
| 会话扫描：其余 18 家合计 | 约 0.7 ms | 同左 |
| 会话扫描整次（`local_and_remote`） | 22.6 ms | 2.7 ms |

Cursor 读取器原来每秒把三个 SQLite 库整表读一遍（`state.vscdb` 的 `cursorDiskKV` 里每条 `composerData` 都解析 JSON），近 24 小时没有 Cursor 会话也照读；库的大小随用户的 Cursor 历史增长，重度用户远不止 21 ms。现在先按修改时间筛出时间窗口内的会话记录，一个都没有就不开库；标题表按三个库（含 `-wal`）的修改时间和大小缓存，库没变就复用。

自己量：`pnpm heavy -- cargo test --manifest-path src/desktop/tauri/Cargo.toml --lib idle_probe -- --ignored --nocapture`（配了远程机器时在 winrel 上跑，读那台机器的数据）。

整机前后对比：winrel（Windows 11，60 Hz，日常数据和官方插件，近 24 小时没有 Agent 会话），岛收起、启动约 40 秒后统计 `fuyu.exe` 和它的全部子进程，采样 60 秒：

| | `fuyu.exe` | 整棵进程树 |
|---|---|---|
| 改前：0.3.16-beta.7 安装版（两次） | 3.8%、4.2% | 6.8%、7.9% |
| 改后：`7e576ab2f` 的 release 构建（两次） | 1.7%、1.9% | 3.2%、3.0% |

改前那组不全是这次的差别（安装版和构建之间还有别的提交），但其余提交没有碰闲置路径。高刷屏、装了 Cursor 且历史多的机器省得更多，这台测试机测不到，留在 D153 的实测清单里。

没有做的两项（#1563 第 4、5 条）：

- **收起时缩小原生窗口**：#1522 的数字里，窗口缩到 200×60 时 WebView 从 10.2% 降到 3.5%，还原成原尺寸后反而是 2.3%，下降不能归到窗口面积上；开合时改原生尺寸会带回闪烁和掉帧（[expansion-performance.md](expansion-performance.md)），不做。
- **running 状态灯的循环动画**：动的是 SVG 子元素的 `transform`，Chromium 不交给合成器，限帧只能用 `steps()`，会改掉缓动曲线；只在有会话在跑时播，报告人收起稳态的 WebView 中位才 2.8%，先不改。

## 设置里能直接看（D150，2026-12-06）

「插件 › 运行诊断」最上面的「浮屿自身」一块，和「关于 › 帮助」里的「浮屿占用」一行，读的是同一棵进程树：浮屿主进程和它的全部子进程（Windows 上按 `CreateToolhelp32Snapshot` 的父进程号往下找，WebView2 的浏览器、渲染、GPU 进程和插件宿主都在里面；Mac 上用 `responsibility_get_pid_responsible_for_pid` 把 launchd 拉起的 WebKit 进程算回浮屿）。命令 `get_app_usage`（`src/desktop/tauri/src/system/app_usage.rs`）只在这两处开着时每 2 秒读一次。

- CPU：两次读之间各进程用掉的处理器时间（Windows `GetProcessTimes`，Mac `proc_pid_rusage` 换算成毫秒）除以间隔，按单核算，和上面几张表一样；悬停能看到折成全部核的数字（任务管理器的算法）。
- 内存：各进程的私有工作集（Windows，和任务管理器「内存」一栏一样）或 `phys_footprint`（Mac，和活动监视器一样）相加。上面几张表的「私有内存」是 `PrivateMemorySize64`（提交大小），一般比私有工作集大，所以设置里的数会比表里的低一些。
- Mac 上从终端起的开发版（`pnpm tauri dev`）不准：它的负责进程是终端，WebKit 进程也记在终端名下，只算得到主进程。正常打开的 `Fuyu.app` 自己是负责进程（2026-12-06 在本机用同为 Tauri 应用的 CC Switch 对照过：它的 WebKit 进程的负责进程就是它自己）。
- 页面上写的参考数取自上面「Windows 正式包复测」：收起闲置约 6%、430 MB 上下，设置窗口开着时多一个渲染进程（约 +5%、+120 MB）。

待补：用设置里的读数在 winrel 上按上面的测法复测一次，把参考数换成同一个口径；Mac 正式包的闲置数。

## Windows 高刷主力机复测（C191.6，2026-12-07）

- 包和机器：0.3.16-beta.9 官方安装包（`%LOCALAPPDATA%\Fuyu\fuyu.exe`）。Tixxin-Computer：Windows 11，20 个逻辑核，RTX 5070 3840×2160 @ 120 Hz（另有两路虚拟显示输出），WebView2 158.0.4370.61。
- 数据和设置：用户日常数据与设置，装了 6 个官方插件（node 插件宿主），本机接口开着；采样期间有 5 个 AI Agent 会话处于运行中（收起条显示活跃会话数与系统监控），无音乐播放。
- 状态：已临时关闭「岛上快问」「划词动作条」，「截图问 AI」关着，未配云端密钥；岛收起、设置窗口关闭后静置 5 秒，按同口径统计 `fuyu.exe` 及其全部子进程采样 60 秒（共 13 个进程）。

| | CPU（单核） | 私有内存 | 工作集 |
|---|---|---|---|
| 0.3.16-beta.9，整棵进程树（13 个进程） | 39.2% | 578.5 MB | 906.2 MB |
| 同上，不算 node 插件宿主（70.2 MB / 0.65%） | 38.6% | 508.3 MB | 804.9 MB |

- 各进程拆分：Rust 主进程 `fuyu.exe` 3.77% / 35.7 MB；WebView2（8 个进程）合计 34.73% / 401.0 MB（其中主渲染进程 20.01%、GPU 进程 13.17%）；node 插件宿主 0.65% / 70.2 MB；辅助 `powershell` 0.08% / 69.2 MB。
- 说明：Rust 主进程保持在 3.8% 低位，AI 功能关闭后不增加后台占用；WebView2 的 34.7% 主要对应 120 Hz 刷新率叠加 5 个运行中 Agent 会话的持续动画与每秒监控刷新（与上文 #1522、D153 的高刷屏与运行态结论一致）。

### 私有工作集同口径复测（D150，2026-12-07）

同机同包（`0.3.16-beta.9`，岛收起、设置关闭、3840×2160 @ 120 Hz、6 个官方插件与活跃 Agent 会话）按设置「运行诊断」同口径（`WorkingSetPrivate`，即任务管理器「内存」一栏）采样 60 秒并对照打开设置窗口前后：

| 状态 | 进程数（WebView2 数） | CPU（单核） | 私有工作集（设置口径） | 私有内存（`PrivateMemorySize64`） | 工作集 |
|---|---|---|---|---|---|
| 收起、设置关闭（60 秒中位数） | 13（8） | 49.3%（主进程 5.06%，WebView2 43.66%，node 0.56%） | **401.4 MB**（主 41.6、WebView2 300.4、node 41.2、其他 18.2） | 672.8 MB | 1010.8 MB |
| 打开设置「运行诊断」时（实测对比） | 14（9） | 设置读数 38%–71% | **479.0 MB**（OS 进程树实测 480.1 MB：主 42.0、WebView2 377.4、其他 60.8） | — | — |
| 关闭设置窗口后 1.5 秒 | 13（8） | — | **409.2 MB**（主 41.8、WebView2 306.2、其他 61.2） | — | — |

结论：「运行诊断」读数与任务管理器 `WorkingSetPrivate` 一致（误差约 1 MB），且能准确计入设置窗口多出的 1 个 WebView2 渲染进程（约 +71–76 MB）。60 Hz 静默环境的私有工作集参考数待在 `winrel` 静默复测后替换页面文案。

## Mac 正式包后台线程采样与跨平台轮询收口（D86，#730，2026-12-07）

在 Apple Silicon Mac 上用 `sample <pid> 8`（1 ms 间隔，共 5514 样本，只读不干扰进程）采样运行中的 `0.3.16-beta.9` 正式包主进程（PID 13868），按线程剥离阻塞等待（`__psynch_cvwait`、`semaphore_timedwait_trap`、`__semwait_signal`、`mach_msg2_trap`、`__accept`、`kevent`）后，Rust 主进程剩余活跃热点分布如下：

| 线程 / 来源 | 8 秒活跃样本 | 原因 | 改法 |
|---|---|---|---|
| `island-passthrough`（原未命名线程）+ 唤醒的 `com.apple.main-thread` | 28 活跃（含 14 次主线程信号量等待、9 次 `CFRunLoopWakeUp`）+ 主线程 43 活跃 | Mac 每轮 12–48 ms 同步往主线程发 5 次调用（`is_visible`、`outer_position`、`outer_size`、两次 `scale_factor`）；Windows 每轮也调 `window.is_visible()` 往返主线程，且单轮重复读 `window_rect` / `cursor_position` 最多 4 次 | 命名线程 `island-passthrough`；Mac 缓存主窗口逻辑矩形与可见性（窗口移动/缩放/显隐事件立即同步，2 s 兜底一次合并读，闲置主线程往返从 ~104 次/秒降到 ~0.5 次/秒）；Windows 改直调 `win32::window::is_visible(hwnd)` 且单轮只读一次矩形与光标 |
| `system-levels` | 22 活跃 | Mac `OutputVolume::is_subscribed()` 固定返回 `false`，退回 100 ms CoreAudio 轮询并每 5 s 重开默认输出设备 | 接入 CoreAudio `AudioObjectAddPropertyListener`（监听默认输出切换与音量/静音变化），与 Windows 一样事件驱动 |
| `device-peripherals` | 38 活跃（37 在 `poll`）+ 6 TCC 预检 | `macos/bluetooth.rs` 每次查电池和外设各自拉起一次 `/usr/sbin/system_profiler SPBluetoothDataType -json`，且单轮重复查两次 `CBManager.authorization` | `connected_devices` 与 `connected_batteries` 共用 10 s 缓存；已验过权限的路径不再重复调 TCC 授权检查 |
| `agent-status-watch` | 11 活跃 | 每 200 ms 调 `create_dir_all`、对约 15 个内置代理逐个 `is_file`/`read_to_string` 探测不存在的标记文件，再构造整棵 `serde_json::Value` 对比 | 单次 `read_dir` 收集实际存在的标记文件（跳过所有不存在文件的 `stat`/`open`）、观察线程只读不建目录、直接比较结构体字段、全闲置收起时按 D158 `power_mode` 放慢到 500 ms / 1000 ms（有会话运行或等待保持 200 ms） |
| `dock-badges` | 4 活跃 + 14 `mach_msg` | 每 200 ms `WAIT_SLICE` 空醒查 `dirty`，且每秒调 LaunchServices 解析所有已启消息应用路径 | 改为 `Waker` 唤醒 + 按剩余时间直睡到下一次 `TICK`（1 s），应用路径缓存 30 s |
| `side-dock-hover` / `foreground-fullscreen`（代码审查同胞项） | — | 侧边翼每 36 ms 调 4–5 次主线程窗口查询；全屏检测线程未命名且每 800 ms 重复取 `hwnd` / 窗口几何 | 侧边翼在 `EdgeRuntime` 缓存窗口矩形与可见性；全屏检测命名 `foreground-fullscreen` 并复用缓存的 `hwnd` / 主窗口帧 |

采样中另外的 `tokio-rt-worker` 活跃样本来自设置页开启时的 `get_app_usage`（`proc_pidinfo` + `responsibility_get_pid_responsible_for_pid`）及本机活跃代理会话的 `list_agent_sessions`（D153 已在全闲置时放慢到 3 s）。Windows 侧装入含本次提交的新版后收起闲置 CPU 前后对比留作实测清单在 winrel 补测。

## Windows 0.3.17 低刷新环境复测（C191.6，2026-12-11）

同一台 `winrel`，装 `0.3.17-beta.5`，这次没有接实体屏，只有 AskLink 虚拟屏（1920×1080）。岛收起、设置关闭、没配 AI 模型、快问和截图问 AI 都没用；装着 6 个官方插件（天气、世界时钟、正在播放、待办摘要、待办进度环、系统监控），QQ 和微信消息来源开着；同机还跑着安卓模拟器。按 `IdleMem` 口径（`PrivateMemorySize64`、工作集、整棵进程树累计 CPU）采样 60 秒：

| 进程数 | CPU（单核） | 私有内存 | 工作集 |
|---|---|---|---|
| 13（主进程 1、WebView2 8、node 1、辅助 powershell 1、conhost 2） | **7.5%** | 573 MB（WebView2 394.9、node 74.7、辅助 powershell 69.4、主进程 35.3、conhost 2.3） | 938 MB |

和 12-07 高刷主力机（3840×2160 @ 120 Hz、5 个运行中 Agent 会话）比：私有内存差不多（578.5 → 573 MB），CPU 从 39.2% 降到 7.5%，说明那边的 CPU 主要花在高刷新率下的动画和运行中会话上，收起闲置本身不重。辅助 powershell（69 MB）是「系统监控」插件经插件宿主拉起的常驻读数进程（读 GPU、网络、电池等），停用这个插件就没有。

## 会话运行中的读取器门控与缓存（D215，#2099，2026-12-15）

承接 D153（#1563）：在有会话运行（busy 态）时，`doubao` 即使未运行也每轮做全进程 `OpenProcess` + 顶层窗口遍历，`dsh` / `antigravity` 每轮全量 `read_dir` 且重复 `stat` 历史会话，`host.rs` 的忙碌整扫间隔不看省电模式，`session_scan.rs` 在无早期 `first_prompt` 时追加写入会重扫前 4 MB。

改法：

- **`doubao`**：先按进程名快照门控，未运行不调 `OpenProcess` 也不枚举顶层窗口；运行中窗口快照缓存 1 秒（窗口标题变化与退出最多晚 1 秒），未运行负缓存 3 秒。
- **`dsh`**：用 `TreeWatch` + 目录 `mtime` 缓存 `session_projcache/sessions`，目录未变时跳过 `read_dir`，只对窗口内条目核对 `(len, mtime)` 并缓存已找到的日志路径（`MAX_CACHED_ROOTS = 8`、`MAX_CACHED = 256`、淘汰窗口外条目、10 秒兜底重扫）。
- **`antigravity`**：拆出 `antigravity_cache.rs`，对 `agent-antigravity/`、候选 `annotations/` 目录和 `antigravity-statusline.json` 加目录级缓存（`MAX_CACHED_DIRS = 8`、10 秒兜底重扫），目录与活跃会话文件未变时复用摘要，同时在日志追加写入时保留已解析的 `transcript` 头部不重读 512 KB。
- **省电模式**：`host.rs` 照 `status_watch.rs` 读取 `power_mode::runtime_state()`，省电模式且岛收起非活跃时把忙碌整扫间隔从 1 秒放宽到 3 秒，展开或普通/智能模式保持 1 秒，并订阅 `power_mode::on_change` 立即唤醒。
- **`session_scan.rs`**：文件追加写入且旧长度已覆盖 4 MB（`HEAD_BYTES`）或已找到 `first_prompt` 时复用头部，截断重写时重新扫描。

在 winrel（`C:\Users\tixxin`，无豆包运行、近 24 小时 0 活跃会话，debug test 构建，30 次采样）上运行 `cargo test --manifest-path src/desktop/tauri/Cargo.toml -p fuyu-kernel --lib agent_status::idle_probe -- --ignored --nocapture --test-threads=1`：

真实目录（`probe_idle_polling_cost`）：

| 项 | 改前（中位 / 最大 / 首次） | 改后（中位 / 最大 / 首次） |
|---|---|---|
| `harness doubao`（未运行） | 24.559 / 38.648 / 29.380 ms | **0.000** / 8.745 / 8.745 ms（冷快照 -70%，3 秒缓存命中 < 0.001 ms） |
| `harness dsh`（真实目录近空） | 0.200 / 1.393 / 0.477 ms | 0.120 / 0.534 / 0.534 ms |
| `harness antigravity`（真实目录近空） | 0.031 / 0.201 / 0.201 ms | 0.051 / 0.415 / 0.415 ms |
| `list_sessions (whole scan)` | 29.617 / 37.740 / 28.492 ms | **2.857** / 4.421 / 3.008 ms（-90.4%） |
| `local_and_remote (total)` | 27.049 / 38.039 / 25.811 ms | **2.880** / 3.956 / 2.786 ms（-89.4%） |

临时目录造数据（`probe_unchanged_dir_polling_cost`，不触碰真实目录，模拟报告人规模）：

| 项 | 首次冷扫（first） | 目录未变复用（median） | 30 轮最大（max） |
|---|---|---|---|
| `dsh`（1000 个 checkpoint，20 个 24h 内带 log，10 分片） | 5.848 ms | **0.651 ms** | 5.848 ms |
| `antigravity`（80 个 saved，2 运行中 + 78 历史，含注解与日志） | 16.625 ms | **0.577 ms** | 16.625 ms |
| `list_sessions`（合成目录整扫） | 2.615 ms | **1.905 ms** | 2.615 ms |

评估后未做的两项（留作后续讨论或另开任务）：

- **扫描前根目录 `mtime` 整轮预检短路**：`codex` / `claudeCode` 的 `.jsonl` 追加写、SQLite `-wal` 原地写均不改根目录 `mtime`，`doubao` 与 `external` 无磁盘目录，且时间推进本身会触发 `stale` / `closed` / 滚出窗口；各读取器已有精细缓存后整扫已降到 2–3 ms，再加粗粒度根目录短路易漏唤醒。
- **`session_scan.rs` 尾部 256 KB 增量 byte-offset 读**：现有三家尾部分析器为整块无状态扫描，改为增量读要么常驻几十 MB 滑动窗口缓冲（违背内存约束），要么将三家解析器重构为状态机（回归风险高且读字节非主要 CPU 瓶颈）。
- 另外前端 `useIslandAgentSessions.ts` 当前忙碌轮询仍固定 1 秒（未接省电模式），不在本次 Rust 范围内，可按需另开前端任务。

## Rust 常驻轮询放慢（D218.3，#2142，2026-12-17）

代码层面的改动，前后对比还没在 winrel 上采样（见 [D218.3](/docs/tasks/0-archive/D/D218.3.md)「实测清单」）：

| 项 | 改前 | 改后 |
|---|---|---|
| 笔记本亮度（`system_levels`） | 每 400 ms 一次 WMI 查询 | 20 秒读数没变后放慢到 1 秒，一变就回到 400 ms；不订阅 `WmiMonitorBrightnessEvent`（没法在这台机器确认可用） |
| 插件宿主心跳 | 每 2 秒 ping | 每 5 秒；挂死判定仍是 3 次超时 |
| 岛穿透、侧边翼悬停、桌面组件光标轮询 | 48 / 36 / 52 ms | 光标 1 秒没动且不在岛、侧边翼或组件上时 120 ms；侧边翼没有边时线程挂起，边都隐藏时 500 ms，显示、建边时唤醒 |
| 系统通知线程 | 每 200 ms 醒一次查是否到点 | 睡到下一次 1 秒轮询的截止时间，开关和手动刷新时被唤醒 |
| QQ 通知设置 | 每次轮询新建两次 WinRT 读取 | 同一代结果缓存 60 秒 |
| 大写锁定密码框检测 | 每次重建 COM 和 UIA | 工作线程复用，取焦点元素失败时丢弃重建；150 ms 的按键轮询不变 |
| 局域网同步 | 150 ms 非阻塞 accept | 阻塞 accept，停止时自己连一次本机端口唤醒 |

没改的：媒体峰值 1.2 秒（它在找没走系统媒体会话的播放器，放慢会让「开始放歌」变迟钝）；微信提醒 50 ms 主循环（闪烁判定、按钮 500 ms、门控 5 秒共用这一拍，要整体改成按截止时间睡，收益小、风险大）；更新、待办、日历每分钟醒（每分钟一次，可忽略）。

## 大会话库：会话解析缓存上限（#2137，2026-12-17）

外部报告：会话文件多的机器上收起闲置 `fuyu.exe` 约占单核 23%。根因是 `session_scan.rs` 的解析缓存最多留 128 个文件，时间窗内文件超过 128 个时每轮淘汰、下一轮整段重读。合成数据（`idle_probe` 的 `probe_many_recent_session_files_cost`，winrel）400 个近期文件时 24 小时窗每轮 1676.7 ms，1 小时窗 11.1 ms。修法（D218.1）：本轮扫到的文件都刷新「最近用过」，缓存上限放到 2048 条，窗内超过 2000 个文件时只解析最新的 2000 个加上等你回复的；读之前已静止 2 秒、修改时间没变的文件直接用缓存，不再查一次文件信息；`agent-sessions/` 记录目录和 Claude 注册表目录每轮只查一次。修后同一探针（winrel，debug 测试构建，两次）400 个文件 24 小时窗 20.5 / 19.8 ms，200 个 10.9 ms，120 个 3.6–3.9 ms。剩下的主要是目录列表每轮给窗内每个文件 `fs::metadata` 一次，归 D218.2 的增量目录通知。

这一轮的全量盘点（会话扫描重复、Rust 常驻轮询、前端与插件宿主）和分批任务见 [idle-optimization-plan.md](idle-optimization-plan.md)，总任务 [D218](/docs/tasks/0-archive/D/D218.md)。

### D218.2：会话扫描收成一个调度源（2026-12-17）

之前同一批文件有前端 `list_agent_sessions`（收起时每 3 秒 / 1 秒）、`fuyu-agent-notices` 自扫、`agents-host-watch`、用量后台（每 30 秒、写死 2 小时）各扫各的。现在只有 `fuyu-agent-notices` 一路按 1 秒（有会话在跑）/ 3 秒（闲置）/ 10 秒（5 分钟没变化）扫，结果存进 `scan_hub`，变化才发 `agent-sessions-changed`；前端去掉轮询，其余读者读缓存。一轮扫描里 `agent-notifications/` 由读 3 遍改为 1 遍，几个遍历目录的读取器改用 `DirEntry::metadata()`。单次扫描耗时不变（探针，winrel，debug 测试构建，winrel 负载未能确认）：400 个文件 24 小时窗中位数 20.5 ms、200 个 11.1 ms、120 个 3.4 ms，`local_and_remote` 空库 2.3 ms；变化的是扫描次数：收起闲置时前端一路、通知线程一路（岛页面不喂数据时）、用量后台一路、插件订阅时再一路合成一路。增量目录通知（Windows `ReadDirectoryChangesW`、Mac FSEvents 文件级）没有做，见任务备注。

## Mac 上系统监控插件起的系统程序（D267，2026-12-22）

- 机器：平时用的那台 Mac，测的时候别的会话在编译，负载 30–67，CPU 数字只看前后对比。
- 测法：用 node 单独加载插件宿主侧的采样代码，真实运行系统程序，每种状态 60 秒，数子进程个数和它们加上 node 自己的 CPU（含约 0.2 秒 node 启动）。没有起浮屿，向浮屿要网速和电量那次调用用同样的系统接口代替，一次约 0.49 ms。

| 状态 | 每分钟起的系统程序 | 60 秒 CPU |
|---|---|---|
| 监控页关着、收起条没开 | 36 → 4 | 0.92 → 0.33–0.45 秒 |
| 监控页关着、收起条默认设置 | 50 → 34 | 0.87 → 0.43–0.53 秒 |
| 同上，再打开网速、电量、磁盘 | 78 → 35 | 1.32 → 0.53–0.65 秒 |

单次 CPU：`osascript` 104 ms、`ps` 99 ms、`ioreg` 28 ms、`pmset` 10 ms、`netstat` 5 ms、`vm_stat` 2.5 ms。所以省的主要是磁盘格每 30 秒一次的 `osascript` 和后台的 `ioreg`。

## 0.4.5 正式包的整套内存（2027-01-01）

README 和官网的内存数字用的是这一次。以前写的「浮屿本身约 16 MB」是 11-06 那次的主进程，没算网页进程，和整套差二十多倍，已换掉。

- **包**：0.4.5 正式包。Mac 是 `/Applications/Fuyu.app`，Windows 是官方便携包（winrel，校验和核过）。
- **数据**：全新的空数据、默认设置、只有自带插件。先开一次过掉首次启动，关掉后第二次打开才开始量。
- **状态**：岛收起、设置窗口没开、不操作，每 30 秒读一次。Windows 读私有内存，整棵进程树加起来；Mac 读 `phys_footprint`，主进程、WebKit 进程、插件宿主和媒体适配器加起来。

单位 MB，取稳定后的值（Windows 第 1–5 分钟，Mac 第 2–5 分钟）：

| | Windows | Mac |
|---|---|---|
| 主进程 | 32–35 | 72–73 |
| 网页进程 | 330–335（GPU 149、页面 118–120、浏览器 43–44、其他 21） | 277–283（页面 245–251、GPU 24–27、网络 8） |
| 插件宿主 `node` | 60–61 | 50–51 |
| 其他 | 1 | 7 |
| **合计** | **426–430** | **407–416** |

- 刚启动的头一两分钟会高一些：Windows 到过 467 MB，Mac 到过 483 MB。
- CPU 这次没量，README 里的 10% 仍是 11-06 的数。
- 同一天量的 Fuyu Next 0.1.4（`pnpm next:memory --state collapsed`，收起闲置）：Windows 93 MB，Mac 78 MB。这是两台机器上日常开着的那份，已经开了几个小时、用的是自己的设置，不是空数据。口径是主进程加插件进程，Windows 的显存 36.5 MB 另算。

**隔开数据量正式包的做法**：设 `FUYU_HOME` 指到临时文件夹，它就不会改各家代理的钩子。网页存储不跟着 `FUYU_HOME` 走：Windows 另设 `WEBVIEW2_USER_DATA_FOLDER`；Mac 先把 `~/Library/WebKit/com.tixxin.fuyu` 挪开，量完挪回来。Windows 上启动时会把 `fuyu://` 链接（`HKCU\Software\Classes\fuyu\shell\open\command`）改指到这一份，量完要改回安装版。
