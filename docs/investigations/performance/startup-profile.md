# 冷启动耗时剖析与优化（Windows 优先）

> 对应任务：[D188](https://github.com/TixXin/Fuyu/issues/1744)  
> 实测日期：2026-12-07（主机 `Tixxin-Computer` / `winrel`）  
> 实测环境：Windows 11 专业工作站版 10.0.26300，Intel Core i5-14600KF（14C/20T），隔离 `FUYU_HOME` + `FUYU_DEV_LANE=9` + 独立 `WEBVIEW2_USER_DATA_FOLDER`，构建方式 `pnpm build` + `cargo build --bin fuyu --features tauri/custom-protocol`（`dev` profile 内嵌生产 `dist/`）

## 1. 诊断开关与零开销设计

本次在 Rust 侧新增 `src/desktop/tauri/src/startup_trace/`，前端侧新增 `src/desktop/ui/lib/startupTrace.ts` 与 `src/desktop/ui/lib/startup-trace/api.ts`，分段记录启动关键阶段耗时与里程碑：

- **开启方式**（满足任一即可，默认关闭）：
  - 环境变量：`FUYU_STARTUP_TRACE=1`（支持 `1` / `true` / `yes`）
  - 持久开关文件：`<fuyu_home>/startup-trace.enabled`（可通过 Tauri 命令 `get_startup_trace_enabled` / `set_startup_trace_enabled` 查询与切换）
- **输出产物**：`<fuyu_home>/startup-trace.json`（含 `schemaVersion`、`deferredMode`、`spans`、`milestones`、`topSlowest` Top 5）。
- **零开销保证**：
  - 进程启动最早阶段读取一次环境变量/标记文件并缓存到 `AtomicBool`；默认关闭时所有埋点仅做一次 `Ordering::Relaxed` 原子读取后直接返回，前端不在默认路径额外创建监听或写出文件，也不会生成 `startup-trace.json`。
  - 实测验证：未开启开关运行隔离实例 3.6 秒后关闭，`<fuyu_home>/startup-trace.json` 不存在。
- **A/B 对照开关**：`FUYU_STARTUP_DEFER=0` 可关闭 Rust 延迟初始化用于同构建精准对照（默认 `1` 开启）。

## 2. 隔离测量方法

- 已确认当前 `main` 包含 `760ba52d2`（`FUYU_HOME` 隔离模式下跳过全局 agent hooks 自动改写）。
- 测试脚本在临时沙盒目录下同时隔离 `APPDATA`、`FUYU_HOME`、`WEBVIEW2_USER_DATA_FOLDER`，并预置 `dev-copy.json`（`{"credentials":true,"data":true}`）防止 `dev_lane` 拷贝生产数据或 Windows 凭据管理器条目；全程未中断宿主正在运行的生产岛屿进程，测后确认 `lane-9` 凭据数为 0。
- 先跑 1 次默认关闭运行完成零开销验证并初始化独立 WebView2 目录与 `localStorage`（模拟日常二次冷启动，而非首装空缓存），再**交替执行 5 轮** `FUYU_STARTUP_DEFER=0`（基线）与 `FUYU_STARTUP_DEFER=1`（优化后），避免系统文件缓存暖机偏差。

## 3. 前后对比数据（5 轮交替 A/B 实测）

单位均为 `ms`（自 `rust.run_start` 起算；列出中位数，括号内为均值与最小–最大区间）：

| 指标 / 里程碑 | 基线 (`DEFER=0`) | 优化后 (`DEFER=1`) | 变化（中位数） | 说明 |
|---|---:|---:|---:|---|
| **Rust `setup()` 主线程同步耗时** | **72.3** (avg 72.6, 68.5–78.7) | **6.3** (avg 6.2, 5.5–7.0) | **-66.0 ms (-91.3%)** | 非首屏模块移至首帧后后台线程 |
| `rust.setup_done` | 332.0 (avg 335.0, 324.6–343.6) | 272.8 (avg 278.9, 264.7–317.8) | **-59.2 ms (-17.8%)** | 提前释放主线程与消息循环 |
| `frontend.main.script_start` | 394.0 (avg 398.6, 389.0–413.0) | 326.0 (avg 331.0, 313.0–373.0) | **-68.0 ms (-17.3%)** | WebView2 提前进入主岛入口脚本 |
| `frontend.main.react_render` | 484.0 (avg 485.8, 476.0–495.0) | 409.0 (avg 414.8, 396.0–457.0) | **-75.0 ms (-15.5%)** | 前端并行加载模块并预取待办 |
| `frontend.main.todos_ready` | 491.0 (avg 491.6, 481.0–501.0) | 416.0 (avg 420.2, 401.0–463.0) | **-75.0 ms (-15.3%)** | 距 `react_render` 仅 7 ms（原串行 IPC ~85 ms） |
| **`frontend.main.first_frame`（主岛首帧）** | **537.0** (avg 548.2, 497.0–632.0) | **459.0** (avg 474.6, 414.0–552.0) | **-78.0 ms (-14.5%)** | 含前端 `syncSettingsFile` 延迟共省 ~330 ms |
| `island.window_shown`（主岛展示） | 787.3 (avg 796.0, 770.8–851.4) | 724.3 (avg 736.8, 718.9–783.8) | **-63.0 ms (-8.0%)** | 无焦点首次展示提前 |
| `frontend.main.data_ready` | 789.0 (avg 798.6, 778.0–847.0) | 733.0 (avg 743.2, 716.0–795.0) | **-56.0 ms (-7.1%)** | 含首帧后异步 `settings.json` 合并 |
| `plugin_host.ready`（Node.js 插件宿主） | 1046.0 (avg 1058.0, 1025.4–1122.2) | 1281.6 (avg 1252.3, 1154.0–1288.6) | +235.6 ms（有意后移） | 避开首屏启动期 CPU/IO 竞争，无深链时首帧后拉起 |

> 注：前端侧的两项优化（有 `localStorage` 快照时将 `syncSettingsFile()` 移出首帧前路径，以及在 `main.tsx` 入口并行预取 `prepareTodoStore()`）在两组对照中均已生效。实测 `frontend.main.sync_settings_file_deferred` 自身中位数高达 **251.3–288.7 ms**、`frontend.main.prefetch_todos` 中位数 **82.3–85.2 ms**；若与优化前完全串行的前端链路（`syncSettingsFile` 阻塞挂载 + `TodosGate` 挂载后串行 `prepareTodoStore`）对比，主岛首帧累计缩短约 **330–400 ms**。

## 4. Top 3 最慢阶段剖析

综合 10 轮 `startup-trace.json` 的 span 与里程碑统计，冷启动全链路 Top 3 最慢阶段如下：

### Top 1：插件宿主进程冷启动（`plugin_kernel.init` → `plugin_host.ready`，中位数 ~772–788 ms）

- **现象**：Rust 侧 `plugin_kernel::init` 同步部分仅 0.9–1.5 ms，但其拉起外部 Node.js 进程并完成 `packages/plugin-base/src/host/main.mjs` 启动、内置插件握手直至 `HostState::Ready` 的墙钟耗时达 **771.9–788.0 ms**，是单段跨度最长的环节。
- **优化措施**：当启动命令行不含深链参数（`market_link::find_in_args` 为空）时，将 `plugin_kernel::init` 放入首帧后的后台延迟初始化线程（`fuyu-deferred-startup`），由前端双 `requestAnimationFrame` 后发出的 `notify_island_first_frame` 唤醒（带 **1500 ms** 安全超时兜底）；若通过协议链接启动（如市场安装深链），立即在 `setup` 中同步拉起，保证协议回调零丢失。

### Top 2：Tauri / WebView2 进程初始化与主岛前端模块加载（合计 ~409 ms）

- **分解**：
  - `rust.run_start` → `rust.setup` 开始（Tauri 运行时、单实例插件、WebView2 环境与 `main` 窗口创建）：中位数 **262.8–266.3 ms**。
  - `tauri.conf.json` 中除 `main` 外的全部辅助窗口（`translation`、`clipboard`、`clipboard-preview`、`settings`、`onboarding`、`tray-menu`、`drag-grid`、`taskbar-lyrics`）均已配置 `"create": false`，无多余冷启动窗口创建开销。
  - 主岛前端入口到 `React` 挂载（`frontend.main.script_start` → `frontend.main.react_render`，中位数 **83 ms**）：由以下并行阶段共同决定：
    - `frontend.main.prefetch_todos`：**82.3–85.2 ms**
    - `frontend.main.load_window_services`：**80.7–84.4 ms**
    - `frontend.main.load_window`：**76.5–79.5 ms**
    - `frontend.main.window_font`：**59.8–69.7 ms**
    - `frontend.main.preload_i18n`：**51.0–53.5 ms**
- **优化措施**：在 `src/desktop/ui/main.tsx` 中，主岛窗口启动时立即并行调用 `prepareTodoStore()`（其内部幂等缓存 `prepared ??= run()`），使其 ~82 ms 的 `migrate_todos` IPC 与动态 `import` 模块加载完全重叠，挂载 `TodosGate` 后仅需 **7 ms** 即可渲染主岛内容，不再产生串行瀑布等待。

### Top 3：`settings.json` 跨进程同步（~251–289 ms）与 Rust 后台通知/监听初始化（~66 ms）

- **现象**：
  - 前端 `syncSettingsFile()`（调用 `read_settings_file` IPC 并与 `localStorage` 合并）：中位数 **251.3–288.7 ms**。原实现无论 `localStorage` 是否已有 `fuyu-settings`，均在 `React.createRoot().render()` 之前同步 `await` 等待，直接拉长主岛首帧。
  - Rust `setup()` 内原同步执行 ~20 个后台监听与服务模块初始化（合计 **65–72 ms**），其中 `notifications.init`（`mail`、`qq_notifications`、`wechat_reminders`、`im_sources`、`app_notices`、`notification_diagnostics`）单段就占 **57.4–82.5 ms**（占原 `setup()` 总耗时的 ~80%）。
- **优化措施**：
  - **前端延迟同步**：新增 `shouldDeferSettingsFileSync(windowKind, hasLocalSettings)`，当为主岛且 `localStorage` 已有 `fuyu-settings` 快照时，跳过挂载前阻塞，在首帧后后台执行 `syncSettingsFile()`（首次安装或清空存储时仍同步等待，保证默认配置与迁移不闪烁）。
  - **Rust 分级延迟初始化**：主线程 `setup()` 仅保留首屏刚需（`update_backup`、`system.base_init`、`tray`、`plugin_kernel::builtins`、`coexist`、`island` 主窗口、`todos`、`core_features`），耗时压至 **6.3 ms**；将其余非首屏模块（`sync`、`agent_approval`、`local_api` / `ssh_tunnel` / `cc_connect`、`plugin_kernel`、通知监听家族、媒体/音量/全屏/设备/Agent 状态监听与自启修复）移至 `fuyu-deferred-startup` 线程，在收到主岛首帧信号后执行（最长等待 1500 ms 即自动放行，避免任何前端异常导致后台服务卡死）。

## 5. 后续优化方向（留待后续任务）

本次实测同时暴露了三项值得后续专项跟进的空间（已超出本次低风险延迟初始化范围，未在 D188 中强改）：

1. **`first_frame`（459 ms）→ `island.window_shown`（724 ms）之间约 265 ms 的显示延迟**：主岛在完成 React 首帧后仍需等待若干异步布局测量与 `syncSettingsFile` 附近的状态稳定才调用 `show_island_without_focus`，后续可单独剖析 `IslandApp` 首次 `syncWindowSize` / 显隐触发时机。
2. **主岛前端 chunk 体积**：构建产物中 `useIslandWidgets`（439 kB）与 `IslandApp`（180 kB）在首屏即加载，将展开态重型面板（如音乐/日历/搜索详情）进一步拆离折叠态首帧可再降 JS 解析耗时。
3. **`notifications.init` 内部细拆**：实测该分组在后台仍消耗 57–83 ms（波动 1–115 ms），主要来自初始化时探查本机通知源/邮件状态；已在后台线程不阻塞首帧，后续如做内存与唤醒优化可进一步细化分段。

## 6. E125.1 按窗口/开关懒加载与主岛分块收口后的真实启动回归实测（2026-12-15）

> 对应任务：[E125.1](https://github.com/TixXin/Fuyu/issues/2082)（`agy-e125-1d`）  
> 实测环境：`winrel`（桌面会话 1，通过交互式计划任务 `FuyuAiTestRun` 启动），Windows 11，WebView2 真实进程  
> 对照构建：A = `origin/main`（`bae72692b`，`fuyu-A.exe`，95.71 MB），B = E125.1 分块收口版（`fuyu-B.exe`，95.78 MB）；两者 Rust 源码完全一致，仅替换内嵌生产 `src/desktop/ui/dist/` 并用 `cargo build --bin fuyu --features tauri/custom-protocol` 复用同一 `agents` 目标缓存增量链接。

### 6.1 隔离与采集口径

- 与第 2 节一致：每轮运行均使用独立临时 `FUYU_HOME`、`APPDATA`、`FUYU_DEV_LANE=9`、`FUYU_STARTUP_TRACE=1`，预置 `%APPDATA%\com.tixxin.fuyu.lane-9\dev-copy.json`（`{"credentials":true,"data":true}`）防止拷贝生产数据与凭据；全程未触碰宿主生产浮屿进程与数据，测后删除全部临时目录并核对 `cmdkey /list` 中 `lane-9` 凭据数为 **0**。
- **热启系列**：复用经暖机（B 跑 1 次并停留 6.5 秒确保 `localStorage` 落盘，随后 A 跑 1 次预热系统文件缓存）初始化的隔离 `WEBVIEW2_USER_DATA_FOLDER`，7 轮交替执行 A → B；全部 14 次运行均记录 `frontend.main.sync_settings_file_deferred`（确认 `localStorage` 生效）。
- **冷启系列**：使用另一份已初始化 WebView2 配置文件的隔离目录，每次启动前清空其 `Local Storage\leveldb`（无 `fuyu-builtin-switches-cache` 与 `fuyu-settings`），7 轮交替执行 A → B；全部 14 次运行均记录 `frontend.main.sync_settings_file` 阻塞阶段。
- 每次启动按 `--user-data-dir` 标记精准清理测试专属的 `msedgewebview2.exe` 进程树后再进入下一轮，避免跨轮文件锁与 CPU 干扰。

### 6.2 热启 7 轮交替 A/B 实测（单位：`ms`，自 `rust.run_start` 起算）

| 指标 / 里程碑 | A (`origin/main` `bae72692b`) | B (E125.1 分块收口版) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `frontend.main.script_start` | 487.0 (avg 472.7, 404.0–560.0) | 432.0 (avg 460.9, 422.0–615.0) | -55.0 ms |
| `frontend.main.react_render` | 589.0 (avg 572.4, 490.0–662.0) | 536.0 (avg 571.6, 516.0–747.0) | -53.0 ms |
| **`frontend.main.first_frame`** | **612.0** (avg 613.0, 496.0–688.0) | **575.0** (avg 614.4, 537.0–798.0) | **-37.0 ms (-6.0%)** |
| **`island.window_shown`** | **964.6** (avg 1005.3, 846.8–1381.6) | **774.0** (avg 806.3, 708.4–987.4) | **-190.6 ms (-19.8%)** |
| `frontend.main.data_ready` | 957.0 (avg 952.3, 713.0–1109.0) | 839.0 (avg 881.1, 802.0–1087.0) | -118.0 ms (-12.3%) |
| `frontend.main.preload_builtin_slots`（阶段耗时） | *改前无* | 99.7 (avg 99.3, 83.8–120.2) | 与 `load_window` (94.4 ms) / `load_window_services` (95.7 ms) 并行 |

### 6.3 冷启 7 轮交替 A/B 实测（无 `fuyu-builtin-switches-cache`，单位：`ms`）

| 指标 / 里程碑 | A (`origin/main` `bae72692b`) | B (E125.1 分块收口版) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `frontend.main.script_start` | 430.0 (avg 1438.7*, 423.0–7442.0) | 421.0 (avg 436.4, 398.0–509.0) | -9.0 ms |
| `frontend.main.react_render` | 555.0 (avg 1749.0*, 517.0–8947.0) | 550.0 (avg 553.0, 508.0–638.0) | -5.0 ms |
| **`frontend.main.first_frame`** | **606.0** (avg 1817.1*, 565.0–9035.0) | **590.0** (avg 599.0, 547.0–678.0) | **-16.0 ms (-2.6%)** |
| **`island.window_shown`** | **944.6** (avg 2166.9*, 891.6–9503.9) | **818.5** (avg 832.3, 787.5–940.0) | **-126.1 ms (-13.3%)** |
| `frontend.main.data_ready` | 606.0 (avg 1817.7*, 566.0–9036.0) | 591.0 (avg 599.4, 548.0–679.0) | -15.0 ms (-2.5%) |
| `frontend.main.preload_builtin_slots`（阶段耗时） | *改前无* | 95.0 (avg 100.7, 83.1–122.8) | 与 `sync_settings_file` (101.7 ms) / `load_window_services` (100.0 ms) 并行 |

> `*` 冷启第 7 轮 A 组出现 1 次系统调度尖峰（`script_start=7442 ms`）拉高 A 组均值；中位数不受离群点影响。即便剔除该轮后，6 轮 A 组均值（`first_frame 609.0 ms`、`island.window_shown 943.7 ms`）仍慢于 B 组 7 轮均值（`599.0 ms` / `832.3 ms`）。

### 6.4 结论与分析

- **主岛首帧不变慢且小幅提速**：将默认开启的岛插槽合并进 `virtual:fuyu-island-default` 并将纯叶子图标/工具模块收拢后，主岛首帧前 JS 请求数从 491 压回 **213**（低于改前 219），WebView2 上 `preload_builtin_slots`（95–100 ms）与 `load_window` / `load_window_services` / `sync_settings_file` 完全重叠，不增加关键路径长度；热启 `first_frame` 中位数快 **37.0 ms**，冷启快 **16.0 ms**。
- **`island.window_shown` 显著提前（-190.6 ms 热启 / -126.1 ms 冷启）**：跳过全部 10 个 `defaultOff` 功能与未展开的 `widget.tsx` 挂载计算后，主岛首帧后到首次布局稳定并调用 `show_island_without_focus` 的时间明显缩短（第 5 节指出的 `first_frame → window_shown` 间隙由 ~340–353 ms 降至 ~199–229 ms）。
- macOS WKWebView 本轮未测，列入真机抽查清单。
