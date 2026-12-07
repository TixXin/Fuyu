# .NET 重写与跨平台调研：同类开源项目普查表

> 日期：2026-12-06。问题：和浮屿同类的开源项目（灵动岛、刘海应用、桌面小组件、启动器、剪贴板、截图、状态栏）各用什么技术、支持哪些系统、Linux 怎么处理，有没有 .NET 项目真的跨了三个系统，有没有同一产品用 C# 和 Swift 各做一套的。范围：GitHub 仓库页、README、源码文件、issue、PR、讨论和发布页；星标、许可、日期、贡献者数、语言占比用 `gh api repos/<所有者>/<仓库>` 及其 `/languages`、`/releases/latest`、`/contributors` 读取；仓库搜索用了「dynamic island language:C#」「desktop widgets language:C# stars:>300」「avalonia launcher」「avalonia clipboard」「avalonia screenshot」「avalonia widgets desktop」「avalonia overlay」「dynamic island linux wayland」；issue 搜索用了 `repo:X wayland in:title,body type:issue`；另外读了 Kando、CopyQ、Vicinae、Espanso、Wox 的官方文档和更新日志。相关任务：无

> 本文是 [dotnet-rewrite-cross-platform.md](dotnet-rewrite-cross-platform.md) 的附表，结论和方案在那一篇。表里的星标、版本、日期、贡献者数、下载量都是 2026-12-06 查的，会变。除非单元格里另有链接，一行的数据都出自第一列链接的仓库页和它的 GitHub 接口。「创建」用的是仓库创建日，导入历史的仓库会比真实的首次提交晚；「贡献者」是 GitHub 分页总数（含匿名），是粗略值；没写年份的日期都是 2026 年。标「未核实」的没有找到可靠来源；标「摘要」的只读了搜索结果里的摘要。

## 结论

- **没有找到用一份代码同时覆盖 Windows、macOS、Linux 的开源灵动岛。** 覆盖三个系统的岛类项目只有 coucou，靠的是两份代码：macOS 用 Swift，Windows 和 Linux 用 Tauri 2。
- **Windows 上用 C# 写的灵动岛有十来个，全部只支持 Windows。** 界面几乎都是 WPF 加 .NET 10，一个用 WinUI 3，两个用 Win32 分层窗口自己画。没有一个用 Avalonia 或 MAUI。多数是 2026-08 之后才创建的一到三人项目。
- **macOS 上用 Swift 写的刘海应用是同一套配方**：NSPanel 窗口承载 SwiftUI 内容，再加上私有或系统独占的接口（锁屏显示、媒体信息、刘海尺寸）。它们绝大多数只做 macOS；有 Windows 版的三个里，QuotaView 和 CodeIsland 的 Windows 版是降级或独立移植，coucou 的 Windows 版用的是 Tauri。Stats 的作者被问到做 Windows 移植时说没有时间同时维护两个版本。
- **用一份代码跨平台的同类工具（不限技术栈）在 Linux 上的做法高度一致**：X11 能用；Wayland 上的全局快捷键、窗口定位、剪贴板监听、模拟粘贴、托盘，要么让用户自己在系统里配置，要么随应用附带一个自家的 GNOME Shell 扩展。只有 Kando 把每个桌面环境都写成了文档。
- **.NET 的跨平台应用里，普通窗口应用很多，悬浮类只有三个**：ClassIsland（Linux 只支持 X11）、Everywhere（Linux 交给社区）、XerahS（没到 1.0）。
- **同一产品用两种原生语言各做一套的开源例子里，没有对等的**：QuotaView 和 CodeIsland 的 Windows 版都是 macOS 版的降级或独立移植。有共享核心的项目（Ghostty、HandBrake、Proton VPN）是另一回事，它们界面以外的东西只有一份。

## 详细

### 第一组：两个参考项目、Rainmeter，以及各系统自己的小组件引擎

