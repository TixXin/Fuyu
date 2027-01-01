---
name: fuyu-memory
description: For the Tauri version in src/desktop/ (the pure Rust src/fuyu/ uses fuyu-next-memory). ALWAYS invoke BEFORE adding something to Fuyu that stays resident - a new WebView window or one that is kept hidden instead of destroyed, a background thread or poll loop, a setInterval that keeps running while its window is hidden, a high-frequency emit, a long-lived child process, or a cache with no cap - including a small change to how an existing window is hidden or destroyed. Also ALWAYS invoke BEFORE measuring or explaining Fuyu's memory use or judging whether a number is normal. Do NOT invoke for CPU-only tuning of a one-off action, promo videos, or the website. 触发：内存占用高、内存涨、吃内存、占用多少正常、量一下内存、内存监控里的数、WebView2 进程太多、新加个窗口、窗口隐藏还是销毁、空闲销毁、预热窗口、常驻、加个轮询、加个定时器、后台线程、起个子进程、插件宿主内存、泄漏。
---

# 让浮屿少占内存

背景、实测数字和外部资料在 `docs/research/platform/memory-and-performance.md`（新的一节在最前）、`docs/investigations/performance/memory-long-run.md`、`docs/investigations/macos/macos-memory.md`，这里只排做法和坑。

做完的标准：新加的常驻东西在用户看不见时不再占页面进程或空转；量出来的数字是正式构建、按进程类型拆开的，并写明设置窗口开没开。最常漏的是新窗口没有空闲回收、隐藏时没接上内存策略。

## 内存在哪

Rust 主进程只占一小部分（Windows 约 35–65 MB，Mac 约 90 MB）。大头是 WebView：Windows 上每个页面一个渲染进程（几十到一百多 MB），再加 GPU 进程（稳态约 150 MB，会跳到几百 MB）；Mac 上每个 WKWebView 一个 WebContent 进程。其次是插件宿主 node（几十 MB，随已装插件数涨）。所以**多开一个常驻页面，比 Rust 里任何优化都贵**。

## 加窗口

1. **按需创建，不在启动时建**：在 `src/desktop/tauri/tauri.conf.json` 里设 `create: false`，用到时 `WebviewWindowBuilder::from_config` 建。只有主岛启动就建；Windows 的剪贴板弹窗是为了 Win+V 秒开才预热（用户定，有设置开关）。
2. **隐藏后空闲销毁**：照 `src/desktop/tauri/src/translation/background.rs` 的 `IDLE_DESTROY_DELAY` 和 `IDLE_GENERATION` 写，隐藏时记一代、几分钟后同一代还没被重新打开就 `destroy()`。现有的翻译 3 分钟、剪贴板弹窗 3 分钟、预览和托盘卡片 2 分钟，新窗口照这个量级取。快捷键唤起、对延迟敏感的才常驻，常驻也要接下一步。给已有窗口加空闲销毁时：
   - 先把这个窗口所有「看不见」的路径列全（用户关、`CloseRequested` 里 `prevent_close` 后 `hide`、全屏或静默时隐藏、Mac 的面板隐藏），每条都要排上销毁，重新显示的每条路径都要取消。
   - 按 label 找窗口的命令（显示、聚焦、发页面事件）现在找不到窗口多半静默返回 `Ok`，销毁后就成了点不开；改成找不到就重建，重建要用保留下来的状态（几何、当前页），所以空闲销毁只销毁窗口，不走会清状态的那条销毁函数。
   - Mac 上做成面板的窗口，销毁时同时调 `src/desktop/tauri/src/macos/island_panel.rs` 的 `forget_panel`，不然下次建同名窗口拿到的是旧面板。
3. **隐藏时接上内存策略**：在 `src/desktop/tauri/src/webview_memory.rs` 里，常驻隐藏的窗口加进 `is_target`（隐藏后降内存档位，用各模块导出的 label 常量，没有就先导出一个，同文件测试补断言），隐藏时调 `hidden_auxiliary`（隐藏久了挂起）。`IsVisible` 同步已经对所有窗口生效，不用另接：Tauri 的 `hide()` 本身不告诉 WebView2 页面看不见，不同步的话隐藏页面里的 rAF 和动画照满帧跑。
4. **不给窗口单独的数据目录或浏览器参数**：参数或数据目录不同就会多出一整组 WebView2 进程（浏览器、GPU、工具进程各一份）；全局参数在 `src/desktop/tauri/src/webview_gpu.rs`。
5. 窗口 label 和 `?window=` 是对外契约，改名按根 `AGENTS.md`「对外契约」。

## 加定时器、轮询、事件

