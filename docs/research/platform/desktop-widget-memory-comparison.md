# 同类桌面组件 / 悬浮岛项目的内存做法（2026-12-11）

问题：开源的桌面组件、状态栏、刘海岛项目里，哪些内存占用低，怎么做到的，和浮屿比怎样。

**先说限制：** 联网搜索只拿到论坛帖、发布说明和 issue，没有任何一个项目有可信的、同口径的空闲内存基准。下面凡是数字都标了来源和可信度；没有数字的地方写「没找到」，没有替它们编。要硬对比必须在同一台机器上把这些项目装起来量私有内存。

## 各项目怎么做

| 项目 | 渲染方式 | 内存信息（来源、可信度） | 对浮屿的意义 |
|---|---|---|---|
| [Rainmeter](https://forum.rainmeter.net/viewtopic.php?p=198709) | 原生 Win32 自绘，没有浏览器，每个皮肤一个小窗口 | 论坛帖：刚启动约 6 MB，也有人说约 70 MB 涨到 300 MB，涨幅归因于皮肤和插件（轶事，非基准） | 低内存来自根本没有浏览器进程；换渲染方式浮屿做不到 |
| [Zebar](https://github.com/glzr-io/zebar) | Tauri + 原生 WebView，一个组件一个窗口 | 没找到内存数字；[issue 264](https://github-users.yhajoa.workers.dev/glzr-io/zebar/issues/264) 报告 WebView2 窗口每次切工作区泄漏 GDI 对象 | 和浮屿同一套技术，天花板相同；GDI 泄漏浮屿也记过（见 `memory-and-performance.md`「GDI 泄漏」） |
| [Seelen UI](https://github.com/eythaann/Seelen-UI) | Tauri + WebView2，任务栏、工具栏、设置等各一个 WebView2 | [讨论 1417](https://github.forks.workers.dev/eythaann/Seelen-UI/discussions/1417)：任务管理器里有多个独立 WebView2 实例，有用户遇到内存不足（单个用户报告）。[发布说明](https://seelen.io/apps/seelen-ui/releases/v2.4.6)：2.4.2 起专门降内存；2.4.6 把窗口管理界面从 React 改 Svelte，省约 10 MB 并修了长时间运行泄漏。FAQ 把高占用归因于 WebView2 泄漏、重启可清 | 它降内存靠的是换更轻的前端框架、减少 WebView 数量、修泄漏，没有绕开 WebView2 |
| 系统监控类 [YASB](https://github.com/amnweb/yasb)（Python + Qt） | Qt 原生部件，不走浏览器 | 没找到数字 | 同上，低内存来自不用浏览器 |
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) 等 Mac 刘海岛 | SwiftUI / AppKit 原生 | 没找到数字，只有项目自称轻量（自述，未验证） | 浮屿 Mac 上已是 WKWebView，单个 WebContent 进程约 200 MB 量级 |
| Übersicht、eww | 前者网页组件，后者 GTK | 没找到数字 | 无结论 |

通用背景：Tauri 在 Windows 用 WebView2，内存和 Electron 差不多，Tauri 的优势主要在 macOS / Linux 的基础内存（[tauri#5889](https://github.com/tauri-apps/tauri/issues/5889)）。

## 和浮屿比

浮屿同样是 Tauri + WebView2，所以**天花板和 Zebar、Seelen UI 一样**：WebView2 浏览器进程、GPU 进程、每个页面的渲染进程是固定成本。它们比浮屿省的地方只能来自「没有浏览器」（Rainmeter、YASB、Swift 原生），这不是调参能追平的。

浮屿已经做的、同类里没看到公开做法的：隐藏窗口同步 `IsVisible` 并挂起、不常用窗口隐藏几分钟后销毁、emit 只在内容变化时发、`Segment Heap`、桌面小组件画布被遮挡时挂起、关闭功能时销毁。

仍然偏大的（见 [gpu-process-memory.md](../../investigations/performance/gpu-process-memory.md)）：设置窗口开着时 GPU 多约 144 MB；桌面小组件画布是整块显示器大小的透明窗口；GPU 进程收起闲置约 185 MB，而同机别的应用的 WebView2 GPU 进程是 73 MB 和 109 MB。

## 能借鉴的

1. **减页面进程数。** Seelen 的多个独立 WebView2 被用户指为内存问题。浮屿常驻的页面只有主岛、预热的剪贴板和（开着时）设置，已经少；别再加常驻窗口。
2. **换轻前端只在小窗口上划算。** Seelen 把一个界面从 React 换 Svelte 省约 10 MB。浮屿每个渲染进程几十到一百多 MB，换框架代价远大于收益，不建议整体换；新做的小窗口可以评估。
3. **画布只覆盖用到的区域。** Rainmeter 是每个皮肤一个小窗口，没有整屏透明层；浮屿的桌面小组件画布整屏，是 GPU 里最该先量的一块（等关小组件后的基线数据）。
4. **定期重启兜底。** Seelen 官方让用户重启清 WebView2 泄漏。浮屿不建议自动重启，但长跑数据里 GPU 会跳到 840 MB，值得量一次是否有回落机制。

## 下一步

- 在 winrel 上装 Zebar 和 Seelen UI，用 `scripts/perf/sample-memory.ps1` 同口径量一次，才能把上面的「没找到」补成数字。这会往测试机装第三方软件，要先问你。
