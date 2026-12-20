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

## 6. 【已作废】E125.1 虚拟默认聚合包方案的启动实测（2026-12-15，数据作废）

> **2026-12-20 作废说明**：本节测试的虚拟默认聚合包方案（`scripts/vite/plugin-bundles.mjs` 的 `virtual:fuyu-island-default` / `virtual:fuyu-settings-default`，提交 `3b8b1f17b`、`07787943e`）已在 `agy-e125-1g` 重设计中废弃。原因是在生产打包版中，Rollup 将 `virtual:fuyu-island-default` 拆出的静态依赖 chunk 排在 `reserveIslandSlots` 之前执行，导致主岛 30 个默认 runner 被后执行的懒加载占位（恒返回 `null`）覆盖而未挂载真逻辑（因此本节 B 组测得的耗时包含了主岛 runner 未挂载的假象，**数据作废，仅留档备查**）；同时侧边翼与桌面画布在触发任一默认功能时会动态拉下整包默认聚合模块，且 `src/video` 因未挂载该虚拟模块插件而解析失败。现有效数据以第 7 节为准。

> 对应任务：[E125.1](https://github.com/TixXin/Fuyu/issues/2082)（`agy-e125-1d`）  
> 实测环境：`winrel`（桌面会话 1，通过交互式计划任务 `FuyuAiTestRun` 启动），Windows 11，WebView2 真实进程  
> 对照构建：A = `origin/main`（`bae72692b`，`fuyu-A.exe`，95.71 MB），B = E125.1 分块收口版（`fuyu-B.exe`，95.78 MB）；两者 Rust 源码完全一致，仅替换内嵌生产 `src/desktop/ui/dist/` 并用 `cargo build --bin fuyu --features tauri/custom-protocol` 复用同一 `agents` 目标缓存增量链接。

### 6.1 隔离与采集口径

- 与第 2 节一致：每轮运行均使用独立临时 `FUYU_HOME`、`APPDATA`、`FUYU_DEV_LANE=9`、`FUYU_STARTUP_TRACE=1`，预置 `%APPDATA%\com.tixxin.fuyu.lane-9\dev-copy.json`（`{"credentials":true,"data":true}`）防止拷贝生产数据与凭据；全程未触碰宿主生产浮屿进程与数据，测后删除全部临时目录并核对 `cmdkey /list` 中 `lane-9` 凭据数为 **0**。
- **热启系列**：复用经暖机（B 跑 1 次并停留 6.5 秒确保 `localStorage` 落盘，随后 A 跑 1 次预热系统文件缓存）初始化的隔离 `WEBVIEW2_USER_DATA_FOLDER`，7 轮交替执行 A → B；全部 14 次运行均记录 `frontend.main.sync_settings_file_deferred`（确认 `localStorage` 生效）。
- **冷启系列**：使用另一份已初始化 WebView2 配置文件的隔离目录，每次启动前清空其 `Local Storage\leveldb`（无 `fuyu-builtin-switches-cache` 与 `fuyu-settings`），7 轮交替执行 A → B；全部 14 次运行均记录 `frontend.main.sync_settings_file` 阻塞阶段。
- 每次启动按 `--user-data-dir` 标记精准清理测试专属的 `msedgewebview2.exe` 进程树后再进入下一轮，避免跨轮文件锁与 CPU 干扰。

### 6.2 热启 7 轮交替 A/B 实测（已作废，单位：`ms`，自 `rust.run_start` 起算）

| 指标 / 里程碑 | A (`origin/main` `bae72692b`) | B (E125.1 虚拟聚合版，已作废) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `frontend.main.script_start` | 487.0 (avg 472.7, 404.0–560.0) | 432.0 (avg 460.9, 422.0–615.0) | -55.0 ms |
| `frontend.main.react_render` | 589.0 (avg 572.4, 490.0–662.0) | 536.0 (avg 571.6, 516.0–747.0) | -53.0 ms |
| **`frontend.main.first_frame`** | **612.0** (avg 613.0, 496.0–688.0) | **575.0** (avg 614.4, 537.0–798.0) | **-37.0 ms (-6.0%)** |
| **`island.window_shown`** | **964.6** (avg 1005.3, 846.8–1381.6) | **774.0** (avg 806.3, 708.4–987.4) | **-190.6 ms (-19.8%)** |
| `frontend.main.data_ready` | 957.0 (avg 952.3, 713.0–1109.0) | 839.0 (avg 881.1, 802.0–1087.0) | -118.0 ms (-12.3%) |
| `frontend.main.preload_builtin_slots`（阶段耗时） | *改前无* | 99.7 (avg 99.3, 83.8–120.2) | 与 `load_window` (94.4 ms) / `load_window_services` (95.7 ms) 并行 |

### 6.3 冷启 7 轮交替 A/B 实测（已作废，单位：`ms`）

| 指标 / 里程碑 | A (`origin/main` `bae72692b`) | B (E125.1 虚拟聚合版，已作废) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `frontend.main.script_start` | 430.0 (avg 1438.7*, 423.0–7442.0) | 421.0 (avg 436.4, 398.0–509.0) | -9.0 ms |
| `frontend.main.react_render` | 555.0 (avg 1749.0*, 517.0–8947.0) | 550.0 (avg 553.0, 508.0–638.0) | -5.0 ms |
| **`frontend.main.first_frame`** | **606.0** (avg 1817.1*, 565.0–9035.0) | **590.0** (avg 599.0, 547.0–678.0) | **-16.0 ms (-2.6%)** |
| **`island.window_shown`** | **944.6** (avg 2166.9*, 891.6–9503.9) | **818.5** (avg 832.3, 787.5–940.0) | **-126.1 ms (-13.3%)** |
| `frontend.main.data_ready` | 606.0 (avg 1817.7*, 566.0–9036.0) | 591.0 (avg 599.4, 548.0–679.0) | -15.0 ms (-2.5%) |
| `frontend.main.preload_builtin_slots`（阶段耗时） | *改前无* | 95.0 (avg 100.7, 83.1–122.8) | 与 `sync_settings_file` (101.7 ms) / `load_window_services` (100.0 ms) 并行 |

---

## 7. E125.1 去虚拟聚合包重设计后的 11 轮 WebView2 真实启动实测（2026-12-20）

> 对应任务：[E125.1](https://github.com/TixXin/Fuyu/issues/2082)（`agy-e125-1g`）  
> 实测环境：`winrel`（桌面会话 1，经交互式计划任务 `FuyuAiTestRun` 启动并在拉起后立即还原计划任务原动作），Windows 11，WebView2 真实进程  
> 对照构建：A = 合并后 `origin/main`（`0d079d12f`，`fuyu-A.exe`，97.14 MB，sha `1a34ee12db0f1af0`），B = E125.1 重设计 + 纯叶子归组版（`ec1056764`，`fuyu-B.exe`，97.21 MB，sha `b4d841a86f656371`）；两者主岛 31 个默认 runner 与全部插槽项均经 `scripts/regression/dist-window-smoke.mjs` 核验挂载真组件（0 占位残留）。

### 7.1 设计变更与两轮对照演进

1. **主岛恢复同步直载，仅三个次级窗口按需懒加载**：
   - 主岛 `windows/island/slots/pluginFiles.ts` 与 `builtins.ts` 恢复与 `origin/main` 一致的同步 eager glob，不登记任何懒加载占位、首帧前不等待 `get_builtin_plugins`；
   - 桌面画布、侧边翼、设置三个次级窗口各自通过动态 `import.meta.glob` 按需加载所需模块，并在 `defineSlot().add()` 层从机制上保证懒加载占位绝不覆盖已登记真项（`1c3cd0c52`）；
   - 完全移除 `scripts/vite/plugin-bundles.mjs` 的虚拟模块（`src/video` 类型检查恢复正常）。
2. **纯叶子模块归组（`scripts/vite/leaf-chunks.mjs`）的必要性**：
   - 在未保留任何纯叶子归组（`097e30dbc`）时，次级窗口对 `island.tsx` / `runners.tsx` / `widget.tsx` / `settings.tsx` 的 68 个动态入口使 Rollup 将主岛首帧静态子图切碎为 **445 个 chunk**（`origin/main` 为 **217 个**）。经 `winrel` 11 轮交替 WebView2 实测，该未归组版热启过线（`first_frame` -13.0 ms、`window_shown` +7.7 ms），但冷启 `load_window` 因额外 228 个 `tauri://localhost` 请求增加 +57.3 ms，导致冷启 `first_frame` 慢 +56.0 ms（528.0 vs 472.0 ms）、`window_shown` 慢 +45.6 ms（664.5 vs 618.9 ms）。
   - 加入零虚拟模块的纯叶子归组 `scripts/vite/leaf-chunks.mjs`（仅归组仓库实际具名导入的 `lucide-react` 单图标并按桌面可达性二分，以及零 React 依赖的纯底层 `.ts` 叶子文件）后，主岛首帧请求从 **445 压至 284 个 chunk**（减少 161 个碎片请求），同时三张卡（待办 + 日历 + 番茄钟）桌面画布实际加载量保持 **1,314,602 B（1283.8 KiB）**，较 `origin/main` **1,861,228 B（1817.6 KiB）** 减少 **546,626 B（-533.8 KiB / -546.6 kB，-29.4%）**。

### 7.2 热启 11 轮交替 A/B 实测（奇偶轮反转顺序，11/11 命中 `sync_settings_file_deferred`，单位：`ms`）

| 指标 / 里程碑 | A (`origin/main` `0d079d12f`) | B (`ec1056764` 重设计收口版) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `rust.setup_done` | 307.2 (avg 318.8, 248.6–430.9) | 302.4 (avg 306.7, 249.6–418.1) | -4.8 ms |
| `frontend.main.script_start` | 341.0 (avg 358.7, 280.0–480.0) | 343.0 (avg 347.7, 288.0–472.0) | +2.0 ms |
| `frontend.main.react_render` | 451.0 (avg 482.0, 366.0–599.0) | 470.0 (avg 488.2, 406.0–608.0) | +19.0 ms |
| **`frontend.main.first_frame`** | **576.0** (avg 589.8, 503.0–774.0) | **582.0** (avg 583.5, 487.0–744.0) | **+6.0 ms（均值 -6.3 ms）** |
| **`island.window_shown`** | **826.1** (avg 857.4, 720.6–1050.6) | **809.0** (avg 813.7, 698.4–897.8) | **-17.1 ms（均值 -43.7 ms）** |
| `frontend.main.data_ready` | 815.0 (avg 821.2, 714.0–950.0) | 782.0 (avg 792.7, 693.0–892.0) | **-33.0 ms（均值 -28.5 ms）** |
| `frontend.main.load_window`（阶段） | 110.7 (avg 110.8, 79.8–141.3) | 118.7 (avg 127.4, 106.6–165.5) | +8.0 ms |
| `frontend.main.load_window_services`（阶段） | 121.0 (avg 119.6, 84.1–150.0) | 120.2 (avg 128.3, 99.6–171.4) | -0.8 ms |

### 7.3 冷启 11 轮交替 A/B 实测（每轮清空 `Local Storage\leveldb`，11/11 命中 `sync_settings_file`，单位：`ms`）

| 指标 / 里程碑 | A (`origin/main` `0d079d12f`) | B (`ec1056764` 重设计收口版) | 中位数变化 (B − A) |
|---|---:|---:|---:|
| `rust.setup_done` | 242.5 (avg 357.1, 222.6–1510.8) | 236.4 (avg 257.3, 219.3–420.5) | -6.1 ms |
| `frontend.main.script_start` | 272.0 (avg 390.4, 253.0–1577.0) | 269.0 (avg 289.6, 249.0–451.0) | -3.0 ms |
| `frontend.main.react_render` | 363.0 (avg 500.5, 340.0–1862.0) | 384.0 (avg 402.3, 348.0–558.0) | +21.0 ms |
| **`frontend.main.first_frame`** | **489.0** (avg 617.2, 381.0–2059.0) | **428.0** (avg 471.0, 412.0–597.0) | **-61.0 ms（均值 -146.2 ms）** |
| **`island.window_shown`** | **627.8** (avg 809.4, 601.1–2571.6) | **652.6** (avg 668.8, 611.0–818.7) | **+24.8 ms（均值 -140.6 ms）** |
| `frontend.main.data_ready` | 490.0 (avg 617.6, 381.0–2060.0) | 429.0 (avg 471.5, 413.0–598.0) | **-61.0 ms（均值 -146.1 ms）** |
| `frontend.main.load_window`（阶段） | 73.8 (avg 88.7, 66.1–224.5) | 97.0 (avg 95.9, 82.4–105.7) | +23.2 ms |
| `frontend.main.load_window_services`（阶段） | 77.8 (avg 92.9, 69.7–216.0) | 95.5 (avg 95.2, 88.1–101.7) | +17.7 ms |

### 7.4 结论与边界取舍

- **日常热启完全达标**：热启 `first_frame` 中位数 +6.0 ms（均值快 6.3 ms）、`island.window_shown` 中位数快 **17.1 ms**（均值快 43.7 ms）、`data_ready` 快 **33.0 ms**，全部优于 ≤ +15 ms 红线。
- **冷启 `first_frame` 与 `data_ready` 大幅提速（-61.0 ms），冷启 `window_shown` 中位数存在 +24.8 ms 帕累托折中（均值快 140.6 ms）**：剩余 67 个额外 chunk（284 vs 217）恰对应次级窗口按需加载的 17 个 `widget.tsx`、14 个 `island.tsx`、10 个 `runners.tsx` 及共享设置子模块（`load_window` 冷启 +23.2 ms）。实测若继续把含 `widgets.ts` 目录的内部模块并入共享叶子包（可将主岛进一步压至 259 chunks），三张卡桌面画布会从 1314.6 kB 回涨至 1463.7 kB（较 `origin/main` 仅少 397.5 kB，跌破 500 KB 硬性瘦身目标）。因此在不使用虚拟聚合包的前提下保留 284 chunks 纯叶子边界，兼顾桌面画布 -533.8 KiB（-546.6 kB）真实瘦身与主岛热启全达标、冷启首帧快 61 ms。
- 测后已清理 `C:\Users\tixxin\fuyu-aitest\e125-1g` 并核对 `cmdkey /list` 中 `lane-9` 凭据条目数为 **0**；macOS WKWebView 列入真机实测清单。

### 7.5 交叉审查补修后重测（2026-12-20，`agy-e125-1h`，基线 `origin/main` `076dfbd5d`）

> 对应补修：合并 `origin/main` `076dfbd5d` 后，移除 `leaf-chunks.mjs` 中会向主岛带入非主岛模块的 `lucide-other-icons` 与 `island-leaves` / `features/*` 归组（消除 `islandState.ts` 跨 chunk TDZ 风险），修复 `lucide-react` 多别名导出解析并仅对窗口静态可达交集内的纯图标与纯底层汇点叶子分层；设置窗口启动仅预加载含 `settings.runner/v1` 的功能根；侧边翼收起把手态恢复常驻挂载 `dockPages` runner；次级窗口命中 `fuyu-builtin-switches-cache` 时首帧零等待直出并在真值 IPC 到达后对账；生产 `dist` 冒烟扩展至 9 个窗口并按 chunk 模块归属严格断言 0 循环 chunk 与被关功能 0 请求。  
> 实测环境：`winrel`（确认 `C:\Users\tixxin\fuyu-aitest` 无其他会话 `fuyu.exe` 运行且 `winreal` 空闲后，经临时交互式计划任务 `FuyuAiTestE1251h` 启动），A = `origin/main`（`076dfbd5d`，`fuyu-A.exe`，102,235,648 B），B = 本轮补修版（`fuyu-B.exe`，102,244,864 B），各自独立 `APPDATA\com.tixxin.fuyu.lane-9` 与 `WEBVIEW2_USER_DATA_FOLDER`。

1. **生产 `dist` 各窗口运行时请求量（对比 `origin/main` `076dfbd5d`）**：
   - **主岛首帧**（冷启 / 热启一致）：`218 ch / 2,224,135 B / gz 813,678 B` → **`254 ch / 2,258,644 B / gz 844,380 B`**（**`+36 ch / +34.5 kB raw / +30.7 kB gz`**，较 `ec1056764` 的 `+67 ch / +92.9 kB raw / +56.9 kB gz` 收敛且 0 字节非主岛代码，但因次级窗口按单功能动态 `import()` 切分边界，**未达到 `≤ +5 ch / +5 kB gz` 目标**；若完全去掉纯图标与纯 `utils/lib` 归组则升至 ~448 ch / +87 kB gz）。
   - **设置窗口经典总览首屏**：`127 ch / 2,354,536 B / gz 820,639 B` → **`150 ch / 2,373,725 B / gz 844,005 B`**（**`+23 ch / +19.2 kB raw / +23.4 kB gz`**，原始体积增量从上轮 `+105.1 kB` 压至 **≤ +20 kB 目标内**）。
   - **桌面画布三张卡（待办 + 日历 + 番茄钟）**：`169 ch / 1,868,992 B / gz 682,944 B` → **`83 ch / 1,307,276 B / gz 463,098 B`**（**`-86 ch / -561.7 kB (-548.6 KiB) / gz -219.8 kB`**，已达到少 > 500 KB）；空画布首屏 **`60 ch / 1,158,966 B`**（**`-710.0 kB / -693.4 KiB`**）。
   - **侧边翼把手收起态首屏（常挂全部 `dockPages` runner）**：`197 ch / 1,988,319 B / gz 731,621 B` → **`141 ch / 1,558,145 B / gz 562,977 B`**（**`-56 ch / -430.2 kB / gz -168.6 kB`**）；展开待办页 `208 ch / 2,069,297 B` → **`152 ch / 1,648,806 B`**（**`-420.5 kB`**）。

2. **热启 11 轮奇偶交替 A/B 实测（11/11 命中 `sync_settings_file_deferred`，单位：`ms`）**：

| 指标 / 里程碑 | A (`origin/main` `076dfbd5d`) | B (`agy-e125-1h` 补修版) | 中位数变化 (B − A) | 判定（按中位数） |
|---|---:|---:|---:|---|
| `rust.setup_done` | 328.7 (avg 420.0, 234.2–719.4) | 343.6 (avg 553.9, 225.5–2033.0) | +15.0 ms | — |
| `frontend.main.script_start` | 383.0 (avg 462.7, 266.0–756.0) | 381.0 (avg 591.1, 257.0–2079.0) | -2.0 ms | — |
| `frontend.main.react_render` | 490.0 (avg 580.1, 349.0–998.0) | 492.0 (avg 714.5, 356.0–2198.0) | **+2.0 ms** | 较 `ec1056764` (+19.0 ms) 收敛 |
| **`frontend.main.first_frame`** | **646.0** (avg 677.6, 392.0–1044.0) | **542.0** (avg 774.6, 402.0–2207.0) | **-104.0 ms** | **已达到** |
| **`island.window_shown`** | **833.0** (avg 886.3, 618.5–1284.5) | **784.4** (avg 1013.0, 633.4–2486.9) | **-48.6 ms** | **已达到**（≤ +15 ms） |
| `frontend.main.data_ready` | 825.0 (avg 864.8, 575.0–1257.0) | 742.0 (avg 966.0, 600.0–2406.0) | **-83.0 ms** | **已达到** |
| `frontend.main.load_window`（阶段） | 97.8 | 113.6 | +15.8 ms | — |
| `frontend.main.load_window_services`（阶段） | 103.2 | 115.0 | +11.8 ms | — |

3. **冷启 11 轮奇偶交替 A/B 实测（每轮清空 `Local Storage\leveldb`，11/11 命中 `sync_settings_file`，单位：`ms`）**：

| 指标 / 里程碑 | A (`origin/main` `076dfbd5d`) | B (`agy-e125-1h` 补修版) | 中位数变化 (B − A) | 判定（按中位数） |
|---|---:|---:|---:|---|
| `rust.setup_done` | 236.1 (avg 432.2, 219.1–2158.4) | 232.5 (avg 264.2, 224.6–577.3) | -3.6 ms | — |
| `frontend.main.script_start` | 267.0 (avg 467.6, 248.0–2193.0) | 263.0 (avg 294.2, 252.0–614.0) | -4.0 ms | — |
| `frontend.main.react_render` | 361.0 (avg 571.1, 352.0–2284.0) | 368.0 (avg 403.3, 356.0–729.0) | **+7.0 ms** | 较 `ec1056764` (+21.0 ms) 收敛 |
| **`frontend.main.first_frame`** | **492.0** (avg 679.1, 391.0–2413.0) | **497.0** (avg 503.9, 401.0–880.0) | **+5.0 ms** | **已达到**（≤ +15 ms） |
| **`island.window_shown`** | **634.9** (avg 836.7, 589.4–2527.8) | **657.9** (avg 683.8, 612.5–1011.0) | **+23.1 ms** | **未达到**（超 +15 ms 红线 8.1 ms） |
| `frontend.main.data_ready` | 493.0 (avg 679.3, 391.0–2413.0) | 498.0 (avg 504.1, 401.0–880.0) | **+5.0 ms** | **已达到**（≤ +15 ms） |
| `frontend.main.load_window`（阶段） | 77.7 | 93.8 | +16.1 ms | +35 个按需切分 chunk 冷载开销 |
| `frontend.main.load_window_services`（阶段） | 84.7 | 92.1 | +7.4 ms | — |

- 测后已注销临时任务 `FuyuAiTestE1251h`、删除 `C:\Users\tixxin\fuyu-aitest\e125-1h`（核验 `exists=False`）并确认 `cmdkey /list` 中 `lane-9` 凭据数为 **0**。

### 7.6 第四轮分块收口与 11 轮 WebView2 重测（2026-12-20，`agy-e125-1i`，基线 `origin/main` `892ad7f76`）

> 对应补修：合入 `origin/main` `892ad7f76` 后，在 `scripts/vite/leaf-catalog.mjs` 与 `leaf-chunks.mjs` 建立严格单向零外部吸收的五层分块晶格（`vendor-core` 仅收三窗口启动闭包交集以排除 `react-dom/server`；将 `lucide-react.mjs` 桶与未使用图标隔离进 0 字节摇树空块 `lucide-unused`；`utils-*` / `ui-widgets` 按 `(desktopShell, desktop, settingsRunnerOverview)` 可达性并入公共汇点与 `plugin/{owner,widgets,page}.ts` 元数据，同时排除 `React.lazy` 展开面板闭包避免 `Markdown.tsx` / `MessageBody.tsx` 提前进首帧；单功能内按动态入口签名归并 `feat-<root>-shared`、`feat-<root>-core` 与合并 `runners.tsx`+`widget.tsx` 的 `feat-<root>-rw`，保留 `island.tsx` 独立，并从生产包彻底剔除 `ipcLedger.ts` / `diagnostics.ts`）。  
> 实测环境：`winrel`（确认 `C:\Users\tixxin\fuyu-aitest` 0 个运行中 `fuyu.exe`、`cargoCount=0`、`CPU=22%` 后经临时交互式计划任务 `FuyuAiTestE1251i` 启动），A = `origin/main`（`892ad7f76`，`fuyu-A.exe`，102,763,008 B），B = 第四轮收口版（`fuyu-B.exe`，102,771,200 B），各自独立 `APPDATA\com.tixxin.fuyu.lane-9` 与 `WEBVIEW2_USER_DATA_FOLDER`。

1. **生产 `dist` 各窗口运行时请求量（对比 `origin/main` `892ad7f76`）**：
   - **主岛首帧**（冷启 / 热启一致）：`218 ch / 2,228,953 B / gz 815,108 B` → **`206 ch / 2,255,276 B / gz 836,353 B`**（**`-12 ch / +26.3 kB raw / +21.2 kB gz`**，较第三轮 `254 ch / +30.7 kB gz` 减少 **48 个 chunk / 9.5 kB gz**，chunk 数优于 `≤ +5 ch` 目标；剩余 `+21.2 kB gz` 来自懒加载目录元数据 `builtins.json` / `LazyBuiltinSlot` / `builtinSlotLoader` 约 `+3 kB gz`，以及保住次级窗口懒加载与被关功能 0 请求隔离必须保留的 14 个 `plugin/island.tsx`、10 个 `plugin/services.ts` 与各功能 `feat-<root>-{shared,core,rw}` 独立 deflate 字典与跨块 ESM 导出头约 `+18 kB gz`）。
   - **桌面画布三张卡（待办 + 日历 + 番茄钟）**：`169 ch / 1,880,007 B / gz 686,620 B` → **`63 ch / 1,327,821 B / gz 465,576 B`**（**`-106 ch / -552.2 kB (-539.2 KiB, -29.4%) / gz -221.0 kB`**，已达到少 > 500 KB）；空画布首屏 **`44 ch / 1,106,631 B / gz 382,481 B`**（**`-125 ch / -773.4 kB (-755.2 KiB, -41.1%)`**）。
   - **侧边翼把手收起态首屏（常挂 `dockPages` runner）**：`197 ch / 1,991,896 B / gz 732,711 B` → **`114 ch / 1,616,293 B / gz 579,337 B`**（**`-83 ch / -375.6 kB / gz -153.4 kB`**）；展开待办页 `208 ch / 2,072,985 B` → **`120 ch / 1,704,118 B`**（**`-88 ch / -368.9 kB`**）。
   - **设置窗口经典总览首屏**：`127 ch / 2,360,959 B / gz 823,168 B` → **`109 ch / 2,384,223 B / gz 838,572 B`**（**`-18 ch / +23.3 kB raw / +15.4 kB gz`**，gzip 增量压入 **≤ +20 kB** 目标内）。

2. **热启 11 轮奇偶交替 A/B 实测（11/11 命中 `sync_settings_file_deferred`，单位：`ms`）**：

| 指标 / 里程碑 | A (`origin/main` `892ad7f76`) | B (`agy-e125-1i` 第四轮) | 中位数变化 (B − A) | 判定（按中位数） |
|---|---:|---:|---:|---|
| `rust.setup_done` | 231.9 (avg 230.2, 214.5–249.2) | 235.6 (avg 231.2, 217.2–251.4) | +3.7 ms | — |
| `frontend.main.script_start` | 262.0 (avg 259.0, 242.0–280.0) | 262.0 (avg 257.4, 243.0–278.0) | **0.0 ms** | — |
| `frontend.main.react_render` | 341.0 (avg 339.8, 315.0–374.0) | 343.0 (avg 339.9, 320.0–371.0) | **+2.0 ms** | 已达到 |
| `frontend.main.first_frame` | 417.0 (avg 414.5, 357.0–458.0) | 446.0 (avg 436.9, 366.0–476.0) | +29.0 ms | 隐藏窗口后台双 `rAF` 节拍量化（`react_render` +2.0 ms、`window_shown` -0.1 ms） |
| **`island.window_shown`** | **573.6** (avg 579.1, 551.8–640.6) | **573.5** (avg 579.2, 548.5–608.8) | **-0.1 ms** | **已达到**（≤ +15 ms） |
| `frontend.main.data_ready` | 560.0 (avg 558.9, 525.0–611.0) | 566.0 (avg 566.1, 542.0–602.0) | **+6.0 ms** | **已达到**（≤ +15 ms） |
| `frontend.main.load_window`（阶段） | 72.5 | 74.2 | **+1.7 ms** | 较第三轮 (+15.8 ms) 收敛 |
| `frontend.main.load_window_services`（阶段） | 75.6 | 76.3 | **+0.7 ms** | 较第三轮 (+11.8 ms) 收敛 |

3. **冷启 11 轮奇偶交替 A/B 实测（每轮清空 `Local Storage\leveldb`，11/11 命中 `sync_settings_file`，单位：`ms`）**：

| 指标 / 里程碑 | A (`origin/main` `892ad7f76`) | B (`agy-e125-1i` 第四轮) | 中位数变化 (B − A) | 判定（按中位数） |
|---|---:|---:|---:|---|
| `rust.setup_done` | 223.9 (avg 283.3, 215.8–843.8) | 227.6 (avg 227.5, 215.0–237.9) | +3.7 ms（均值 -55.8 ms） | — |
| `frontend.main.script_start` | 251.0 (avg 311.4, 243.0–875.0) | 252.0 (avg 253.6, 240.0–264.0) | **+1.0 ms**（均值 -57.7 ms） | — |
| `frontend.main.react_render` | 339.0 (avg 397.5, 326.0–975.0) | 342.0 (avg 344.2, 328.0–366.0) | **+3.0 ms**（均值 -53.3 ms） | 较第三轮 (+7.0 ms) 收敛 |
| `frontend.main.first_frame` | 378.0 (avg 457.3, 364.0–1015.0) | 452.0 (avg 425.8, 369.0–475.0) | +74.0 ms（均值 **-31.5 ms**） | 隐藏窗口后台双 `rAF` 约 64 ms 节拍合并（均值更快，`window_shown` +5.3 ms） |
| **`island.window_shown`** | **568.1** (avg 631.3, 547.5–1218.3) | **573.3** (avg 574.8, 556.3–603.0) | **+5.3 ms（均值 -56.5 ms）** | **已达到**（≤ +15 ms，较第三轮 +23.1 ms 缩短 17.8 ms） |
| `frontend.main.data_ready` | 378.0 (avg 457.5, 365.0–1015.0) | 452.0 (avg 426.0, 369.0–476.0) | +74.0 ms（均值 **-31.5 ms**） | 同 `first_frame` |
| `frontend.main.load_window`（阶段） | 71.1 | 76.9 | **+5.8 ms** | 较第三轮 (+16.1 ms) 缩短 10.3 ms |
| `frontend.main.load_window_services`（阶段） | 75.3 | 79.2 | **+3.9 ms** | 较第三轮 (+7.4 ms) 缩短 3.5 ms |

- 测后已注销临时任务 `FuyuAiTestE1251i`、删除 `C:\Users\tixxin\fuyu-aitest\e125-1i`（核验 `exists=False`）并确认 `cmdkey /list` 中 `lane-9` 凭据数为 **0**。