- **前端定时器用 `src/desktop/ui/lib/useVisibilityInterval.ts`**，不直接 `setInterval`：页面隐藏时停。主岛一直显示，挂起管不到它，主岛上的定时器尤其要克制，收起时用不到的面板不挂载。
- **Rust 往前端 `emit` 只在内容变了时发**：每发一个内容不同的事件，WebView 里就留下一段收不回的脚本（tauri#12724，未修），曾让主进程每小时涨 26 MB。高频数据让前端按需 `invoke` 拉取。
- **大数据不走 JSON 或 base64**：图片、截图走自定义协议（照剪贴板的 `clipboard_history::image_protocol`），JSON 往返和 data URL 会在 JS 字符串和解码位图里各占一份。
- **轮询能换成系统事件就换**（媒体、音量、设备变化都有事件）；Windows 上不要每次轮询新建线程或重建 COM 对象。
- **全局表和缓存设上限或淘汰**：常驻进程里没上限的 `static` 表会一直涨，曾有会话缓存因为路径判断永远不淘汰。

## 起子进程

- 子进程必须跟着浮屿退出：Windows 用 `src/desktop/tauri/crates/fuyu-platform/src/win32/job.rs` 的 job 对象；Mac 照 `src/desktop/tauri/crates/fuyu-kernel/src/media_control/adapter_macos.rs`，靠 stdin 管道断开来收尾，直接 kill 中间那层 shell 会留下孤儿。
- 能在 Rust 里调的系统接口不要常驻一个 PowerShell，一个空 PowerShell 就六十多 MB。
- 插件宿主的堆上限在 `src/desktop/tauri/src/plugin_kernel/mod.rs`（semi-space 2 MB，old space 默认 192 MB）。不要为了隔离或计量改成每个插件一个进程：每个 Node 进程空载就 10–30 MB。

## Mac 专属

- 后台线程里调 AppKit / Foundation，每一轮外面包 `objc2::rc::autoreleasepool`：长期运行的线程不排空系统给的兜底 pool，对象会一直留着，曾积到几千个、主进程几百 MB。
- 几十 MB 的临时缓冲（整屏画面这类）用 `src/desktop/tauri/crates/fuyu-platform/src/macos/page_buffer.rs` 的 `PageBuffer`，不用 `Vec`：malloc 释放大块后会留在缓存里，占用数字要过几十秒才退，`malloc_zone_pressure_relief` 也催不动。
- 取应用图标用 `src/desktop/tauri/crates/fuyu-platform/src/macos/icon.rs` 现有的函数，不要 `TIFFRepresentation`：它会把 16 到 1024@2x 全部尺寸画出来，一个图标约 70 MB。

## 量内存

- **量正式构建，不量 `pnpm tauri dev`**：Vite 热更新时旧模块不回收，开发版页面能涨到上 GB，debug 的主进程也大。量法和一次正式版的基线见 `docs/investigations/macos/macos-memory.md`「测法」「正式版实测」和 `docs/investigations/performance/memory-long-run.md`。
- **看私有内存（Windows）或 `phys_footprint`（Mac），不看工作集**：工作集含共享页、会被系统随时修剪。
- **Windows**：`scripts/perf/sample-memory.ps1` 按进程类型（renderer、gpu-process、browser、node…）每分钟采样，`node scripts/perf/summarize-memory.mjs <csv>` 出起止值和每小时斜率。判断泄漏看稳态平台期的斜率，开关窗口、下载更新会造成台阶，不算泄漏。
- **Mac**：`footprint <pid…>` 把主进程 `fuyu`、WebKit 的 WebContent / GPU / Networking（父进程是 launchd）、`node` 加起来。
- **「内存监控」页的总数不是整棵进程树**：按用户定，它只加主程序和插件引擎（`src/desktop/ui/windows/settings/appUsage.ts` 的 `coreUsage`；插件引擎一项是 node 和其他非 WebView 子进程），不含 WebView 的页面、GPU 和工具进程，所以比任务管理器、活动监视器里浮屿那一组小得多；判断整机占用或泄漏按上面两条量全。Mac 上浮屿由终端或 agent 拉起时，子进程可能没归到浮屿名下。
- 优化要拿同一台机器、同一种状态（收起闲置、设置关着）的前后数字说话，写进 `docs/investigations/performance/` 对应的文件。

## 不做的事

- 定时 `EmptyWorkingSet` / `SetProcessWorkingSetSize(-1,-1)`：只把任务管理器的数字变小，一碰就缺页回来，提交量不变。
- `--disable-gpu`、`--renderer-process-limit` 这类浏览器参数：微软不建议，随版本可能失效。
- 换 mimalloc：试过，在 Windows 上反而多提交约 130 MB，已去掉。
- 固定版本的 WebView2 Runtime：上游的泄漏修复只有 Evergreen 才拿得到。