| 项目 | 是什么 | 技术 | 支持的系统 | 星标 / 许可 | 活跃度 | 备注 |
|---|---|---|---|---|---|---|
| [desk-widgets](https://github.com/whoissaaif/desk-widgets) | Windows 11 的桌面小组件 | C# 5 + .NET Framework 4 + WinForms + GDI+；小组件是运行时编译的单个 C# 源文件 | 只有 Windows | 60 / MIT | 创建于 2026-10-30，344 次提交，5 位贡献者，23 个发布 | 没有 macOS、Linux 计划；自述七个小组件约 33 MB；未签名的 exe 被十几家杀毒引擎误报 |
| [BigSurRainmeter](https://github.com/fediaFedia/BigSurRainmeter) | Rainmeter 的皮肤套件 | 皮肤配置文件、Lua、AutoIt 脚本和预编译的插件 DLL，没有 C# 源码 | 只有 Windows，要先装 Rainmeter 4.5 以上 | 57 / 没有 LICENSE 文件，皮肤元数据标 CC BY-NC-SA 3.0 | 单人维护，57 次提交；1.4.0 下载 34,621 次 | 自述 40–80 MB；图片和字体有许可限制 |
| [Rainmeter](https://github.com/rainmeter/rainmeter) | 桌面定制引擎 | C++ 占 94.2%，Direct2D 渲染，Lua 5.1 脚本，插件可用 C++ 或 C# | 只有 Windows；5.0 要求 64 位 Windows 10 1903 以上 | 6,204 / GPL-2.0 | 5,371 次提交，约 115 位贡献者；4.5.28（10-12），5.0 RC2（11-16） | 维护者说跨系统需要整个重写（[Rainmeter issue #198](https://github.com/rainmeter/rainmeter/issues/198)） |
| [Deskset](https://github.com/jokyme/Deskset) | macOS 小组件、刘海岛，外加一个重新实现的 Rainmeter 皮肤引擎 | Swift / SwiftUI / AppKit，不用 WebView | macOS 14 以上 | 60 / GPL-3.0 | 创建于 2026-09-26，最近推送 12-04 | 是重新实现，不是移植 Rainmeter 的代码 |
| [Übersicht](https://github.com/felixhageloh/uebersicht) | macOS 桌面小组件 | Objective-C 宿主，小组件是 JSX 文件 | macOS | 5,033 / GPL-3.0 | 最近推送 2025-06-28 | — |
| [Conky](https://github.com/brndnmtthws/conky) | 系统监视小组件 | C++ | Linux（X11 和 Wayland） | 8,587 / GPL-3.0 | 最近推送 12-05 | — |
| [Eww](https://github.com/elkowar/eww) | 小组件 | Rust | Linux | 12,789 / MIT | 最近推送 2026-07-17，最新发布停在 2024-04 | 基于 GTK 这一点未核实 |
| [Quickshell](https://github.com/quickshell-mirror/quickshell) | 做桌面外壳的工具包 | C++ / QtQuick | Linux（Wayland 和 X11） | 3,283 / LGPL-3.0 | v0.3.2（10-08） | — |
| [AGS](https://github.com/Aylur/ags) 和 [Astal](https://github.com/Aylur/astal) | 做桌面外壳的积木 | TypeScript；Vala 和 C | Linux | 3,122 / GPL-3.0；1,012 / LGPL-2.1 | — | — |
| [Waybar](https://github.com/Alexays/Waybar) | 状态栏 | C++ | Linux（Wayland） | 12,225 | 0.16.0（11-05），约 780 位贡献者 | — |
| [KDE Plasma 小组件](https://develop.kde.org/docs/plasma/widget/) | 桌面小组件 | QML，复杂的用 C++ | 只在 KDE Plasma | — | — | — |
| [Seelen UI](https://github.com/eythaann/Seelen-UI) | Windows 的桌面环境（停靠栏、任务栏、窗口管理） | Rust + 系统 WebView | README 只写 Windows 10 / 11 | 18,828 / AGPL-3.0 | v2.8.12（12-02），65 位贡献者 | 是否基于 Tauri：本次调研里一处按 Tauri 归类，另一处注明没有直接核实框架名；「只有 Windows」是从 README 没写别的系统推断的 |

这一组说明的事：每个系统各有一套小组件引擎，没有一个主流引擎同时覆盖三个系统；Linux 内部还要再分 X11 和 Wayland。

### 第二组：Windows 上的 C# / .NET 项目

**灵动岛类**（全部只支持 Windows）

| 项目 | 星标 / 许可 | 创建 / 最新版 | 贡献者 | 界面技术和系统要求 | 插件 | 备注 |
|---|---|---|---|---|---|---|
| [BrimDeck](https://github.com/MoFeng2223/BrimDeck) | 1,213 / Apache-2.0 | 2026-09-03 / v1.3.3（11-21） | 22 | WPF；Windows 11，Windows 10 有限支持 | 未见 | AI 编码工具额度和音乐控制；接管系统通知还在测试版（[BrimDeck issue #474](https://github.com/MoFeng2223/BrimDeck/issues/474)）；C# 约 8.95 MB，是体量最大的原生岛 |
| [NotchPeninsula](https://github.com/GEORGEWWWU/NotchPeninsula) | 286 / Apache-2.0 | 2026-08-24 / NPS-v2.3.4（12-05） | 10 | WPF 加 WinForms 宿主，Win32 + SkiaSharp 自绘，.NET 10；Windows 10 / 11 | C# 程序集 | 媒体、歌词、频谱、系统通知；作者在 README 宣布下一代改用 Rust + D3D11 |
| [FluidBar](https://github.com/Doulor/FluidBar) | 128 / MIT | 2026-06-13 / v5.1.0 | 7 | Win32 分层窗口 + SkiaSharp 自绘，.NET 10 | C# 插件，有市场 | — |
| [WinLand](https://github.com/luolangaga/WinLand) | 89 / 未声明 | 2026-09-21 / v1.2.1（12-06） | 2 | WinUI 3，.NET 10；Windows 10 1809 以上 | C# 程序集，可带 XAML 界面；有市场，安装前校验 SHA-256 | 自述「一切皆插件」；连续三次启动失败进安全模式 |
| [Fuwni/dynamic-island-windows](https://github.com/Fuwni/dynamic-island-windows)（自称 Atoll，和 macOS 的 Atoll 无关） | 166 / MIT | 2026-11-11 / v2.3.0 | 1 | WPF，.NET 10；Windows 10 / 11 | 无 | 歌词、截图识字、AI 聊天；自述内存「通常 250–400 MB」；README 写明没有 Linux 和 macOS 版，因为 WPF 是 Windows 技术 |
| [nabyscape](https://github.com/BillyNabil/nabyscape) | 339 / MIT | 2026-10-15 / v2.27.0 | 1 | WPF，.NET 10 | 未见 | 音乐、专注、歌词、本地 AI |
| [OpenPixel](https://github.com/JustNightt/OpenPixel) | 70 / 许可未识别 | 2026-11-25 / v0.5.147 | 1 | C# 为主，另有 Java、C++、Rust；Windows 10 / 11 | — | 带 Android 伴侣应用 |
| [Developer-Island](https://github.com/maximilian467/Developer-Island) | 60 / MIT | 2026-09-28 / v0.4.1 | 3 | C#；Windows | — | AI 编码工具用量、播放、专注、日历 |
| [WinOrbit](https://github.com/Mahadi-Siraj/WinOrbit) | 31 / GPL-3.0 | 2026-11-18 / v2.0.0 | 1 | WPF，.NET 10 | — | 自述约 80 MB，没有第三方复测 |
| [DynamicWin](https://github.com/FlorianButz/DynamicWin) | 670 / CC-BY-SA-4.0 | 2024-07-28 / v2.0.3（2025-10-22） | 8 | 2.x 建在作者自研的 Windows 界面框架 [fenUISharp](https://github.com/FlorianButz/fenUISharp) 上 | — | 主仓库默认分支没有源码，只放发布包 |
| [DynamicWin-Legacy](https://github.com/59xa/DynamicWin-Legacy) | 28 | — | — | WPF + SkiaSharp，.NET 9 | — | DynamicWin 旧版的源码 |
| [WinIslands](https://github.com/JudeKwong/WinIslands) | 82 / MIT | — | 10 | C# 为主 | — | — |
| [crest](https://github.com/rishii-hub/crest) | 45 / MIT | 2026-11-22 | 2 | C# | — | README 指出 Windows 不允许应用为岛预留屏幕空间，最大化窗口顶部中间会被岛盖住 |

另有几个体量很小、只在搜索结果里看到名字的 C# 岛：sadeeshasathsara 的试验项目（11 星）、winfinger（8 星）、d-island（7 星）、NotchIsland-Windows、LaciaIsland，都只支持 Windows，没有逐个读。

**其他悬浮和工具类**

| 项目 | 星标 / 许可 | 最新版 | 贡献者 | 界面技术 | 支持的系统 | 备注 |
|---|---|---|---|---|---|---|
| [FluentFlyout](https://github.com/unchihugo/FluentFlyout) | 5,026 / GPL-3.0 | v2.17.0（12-03） | 215 | WPF + WPF-UI，.NET 10 | Windows 11 | 替换系统的音量和媒体浮层；系统原生浮层仍会冒出来的问题反复出现（[FluentFlyout issue #1078](https://github.com/unchihugo/FluentFlyout/issues/1078)） |
| [ModernFlyouts](https://github.com/ModernFlyouts-Community/ModernFlyouts) | 4,006 / MIT | 0.9.3（2021-04-22），已归档 | 61 | WPF | Windows 10 1809 以上 | 已停更 |
| [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) | 11,632 | 未核实 | 29 | 未核实 | Windows | 每个应用单独调音量 |
| [Flow Launcher](https://github.com/Flow-Launcher/Flow.Launcher) | 16,191 / MIT | v2.1.4（09-20） | 197 | WPF（没有逐文件核实） | 只有 Windows | 插件可用 C#、F#、Python、Node.js；维护者三次表态不做跨平台；有一个没合并的 Avalonia 多平台草稿 PR（[Flow Launcher PR #4705](https://github.com/Flow-Launcher/Flow.Launcher/pull/4705)） |
| [PowerToys](https://github.com/microsoft/PowerToys)（命令面板） | 141,836 / MIT | v0.102.3290（12-01） | 718 | 各模块混用 C++、WPF、WinUI 3；命令面板是 WinUI 3 | 只有 Windows | 命令面板的扩展是独立进程，界面由宿主画 |
| [ShareX](https://github.com/ShareX/ShareX) | 41,759 / GPL-3.0 | v22.5.0（11-26） | 313 | 未核实 | 只有 Windows | 跨平台另起了 XerahS，见第五组 |
| [Playnite](https://github.com/JosefNemec/Playnite) | 14,683 | 10.x | — | WPF | 只有 Windows | Linux 支持的请求从 2021 年谈到现在（[Playnite issue #59](https://github.com/JosefNemec/Playnite/issues/59)） |
| [Files](https://github.com/files-community/Files) | 46,985 / MIT | v4.3（10-11） | 334 | 未核实 | Windows | 文件管理器，只作体量参照 |
| [Lively](https://github.com/lively-community/lively) | 20,341 / GPL-3.0 | v2.2.1.0（2025-09-18） | — | 仓库描述自称 WinUI 3 | Windows | 动态壁纸 |
| DeskBox | 10,467 | — | — | WinUI 3 | Windows | 桌面整理和小组件；只从[搜索结果](https://github.com/search?q=desktop+widgets+language%3AC%23+stars%3A%3E300&type=repositories&s=stars)读到 |
| [uWidgets](https://github.com/creewick/uWidgets) | 399 | — | — | .NET 8 + Avalonia 11.1.3 | 发布包只有 Windows | 用了跨平台框架也只发 Windows 版；最近推送 2024-10-03 |
| Fluent Search | — | — | — | Avalonia | 只有 Windows | 闭源启动器；出自 [Avalonia 的案例页](https://avaloniaui.net/success/fluent-search)（摘要） |

### 第三组：macOS 上的 Swift 项目

**刘海和灵动岛类**（除特别注明外只支持 macOS）

| 项目 | 星标 / 许可 | 创建 / 最新版 | 贡献者 | 界面和系统要求 | 备注 |
|---|---|---|---|---|---|
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) | 11,540 / GPL-3.0 | 2024-08-02 / v2.7.3（2025-11-24，预发布版另算） | 63 | SwiftUI + NSPanel；README 写 macOS 15.6 以上（本次调研另一处记的是 14，未核实） | 媒体、日历、电池、文件架；用私有接口上锁屏；没有 Apple 开发者账号，首次打开会被系统拦 |
| [Atoll](https://github.com/Ebullioscopic/Atoll) | 5,429 / GPL-3.0 | 2024-11-01 / v3.1.0（11-30） | 91 | SwiftUI + AppKit；macOS 14.6 以上 | 在 boring.notch 的代码上发展；有 Swift 写的进程外扩展接口；维护者声明没有 Windows 版 |
| [MewNotch](https://github.com/monuk7735/mew-notch) | 566 / GPL-3.0 | 2025-02-26 / 2.4.0（10-19） | 4 | SwiftUI + NSPanel | 轻量 |
| [NotchDrop](https://github.com/Lakr233/NotchDrop) | 2,136 / MIT | 2024-07-07 / 无发布 | 17 | AppKit 的 NSWindow + SwiftUI | 刘海文件架，没有媒体 |
| [DynamicNotchKit](https://github.com/MrKai77/DynamicNotchKit) | 487 / MIT | 2023-08-26 / 1.1.0（04-05） | 6 | SwiftUI + NSPanel | 给别的应用用的库 |
| [DynamicNotch](https://github.com/jackson-storm/DynamicNotch) | 715 / GPL-3.0 | 2025-12-01 / v1.6.5（11-26） | 11 | SwiftUI | 带无刘海屏的胶囊模式 |
| [vibe-notch](https://github.com/farouqaldori/vibe-notch) | 2,530 / Apache-2.0 | 2025-12-09 / v1.3.2（04-20） | 8 | SwiftUI | Claude Code 通知；近七个月没有推送 |
| [ping-island](https://github.com/erha19/ping-island) | 1,155 / Apache-2.0 | 2026-04-03 / v0.33.0（11-20） | 23 | SwiftUI | 多种 AI 编码代理的状态 |
| [CodeIsland](https://github.com/wxtsky/CodeIsland) | 2,611 / MIT | 2026-04-06 / v1.0.43（12-03） | 88 | SwiftUI；仓库里另有 Windows 目录（C# + WPF） | Windows 目录自述是独立移植，不是官方 Windows 版 |
| [coucou](https://github.com/Louis-CFM/coucou) | 7,596 / MIT | 2026-09-27 / v0.10.0（12-04） | 76 | macOS 用 Swift；Windows 和 Linux 用 Tauri 2；Android 用 Kotlin | 三个系统都有；部分功能只在 macOS |
| [MioIsland](https://github.com/MioMioOS/MioIsland) | 546 / 许可未识别 | 2026-04-01 / v3.1.3（08-13） | 12 | SwiftUI | Claude Code 会话监控 |
| [notchi](https://github.com/sk-ruban/notchi) | 1,055 / GPL-3.0 | 2026-01-30 / v1.3.3（12-06） | 14 | SwiftUI | Claude Code 和 Codex |
| [SuperIsland](https://github.com/shobhit99/SuperIsland) | 689 / 无许可文件 | 2026-04-09 / 1.0.10（06-12） | 12 | SwiftUI + JavaScriptCore；macOS 14 以上 | 扩展是 JS，在沙箱化的 JavaScriptCore 里运行并渲染界面；近三个月没有推送 |
| [QuotaView](https://github.com/Duoasa/QuotaView) | 204 / GPL-3.0 | 2026-07-25 / v0.9.9-build.4（12-05） | 2 | SwiftUI，macOS 14 以上；另有 Windows 版（.NET 10 + WebView2） | Windows 版自述是功能降级适配 |
| [OpenYoink](https://github.com/MuQY1818/OpenYoink) | 283 / MIT | 2026-08-18 / v1.9.1 | 4 | SwiftUI + AppKit | 拖放架加岛 |

**其他常驻工具**

| 项目 | 星标 / 许可 | 最新版 | 贡献者 | 系统要求 | 备注 |
|---|---|---|---|---|---|
| [Maccy](https://github.com/p0deje/Maccy) | 22,596 / MIT | 2.8.0（10-26） | 98 | macOS | 剪贴板管理 |
| [Ice](https://github.com/jordanbaird/Ice) | 30,168 / GPL-3.0 | 0.11.12（2024-10-29） | 12 | macOS 14 以上 | 菜单栏管理；发布停在 2024 年 |
| [Stats](https://github.com/exelban/stats) | 43,860 / MIT | v3.1.2（11-29） | 195 | macOS 12 以上 | 系统监控；作者拒绝做 Windows 的 C# 移植（[Stats issue #3786](https://github.com/exelban/stats/issues/3786)） |
| [AltTab](https://github.com/lwouis/alt-tab-macos) | 16,624 / GPL-3.0 | v11.11.0 | 54 | macOS | 窗口切换 |
| [Loop](https://github.com/MrKai77/Loop) | 12,089 / GPL-3.0 | 1.4.2（01-26） | 33 | macOS 13 以上 | 窗口管理 |
| [LyricsX](https://github.com/ddddxxx/LyricsX) | 5,261 / MPL-2.0 | v1.6.3（2022-04-29） | 7 | macOS | 歌词；发布停在 2022 年，另有新项目 [lyrimuse](https://github.com/Yudaotor/lyrimuse)（525 星） |

这些项目的岛窗口做法读源码看到的是一个模子：NSPanel 的子类，不能成为主窗口，行为标志取「所有空间可见、全屏辅助、位置固定」，窗口层级各取各的（boring.notch 用主菜单层加 3，MewNotch 用主菜单层加 1，NotchDrop 用状态栏层加 8，DynamicNotchKit 用屏保层）。出处：[boring.notch 的窗口类](https://github.com/TheBoredTeam/boring.notch/blob/HEAD/boringNotch/components/Notch/BoringNotchWindow.swift)、[MewNotch 的窗口类](https://github.com/monuk7735/mew-notch/blob/HEAD/MewNotch/View/Common/MewWindow.swift)、[NotchDrop 的窗口类](https://github.com/Lakr233/NotchDrop/blob/HEAD/NotchDrop/NotchWindow.swift)、[DynamicNotchKit 的面板类](https://github.com/MrKai77/DynamicNotchKit/blob/HEAD/Sources/DynamicNotchKit/Utility/DynamicNotchPanel.swift)。

### 第四组：用一份代码跨平台的同类工具（不限技术栈）

「Wayland 相关 issue」一栏是 2026-12-06 用关键词搜出来的累计数（含已关闭）和 issue 总数，只反映数量级。

| 项目 | 类型 | 技术 | 星标 / 许可 | 最新版 | 贡献者 | 官方支持的系统 | Linux 和 Wayland 的处理 | Wayland 相关 issue |
|---|---|---|---|---|---|---|---|---|
| [Zebar](https://github.com/glzr-io/zebar) | 状态栏、小组件 | Tauri | 3,153 / GPL-3.0 | v3.3.1（03-16） | 31 | 三个系统都有安装包 | 有 deb 和 AppImage；维护者说 Wayland 上定位做不好，缺 layer-shell（[Zebar issue #293](https://github.com/glzr-io/zebar/issues/293)） | 3 / 164 |
| [EcoPaste](https://github.com/EcoPasteHub/EcoPaste) | 剪贴板 | Tauri | 7,665 / Apache-2.0 | v1.1.0（07-22） | 22 | 只有 Windows 和 macOS | 正式版没有 Linux，Linux 停在 0.5.1 预览版（[EcoPaste issue #1397](https://github.com/EcoPasteHub/EcoPaste/issues/1397)） | 6 / 734 |
| [Pot](https://github.com/pot-app/pot-desktop) | 翻译 | Tauri 1 | 19,300 / GPL-3.0 | 3.0.7（2025-05-10），已归档 | 59 | 三个系统 | X11 完整；Wayland 下快捷键要用户用系统快捷键调本机接口，截图要换工具，拿不到鼠标坐标 | 52 / 970 |
| [Snow Shot](https://github.com/mg-chao/snow-shot) | 截图、录屏 | Tauri | 8,292 | v1.7.7（12-05） | 8 | 只有 Windows 和 macOS | 没有发 Linux 包 | 2 / 1,062 |
| [Cap](https://github.com/CapSoftware/Cap) | 录屏 | Tauri | 26,012 | cap-v0.6.3 | 180 | 未核实 | 未核实 | 20 / 976 |
| [Kando](https://github.com/kando-menu/kando) | 饼形菜单 | Electron | 6,739 | v3.0.1（10-25） | 141 | 三个系统 | 按桌面环境分别处理并写成[文档](https://kando.menu/installation-on-linux/)：GNOME 靠自家 Shell 扩展，KDE 用快捷键 portal 加 KWin 集成，Hyprland 要用户配置，Sway 和 COSMIC 不支持 | 105 / 509 |
| [ueli](https://github.com/oliverschwendener/ueli) | 启动器 | Electron | 4,622 / MIT | v9.29.2（12-03） | 86 | 三个系统 | README 写全局快捷键在 Wayland 下可能失效，让用户在系统里绑键调用命令行 | 未取得稳定数字 |
| [Rubick](https://github.com/rubickCenter/rubick) | 启动器 | Electron | 10,069 / MIT | v4.3.8 | 27 | 三个系统 | 很少有 Wayland 讨论；细节未核实 | 1 / 380 |
| [CopyQ](https://github.com/hluk/CopyQ) | 剪贴板 | Qt / C++ | 12,758 / GPL-3.0 | v17.0.0（10-06） | 366 | Linux、Windows、macOS 13 以上 | 剪贴板监控在 KDE 和 wlroots 系可用；GNOME 要启用附带的 Shell 扩展；读鼠标位置不可用（[CopyQ 已知问题](https://copyq.readthedocs.io/en/latest/known-issues.html)） | 124 / 2,772 |
| [Flameshot](https://github.com/flameshot-org/flameshot) | 截图 | Qt / C++ | 31,811 / GPL-3.0 | v15.0.0（11-07） | 369 | 三个系统 | 截图走 portal；README 把 GNOME 和 KDE 的 Wayland 支持写成实验性；GNOME 要装扩展才有托盘 | 443 / 3,217 |
| [Albert](https://github.com/albertlauncher/albert) | 启动器 | Qt / C++ | 8,020 | v35.2.0 | 44 | Linux、macOS（Windows 未核实） | 细节未核实 | 112 / 1,290 |
| [Vicinae](https://github.com/vicinaehq/vicinae) | 启动器（类 Raycast） | Qt / C++，扩展用 React + TypeScript | 10,833 / GPL-3.0 | v0.31.0（11-30） | 156 | Linux、macOS、Windows | Linux 优先；GNOME 上推荐装[自家扩展](https://docs.vicinae.com/quickstart/gnome) | 388 / 909 |
| [Wox 2](https://github.com/Wox-launcher/Wox) | 启动器 | Go；界面 2.4.0 起是内嵌的原生界面，之前是 Flutter | 27,744 / GPL-3.0 | v2.5.1（12-03） | 176 | 三个系统 | 按桌面环境逐个打补丁（Hyprland、KDE Wayland、GNOME），见[更新日志](https://github.com/Wox-launcher/Wox/blob/master/CHANGELOG.md) | 16 / 4,024 |
| [Espanso](https://github.com/espanso/espanso) | 文本展开 | Rust / C++ | 14,884 / GPL-3.0 | v2.4.1（09-02） | 71 | 三个系统 | X11 和 Wayland 各一份构建；Wayland 官方称实验性，要给读写输入设备的权限（[Espanso 的 Linux 安装页](https://espanso.org/docs/install/linux/)） | 218 / 2,009 |

Seelen UI（Rust + 系统 WebView，18,828 星）README 只写了 Windows，放在第一组。

**只做 Linux 的桌面外壳和灵动岛**

Quickshell、Eww、Astal、Waybar 只有 Linux（见第一组）。它们靠 layer-shell 这类合成器协议把窗口固定在屏幕边缘的某一层上，GNOME 不实现这个协议，所以它们实际上是 wlroots 系和 KDE 上的东西。

用「dynamic island linux wayland」[搜 GitHub](https://github.com/search?q=dynamic+island+linux+wayland&type=repositories) 得到的灵动岛都是 Linux 专属的：[Tide-Island-New](https://github.com/enhaoswen/Tide-Island-New)（C++，85 星，纯 Wayland，自己渲染）、impasto（Quickshell + Hyprland，529 星）、DynamicGlacier、quickshell-dynamic-island、openagentisland（三个都是 Hyprland 专用）、Alnyz/dynamic-island（KDE Plasma 6，18 星），以及一批 3 星以下的 GNOME Shell 扩展。这些仓库的 README 没有逐个读，置顶和定位的具体实现未核实。没有找到独立进程在 GNOME 的 Wayland 会话上做到顶部固定置顶的例子，只有 Shell 扩展形式的；这是没有发现，不是证明不存在。

**从最新一版的 GitHub 下载量看各系统占比**（本次调研按发布包加总估计；Linux 发行版仓库和 Flatpak 的下载不在里面）

| 项目 | Linux 大约占 |
|---|---|
| Wox v2.5.1 | 7% |
| Zebar v3.3.1 | 8% |
| Kando v3.0.1 | 11% |
| Espanso v2.4.1 | 11% |
| Everywhere v0.9.0 | 16% |
| ClassIsland 2.1.0.1 | 17% |

### 第五组：.NET 的跨平台项目

**悬浮、覆盖类**

| 项目 | 技术 | 星标 / 许可 | 最新版 | 支持的系统 | Linux 的实际情况 | 备注 |
|---|---|---|---|---|---|---|
| [ClassIsland](https://github.com/ClassIsland/ClassIsland) | .NET 8 + Avalonia；一个平台抽象层加 Windows、macOS、Linux 三个平台项目 | 2,959 / GPL-3.0 | 2.1.0.1（06-27），预发布 2.1.2.0（11-04） | Windows 10 以上、macOS 11 以上、Debian 10 以上 | 只支持 X11；README 写明不支持 Wayland，XWayland 不在支持范围；KDE 的 XWayland 下有频繁崩溃的报告（[ClassIsland issue #1928](https://github.com/ClassIsland/ClassIsland/issues/1928)） | 教室大屏上的课表条；60 位贡献者；2.0 是基于 Avalonia 的重构（[ClassIsland issue #880](https://github.com/ClassIsland/ClassIsland/issues/880)） |
| [Everywhere](https://github.com/Sylinko/Everywhere) | .NET 11 + Avalonia | 6,386 / AGPL-3.0 | v0.9.0（11-25） | Windows 10 以上、macOS 14 以上正式；Linux 标「社区支持」 | 主分支一度编译不过；Hyprland 的实现由外部贡献者提供（[Everywhere issue #520](https://github.com/Sylinko/Everywhere/issues/520)） | 屏幕感知的 AI 助手，浮在当前应用上方；21 位贡献者 |
| [XerahS](https://github.com/ShareX/XerahS) | .NET 11 + Avalonia，自述完全用 AI 代理开发 | 378 / 未核实 | 还没到 1.0 | 三个系统 | 截图在 X11 和经 portal 的 Wayland 上可用；录屏未完成；Wayland 上有没修的间歇卡死 | ShareX 的跨平台版，仓库建于 2025-12-29 |
| [WaveDock](https://github.com/deshanFdo/bluetooth-AUX) | Windows 是 WPF（.NET 8）项目，Linux 是另一个 Avalonia 项目 | 0 | — | Windows、Ubuntu / Debian | — | 0 星的个人新项目，只能说明有人这样拆过，不能当质量证据 |

**普通窗口类**（只列名，说明「.NET 能做三端的普通应用」）

| 项目 | 技术 | 星标 | 支持的系统 | 备注 |
|---|---|---|---|---|
| [DevToys 2](https://github.com/DevToys-app/DevToys) | .NET 逻辑 + 一份网页界面；Windows 用 WPF 宿主加 WebView2，macOS 用 AppKit 宿主加 WebKit，Linux 用 GTK 宿主加 WebKit | 32,369 | 三个系统 | 2.x 都标预发布（最新 v2.0.9.0，2026-01-08）；两个人约 17 个月（[DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)） |
| [SourceGit](https://github.com/sourcegit-org/sourcegit) | Avalonia | 6,659 | 三个系统 | Git 客户端 |
| [OpenUtau](https://github.com/openutau/OpenUtau) | Avalonia | 4,704 | 三个系统 | 歌声合成 |
| [Wasabi Wallet](https://github.com/WalletWasabi/WalletWasabi) | Avalonia | 2,633 | 三个系统 | 比特币钱包 |
| [Stability Matrix](https://github.com/LykosAI/StabilityMatrix) | C#；界面是不是 Avalonia 未核实 | 9,119 | 多平台 | 包管理器 |
| [Pinta](https://github.com/PintaProject/Pinta) | C# + GTK，不是 Avalonia | 4,170 | 三个系统 | 画图 |
| [Nexus Mods App](https://github.com/Nexus-Mods/NexusMods.App) | C#；界面是不是 Avalonia 未核实 | 2,018 | Windows、Linux | 2026-01 宣布停止开发，仓库已归档（停止的理由只读到摘要） |
| Lunacy（闭源） | 从 WPF 移到 Avalonia | — | Windows、macOS、Linux | 出自 [Avalonia 2022 年的案例](https://dev.to/avalonia/case-study-lunacy-2fg9)，偏旧，没有数字 |
| Unity Version Control（闭源） | 从三套界面代码换成一个 Avalonia 客户端 | — | 三个系统 | 出自 [Avalonia 的厂商页面](https://avaloniaui.net/electron-compare)，没有数字 |

Avalonia 社区的应用清单见 [awesome-avalonia](https://github.com/AvaloniaCommunity/awesome-avalonia)。用「avalonia launcher」「avalonia clipboard」「avalonia screenshot」「avalonia widgets desktop」「avalonia overlay」搜 C# 仓库，最高只有 3 星的个人实验（[搜索结果](https://github.com/search?q=avalonia+overlay+language%3AC%23&type=repositories)），这是 GitHub 搜索接口的结果，不等于全网不存在。

### 补充：同一产品在不同系统上用不同原生技术的项目

这一组不在「一份代码」的范围里，用来回答「C# + Swift 两套代码有没有人做」。

| 项目 | 各系统用什么 | 共享什么 | 备注 |
|---|---|---|---|
| [Ghostty](https://github.com/ghostty-org/ghostty) | macOS 用 Swift（AppKit + SwiftUI），Linux 用 GTK4；没有官方 Windows 界面 | Zig 写的核心库，负责终端仿真、字体、渲染（[Ghostty 的设计说明](https://ghostty.org/docs/about)） | 终端 |
| HandBrake | Windows 用 C# + WPF，macOS 用 Cocoa，Linux 用 GTK | C 写的核心库（[HandBrake 的 Windows 构建文档](https://handbrake.fr/docs/en/latest/developer/build-windows.html)） | 视频转码 |
| [Proton VPN](https://github.com/ProtonVPN) | Windows 用 C# + WPF（[Windows 客户端](https://github.com/ProtonVPN/win-app)），macOS 和 iOS 用 Swift，Linux 是 Python + GTK | 2026 年在推一套新的共用 VPN 核心，Linux 排在后面 | 有全职团队 |
| Telegram | 官方桌面版是 Qt（三个系统）；另有原生的 macOS 客户端和为 Windows 优化的 [Unigram](https://github.com/UnigramDev/Unigram) | 给客户端用的跨平台库 TDLib（[Telegram 应用页](https://telegram.org/apps)） | — |
| [NordVPN 的 libtelio](https://github.com/NordSecurity/libtelio) | 各系统图形界面的语言未核实 | Rust 写的网络核心，用 UniFFI 生成各语言绑定 | Nord Security 维护 UniFFI 的 [C# 绑定生成器](https://github.com/NordSecurity/uniffi-bindgen-cs) |
| Fork（闭源，Git 客户端） | macOS 用 Swift + Cocoa，Windows 用 .NET + WPF | 两边有没有共用代码未核实 | 一家人做，一人管一个系统（[Fork 的关于页](https://fork.dev/about)） |
| Mole（系统清理） | macOS 用 Swift + SwiftUI，Windows 用 C# + WinUI 3 | 没有共享代码层，只共享设计规范、文案和规则 | 作者用 AI 约一个月写出 8 万多行 Windows 代码（[少数派上的作者自述](https://sspai.com/post/117713)） |
| [QuotaView](https://github.com/Duoasa/QuotaView) | macOS 用 Swift，Windows 用 .NET 10 + WebView2 | 同一个仓库，代码不共享 | Windows 版自述是功能降级适配，版本落后一条线（[QuotaView 的 Windows 说明](https://github.com/Duoasa/QuotaView/blob/HEAD/Windows/README.md)） |
| [CodeIsland](https://github.com/wxtsky/CodeIsland) | macOS 用 Swift，Windows 目录是 C# + WPF | 只共享协议和状态机的思路 | Windows 目录自述是独立移植（[CodeIsland 的 Windows 说明](https://github.com/wxtsky/CodeIsland/blob/HEAD/windows/README.md)） |
| [coucou](https://github.com/Louis-CFM/coucou) | macOS 用 Swift，Windows 和 Linux 用 Tauri 2，Android 用 Kotlin | — | 需要三端的岛类项目，Windows 和 Linux 选的是 Tauri，不是 C# |
| Raycast 2.0（闭源） | macOS 用 Swift + AppKit 外壳，Windows 用 C# + WPF 外壳，各自包系统 WebView | 一份 React 界面、一个 Node 后端、Rust 写的数据层（[Raycast 2.0 的技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)） | 原生只剩外壳，界面是网页 |
| Arc 浏览器（闭源） | macOS 和 Windows 都用 Swift；Windows 界面是 WinUI 3，为此自己做了 Swift 到 WinRT 的投影工具（[InfoWorld 的介绍](https://www.infoworld.com/article/3709855/using-swift-with-winui-on-windows.html)） | 两边共用 Swift 代码，比例只有第三方报道 | 不是两种语言；[TechCrunch 报道](https://techcrunch.com/2026/10/22/arc-browser-sunsets-december-22-as-the-browser-company-doubles-down-on-dia/) Arc 将在 2026-12-22 停止工作 |
| 1Password 8（闭源） | 桌面三个系统用 Electron，iOS 用 SwiftUI，Android 用原生界面 | Rust 核心承担界面以外几乎全部逻辑（[1Password 8 的回顾](https://1password.com/blog/1password-8-the-story-so-far)） | 之前是四套各自独立的客户端 |
| Tailscale | macOS、iOS、Windows 各有一层很薄的图形界面，不开源，语言未核实 | Go 写的守护进程和命令行（[Tailscale 的守护进程文档](https://tailscale.com/docs/reference/tailscaled)） | — |
| Bitwarden | 移动端各用各的原生界面 | Rust 写的内部 SDK，用 UniFFI 生成 Kotlin 和 Swift 绑定（[Bitwarden 的内部 SDK 文档](https://contributing.bitwarden.com/architecture/sdk/internal)） | — |
| Element X | iOS 用 Swift + SwiftUI，Android 用 Jetpack Compose；只有移动端 | Rust 写的 SDK，绑定由 UniFFI 生成（[Matrix 2.0 博客](https://matrix.org/blog/2023/09/matrix-2-0/)） | — |
| Signal | 桌面端是 Electron | Rust 写的 [libsignal](https://github.com/signalapp/libsignal)，用自己的桥接层暴露给 Java、Swift、TypeScript | 不是两套原生界面，只作共享核心的例子 |
| Ockam Portals for Mac | 只有 macOS：SwiftUI 界面 | 原有的 Rust 库，经手写的 C 接口调用（[Ockam：Swift 应用调用 Rust](https://dev.to/build-trust/how-we-built-a-swift-app-that-uses-rust-102f)） | 第一版用 Tauri，因为对菜单栏的控制太少改成 SwiftUI |

### 没能核实的

- EarTrumpet、ShareX、Files、Flow Launcher 的界面技术没有逐文件核实。
- NotchPeninsula 的工程里有 JS 解释器 Jint 的依赖，是不是用来跑第三方 JS 插件没有核实。
- WinLand 插件是否进程内运行、能否沙箱，只读了 README 的说法，没有读源码。
- macOS 这批项目的 README 里没有找到自报的内存或 CPU 数字。
- Albert、Vicinae、Cap、Rubick 的逐系统细节没有逐页核实；Snow Shot 关于 GNOME Wayland 的议题最后有没有合入没有核实。
- 各 Linux 灵动岛项目的置顶和定位实现没有读源码。
- 各项目在 winget、Scoop 等渠道的上架情况没有查。
- 语言字节数只能粗略代表代码量，没有克隆仓库数真实行数。

## 来源

下面是正文里实际引用过的链接，按来源类型分组，组内按在正文里第一次出现的顺序排列。

**本仓库文档**

- [用 C# / .NET 重写浮屿（主报告）](dotnet-rewrite-cross-platform.md)

**GitHub 上的仓库、源码、issue、PR 和发布页**

- [desk-widgets](https://github.com/whoissaaif/desk-widgets)
- [BigSurRainmeter](https://github.com/fediaFedia/BigSurRainmeter)
- [Rainmeter](https://github.com/rainmeter/rainmeter)
- [Rainmeter issue #198](https://github.com/rainmeter/rainmeter/issues/198)
- [Deskset 仓库](https://github.com/jokyme/Deskset)
- [Übersicht](https://github.com/felixhageloh/uebersicht)
- [Conky](https://github.com/brndnmtthws/conky)
- [Eww](https://github.com/elkowar/eww)
- [Quickshell](https://github.com/quickshell-mirror/quickshell)
- [AGS](https://github.com/Aylur/ags)
- [Astal](https://github.com/Aylur/astal)
- [Waybar](https://github.com/Alexays/Waybar)
- [Seelen UI](https://github.com/eythaann/Seelen-UI)
- [BrimDeck](https://github.com/MoFeng2223/BrimDeck)
- [BrimDeck issue #474](https://github.com/MoFeng2223/BrimDeck/issues/474)
- [NotchPeninsula](https://github.com/GEORGEWWWU/NotchPeninsula)
- [FluidBar](https://github.com/Doulor/FluidBar)
- [WinLand](https://github.com/luolangaga/WinLand)
- [Fuwni/dynamic-island-windows](https://github.com/Fuwni/dynamic-island-windows)
- [nabyscape](https://github.com/BillyNabil/nabyscape)
- [OpenPixel](https://github.com/JustNightt/OpenPixel)
- [Developer-Island](https://github.com/maximilian467/Developer-Island)
- [WinOrbit](https://github.com/Mahadi-Siraj/WinOrbit)
- [DynamicWin](https://github.com/FlorianButz/DynamicWin)
- [fenUISharp](https://github.com/FlorianButz/fenUISharp)
- [DynamicWin-Legacy](https://github.com/59xa/DynamicWin-Legacy)
- [WinIslands](https://github.com/JudeKwong/WinIslands)
- [crest](https://github.com/rishii-hub/crest)
- [FluentFlyout](https://github.com/unchihugo/FluentFlyout)
- [FluentFlyout issue #1078](https://github.com/unchihugo/FluentFlyout/issues/1078)
- [ModernFlyouts](https://github.com/ModernFlyouts-Community/ModernFlyouts)
- [EarTrumpet](https://github.com/File-New-Project/EarTrumpet)
- [Flow Launcher](https://github.com/Flow-Launcher/Flow.Launcher)
- [Flow Launcher PR #4705](https://github.com/Flow-Launcher/Flow.Launcher/pull/4705)
- [PowerToys](https://github.com/microsoft/PowerToys)
- [ShareX](https://github.com/ShareX/ShareX)
- [Playnite](https://github.com/JosefNemec/Playnite)
- [Playnite issue #59](https://github.com/JosefNemec/Playnite/issues/59)
- [Files](https://github.com/files-community/Files)
- [Lively](https://github.com/lively-community/lively)
- [GitHub 搜索：desktop widgets language:C#](https://github.com/search?q=desktop+widgets+language%3AC%23+stars%3A%3E300&type=repositories&s=stars)
- [uWidgets](https://github.com/creewick/uWidgets)
- [boring.notch](https://github.com/TheBoredTeam/boring.notch)
- [Atoll](https://github.com/Ebullioscopic/Atoll)
- [MewNotch](https://github.com/monuk7735/mew-notch)
- [NotchDrop](https://github.com/Lakr233/NotchDrop)
- [DynamicNotchKit](https://github.com/MrKai77/DynamicNotchKit)
- [DynamicNotch](https://github.com/jackson-storm/DynamicNotch)
- [vibe-notch](https://github.com/farouqaldori/vibe-notch)
- [ping-island](https://github.com/erha19/ping-island)
- [CodeIsland](https://github.com/wxtsky/CodeIsland)
- [coucou](https://github.com/Louis-CFM/coucou)
- [MioIsland](https://github.com/MioMioOS/MioIsland)
- [notchi](https://github.com/sk-ruban/notchi)
- [SuperIsland](https://github.com/shobhit99/SuperIsland)
- [QuotaView](https://github.com/Duoasa/QuotaView)
- [OpenYoink](https://github.com/MuQY1818/OpenYoink)
- [Maccy](https://github.com/p0deje/Maccy)
- [Ice](https://github.com/jordanbaird/Ice)
- [Stats](https://github.com/exelban/stats)
- [Stats issue #3786](https://github.com/exelban/stats/issues/3786)
- [AltTab](https://github.com/lwouis/alt-tab-macos)
- [Loop](https://github.com/MrKai77/Loop)
- [LyricsX](https://github.com/ddddxxx/LyricsX)
- [lyrimuse](https://github.com/Yudaotor/lyrimuse)
- [boring.notch 的窗口类](https://github.com/TheBoredTeam/boring.notch/blob/HEAD/boringNotch/components/Notch/BoringNotchWindow.swift)
- [MewNotch 的窗口类](https://github.com/monuk7735/mew-notch/blob/HEAD/MewNotch/View/Common/MewWindow.swift)
- [NotchDrop 的窗口类](https://github.com/Lakr233/NotchDrop/blob/HEAD/NotchDrop/NotchWindow.swift)
- [DynamicNotchKit 的面板类](https://github.com/MrKai77/DynamicNotchKit/blob/HEAD/Sources/DynamicNotchKit/Utility/DynamicNotchPanel.swift)
- [Zebar](https://github.com/glzr-io/zebar)
- [Zebar issue #293](https://github.com/glzr-io/zebar/issues/293)
- [EcoPaste](https://github.com/EcoPasteHub/EcoPaste)
- [EcoPaste issue #1397](https://github.com/EcoPasteHub/EcoPaste/issues/1397)
- [Pot](https://github.com/pot-app/pot-desktop)
- [Snow Shot](https://github.com/mg-chao/snow-shot)
- [Cap](https://github.com/CapSoftware/Cap)
- [Kando](https://github.com/kando-menu/kando)
- [ueli](https://github.com/oliverschwendener/ueli)
- [Rubick](https://github.com/rubickCenter/rubick)
- [CopyQ](https://github.com/hluk/CopyQ)
- [Flameshot 仓库](https://github.com/flameshot-org/flameshot)
- [Albert](https://github.com/albertlauncher/albert)
- [Vicinae](https://github.com/vicinaehq/vicinae)
- [Wox 2](https://github.com/Wox-launcher/Wox)
- [Wox 的更新日志](https://github.com/Wox-launcher/Wox/blob/master/CHANGELOG.md)
- [Espanso](https://github.com/espanso/espanso)
- [GitHub 搜索：dynamic island linux wayland](https://github.com/search?q=dynamic+island+linux+wayland&type=repositories)
- [Tide-Island-New](https://github.com/enhaoswen/Tide-Island-New)
- [ClassIsland](https://github.com/ClassIsland/ClassIsland)
- [ClassIsland issue #1928](https://github.com/ClassIsland/ClassIsland/issues/1928)
- [ClassIsland issue #880](https://github.com/ClassIsland/ClassIsland/issues/880)
- [Everywhere](https://github.com/Sylinko/Everywhere)
- [Everywhere issue #520](https://github.com/Sylinko/Everywhere/issues/520)
- [XerahS](https://github.com/ShareX/XerahS)
- [WaveDock](https://github.com/deshanFdo/bluetooth-AUX)
- [DevToys 2](https://github.com/DevToys-app/DevToys)
- [SourceGit](https://github.com/sourcegit-org/sourcegit)
- [OpenUtau](https://github.com/openutau/OpenUtau)
- [Wasabi Wallet](https://github.com/WalletWasabi/WalletWasabi)
- [Stability Matrix](https://github.com/LykosAI/StabilityMatrix)
- [Pinta](https://github.com/PintaProject/Pinta)
- [Nexus Mods App](https://github.com/Nexus-Mods/NexusMods.App)
- [awesome-avalonia](https://github.com/AvaloniaCommunity/awesome-avalonia)
- [GitHub 搜索：avalonia overlay language:C#](https://github.com/search?q=avalonia+overlay+language%3AC%23&type=repositories)
- [Ghostty](https://github.com/ghostty-org/ghostty)
- [Proton VPN 的 GitHub 组织](https://github.com/ProtonVPN)
- [Windows 客户端](https://github.com/ProtonVPN/win-app)
- [Unigram](https://github.com/UnigramDev/Unigram)
- [NordVPN 的 libtelio](https://github.com/NordSecurity/libtelio)
- [uniffi-bindgen-cs 仓库](https://github.com/NordSecurity/uniffi-bindgen-cs)
- [QuotaView 的 Windows 说明](https://github.com/Duoasa/QuotaView/blob/HEAD/Windows/README.md)
- [CodeIsland 的 Windows 说明](https://github.com/wxtsky/CodeIsland/blob/HEAD/windows/README.md)
- [libsignal](https://github.com/signalapp/libsignal)

**界面框架和打包工具的官方文档、博客、包页面**

- [KDE Plasma 小组件](https://develop.kde.org/docs/plasma/widget/)
- [Avalonia 的案例页](https://avaloniaui.net/success/fluent-search)
- [Avalonia 的厂商页面](https://avaloniaui.net/electron-compare)

**Linux 桌面、Wayland 协议和各项目的 Linux 文档**

- [Kando 的 Linux 安装文档](https://kando.menu/installation-on-linux/)
- [CopyQ 已知问题](https://copyq.readthedocs.io/en/latest/known-issues.html)
- [Vicinae 的 GNOME 说明](https://docs.vicinae.com/quickstart/gnome)
- [Espanso 的 Linux 安装页](https://espanso.org/docs/install/linux/)

**产品官网、工程博客、媒体报道和个人文章**

- [DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)
- [Avalonia 2022 年的案例](https://dev.to/avalonia/case-study-lunacy-2fg9)
- [Ghostty 的设计说明](https://ghostty.org/docs/about)
- [HandBrake 的 Windows 构建文档](https://handbrake.fr/docs/en/latest/developer/build-windows.html)
- [Telegram 应用页](https://telegram.org/apps)
- [Fork 的关于页](https://fork.dev/about)
- [少数派上的作者自述](https://sspai.com/post/117713)
- [Raycast 2.0 的技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)
- [InfoWorld 的介绍](https://www.infoworld.com/article/3709855/using-swift-with-winui-on-windows.html)
- [TechCrunch 报道](https://techcrunch.com/2026/10/22/arc-browser-sunsets-december-22-as-the-browser-company-doubles-down-on-dia/)
- [1Password 8 的回顾](https://1password.com/blog/1password-8-the-story-so-far)
- [Tailscale 的守护进程文档](https://tailscale.com/docs/reference/tailscaled)
- [Bitwarden 的内部 SDK 文档](https://contributing.bitwarden.com/architecture/sdk/internal)
- [Matrix 2.0 博客](https://matrix.org/blog/2023/09/matrix-2-0/)
- [Ockam：Swift 应用调用 Rust](https://dev.to/build-trust/how-we-built-a-swift-app-that-uses-rust-102f)
