# 桌面灵动岛（Dynamic Island）开源项目调研

> 日期：2026-11-12。问题：GitHub 上有哪些类似 Mac 或 Windows 的灵动岛（Dynamic Island）开源项目（不限 Star 数量）。范围：GitHub 全局检索（关键词：`"Dynamic Island" windows`、`"Dynamic Island" macOS`、`灵动岛`、`boring.notch`、`NotchDrop` 等技术栈与平台交叉组合）。相关任务：无（用户临时调研）。

> 2026-12-06 补充：下文有两处已经过时。ClassIsland 现在是 .NET 8 + Avalonia，发布 Windows、macOS、Linux 三个系统的安装包，不再是 WPF；DynamicWin 主仓库的默认分支已经不含源码，只用来放发布包。出处和更多项目见 [dotnet-rewrite-cross-platform.md](../platform/dotnet-rewrite-cross-platform.md)。

## 2026-12-12 更新：各平台用什么语言和框架

> 问题：GitHub 上的灵动岛都用什么语言和框架做，Windows、macOS、Linux 单平台和跨平台分别怎样。做法：用 50 多组关键词搜 GitHub，得到 2,955 个名称、简介或标签沾边的仓库；取 star 最多的 900 个（最低 2 star），用脚本读文件树、依赖清单和 README 判断框架；去掉手机、网页组件和演示后剩 **631 个桌面项目**。重点项目人工核对过，其余是自动归类，数量会有少量误差。star 数为当天查询。

### 结论

- **macOS 几乎清一色 Swift（SwiftUI + AppKit）**：297 个，占全部的 47%。头部项目无一例外。
- **Windows 没有统一答案**：C#（主要是 WPF）44 个，Rust 不用浏览器的 30 多个，Python 约 20 个，再加上一大批只发 Windows 版的 Tauri 和 Electron。新出的高 star 项目明显偏向 Rust 原生自绘。
- **Linux 看桌面环境**：Hyprland 用 Quickshell（QML），39 个；KDE 用 QML 小部件，14 个；GNOME 用 JavaScript 扩展，13 个。
- **跨平台主要是 Tauri（71 个）和 Electron（51 个）**，但其中很多实际只支持 Windows。
- **star 最高的跨平台岛没有共用界面**：coucou 在 Mac 上用 Swift，在 Windows 上用 Tauri。这样每个平台一套界面的有 25 个。
- **GPUI 有人用，但很少**：找到 2 个，都只有 3 star；另有一个用过后换掉了。

### 数量

| 技术 | 项目数 | 主要平台 |
|---|---|---|
| Swift（SwiftUI / AppKit） | 297 | macOS |
| Tauri（Rust + 网页界面） | 71 | Windows 为主，部分跨平台 |
| Electron | 51 | Windows 为主，部分跨平台 |
| Quickshell（QML） | 39 | Linux（Hyprland 等 Wayland 桌面） |
| C# WPF | 36 | Windows |
| Rust 自绘，只做 Windows（Direct2D 等系统接口） | 23 | Windows |
| Python（PySide6 / PyQt6 / Tk） | 20 | Windows 为主 |
| QML / Qt | 14 | Linux（KDE Plasma） |
| GNOME 扩展（JavaScript） | 13 | Linux |
| C++ | 11 | Windows 为主，Linux 少量 |
| C# WinUI 3 / WinForms | 6 / 2 | Windows |
| Rust Slint / egui | 6 / 3 | Windows 为主 |
| C# Avalonia | 4 | 跨平台 |
| Rust 自绘，跨平台 | 4 | Windows + macOS，部分含 Linux |
| Rust GPUI | 2 | macOS 一个，Windows 一个 |
| Flutter / Wails / Kotlin Compose / Rust GTK | 各 1 | — |
| 每个平台一套界面（多为 Mac 用 Swift，Windows 用 Tauri、Electron 或 WPF） | 25 | 跨平台 |

### 代表项目

**Windows**

| 项目 | star | 语言和框架 |
|---|---|---|
| [xiaotang-daozai](https://github.com/Renly1994/xiaotang-daozai)（岛仔） | 2,582 | Rust + egui / wgpu |
| [BrimDeck](https://github.com/MoFeng2223/BrimDeck) | 1,386 | C# + WPF |
| [fly-island](https://github.com/flyl1u/fly-island) | 1,362 | Tauri + React |
| [PixelPerch](https://github.com/Rover1218/PixelPerch) | 534 | Rust，直接调系统接口 |
| [eIsland](https://github.com/JNTMTMTM/eIsland) | 361 | 从 Electron 迁到 Tauri |
| [nabyscape](https://github.com/BillyNabil/nabyscape) | 343 | C# + WPF |
| [MacDock](https://github.com/wanghcongcong-lulu/MacDock) | 329 | C++20 + Direct2D |
| [NetSpeed-Dynamic](https://github.com/GEORGEWWWU/NetSpeed-Dynamic) | 324 | Tauri + Vue |
| [wisland](https://github.com/AsamiAkito/wisland) | 319 | Python + PySide6 |
| [Azr](https://github.com/Ericismee/Azr) | 316 | Rust，直接调系统接口 |
| [WinLand](https://github.com/luolangaga/WinLand) | 92 | C# + WinUI 3，有插件市场 |
| [macdesk](https://github.com/ibi6/macdesk) | 81 | 从 Electron 重写成 Rust + Direct2D |

**macOS**（全部是 Swift）

| 项目 | star |
|---|---|
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) | 11,584 |
| [Atoll](https://github.com/Ebullioscopic/Atoll) | 5,470 |
| [CodeIsland](https://github.com/wxtsky/CodeIsland) | 2,628 |
| [vibe-notch](https://github.com/farouqaldori/vibe-notch) | 2,530 |
| [NotchDrop](https://github.com/Lakr233/NotchDrop) | 2,142 |
| [ping-island](https://github.com/erha19/ping-island) | 1,155 |

例外很少，例如 [Dynamic-Island-Sketchybar](https://github.com/crissNb/Dynamic-Island-Sketchybar)（534）用 Shell 脚本配合 Sketchybar。

**Linux**

| 项目 | star | 语言和框架 |
|---|---|---|
| [Tide-island](https://github.com/enhaoswen/Tide-island) | 808 | Quickshell（QML），Hyprland |
| [impasto](https://github.com/andreumassanet/impasto) | 540 | Quickshell（QML），Hyprland |
| [ActivSpot](https://github.com/Devvvmn/ActivSpot) | 315 | Quickshell（QML），Hyprland |
| [Tide-Island-New](https://github.com/enhaoswen/Tide-Island-New) | 91 | Tide-island 的 C++ 重写版，直接用 Vulkan / OpenGL ES |
| [NotchNux](https://github.com/Adityasah2004/NotchNux) | 32 | GNOME 扩展（JavaScript） |
| [dynamic-island](https://github.com/Alnyz/dynamic-island) | 19 | KDE Plasma 6（QML） |

[Ax-Shell](https://github.com/Axenide/Ax-Shell)（1,558，Python + Fabric）是整套 Hyprland 桌面外壳，没计入上面的数量。

**跨平台**

| 项目 | star | 平台 | 做法 |
|---|---|---|---|
| [coucou](https://github.com/Louis-CFM/coucou) | 7,659 | Mac、Windows | 各写一套：Mac 用 Swift，Windows 用 Tauri |
| [ClassIsland](https://github.com/ClassIsland/ClassIsland) | 2,978 | 三平台 | 共用：C# + Avalonia（课表工具，岛式界面） |
| [Fuyu](https://github.com/TixXin/Fuyu)（浮屿） | 594 | Windows、Mac | 共用：Tauri + React |
| [isle](https://github.com/zickrian/isle) | 412 | GNOME、Windows | 各写一套：GNOME 用扩展加 GTK，Windows 用 Rust 原生程序 |
| [crest](https://github.com/andrealo20/crest) | 290 | Windows、Mac | 共用：Tauri + React |
| [QuotaView](https://github.com/Duoasa/QuotaView) | 262 | Mac、Windows | 各写一套：Mac 用 Swift，Windows 用 C# + WebView2 |
| [Ripple](https://github.com/TopMyster/Ripple) | 195 | 三平台 | 共用：Electron |
| [oyenza-studio](https://github.com/lucacadalora/oyenza-studio) | 195 | Windows、Mac | Rust 共用核心，两边各调系统绘图接口 |
| [agentbro](https://github.com/shirenchuang/agentbro) | 168 | Mac、Windows | 共用：Tauri |
| [DynamicRust](https://github.com/AndrewQng/DynamicRust) | 135 | 三平台 | Rust，三边各调系统绘图接口 |

### 用 GPUI 的项目

| 项目 | star | 情况 |
|---|---|---|
| [notchling](https://github.com/dtthaison/notchling) | 3 | macOS，GPUI 0.2.2，自己带了一份打过补丁的 GPUI。窗口层级和鼠标穿透用系统接口补 |
| [codenotch-windows](https://github.com/MakFly/codenotch-windows) | 3 | Windows，GPUI 0.2.2 + gpui-component。不抢焦点的标志自己补；穿透函数的注释写明没在 GPUI 的绘图方式下验证过 |
| [openNook](https://github.com/prodBirdy/openNook) | 18 | 1.x 用 GPUI，2026-11-07 的 2.0 改用 Rune（另一个 Rust 界面框架）。更新日志没写原因 |

### 能看出的趋势

- **从浏览器方案往原生搬的有实例**：macdesk 从 Electron 改成纯 Rust，eIsland 从 Electron 改成 Tauri，Tide-island 从 QML 改成 C++。没有系统统计过反方向的例子。
- **Windows 原生自绘的项目都拿内存当卖点**，以下都是**项目自己写的数字，没有复测，口径也不同**：PixelPerch 15–40 MB、DynamicRust 约 11 MB、[Wacisland](https://github.com/GEORGEWWWU/Wacisland) 约 3–4 MB（早期构建）、Azr 约 7 MB（单次截图）。它们的功能和插件能力比浮屿少，不能直接对比。

### 局限

- 只看公开仓库。Poni、exuupery/island、wizzly 等只放安装包，没算进数量。
- 没覆盖只有 0–1 star 的仓库，也没覆盖名称、简介和标签都不提灵动岛或刘海的项目（例如 [OpenTaskbar](https://github.com/alztrk/OpenTaskbar)，Rust + Direct2D）。
- 下面 2026-11-12 的清单有几处过时：FluidBar 现在是 SkiaSharp 画岛、Avalonia 画设置；agentbro 现在是 Tauri，支持 Windows；WinIslandProject/WinIsland 已打不开。

## 2026-11-12 的结论

1. **生态差异显著**：
   - **macOS**：大多基于 MacBook 屏幕物理刘海（Notch）或顶部状态栏延伸，主要使用 **Swift / SwiftUI + AppKit** 开发。代表作以硬件交互适配、文件暂存（AirDrop / Shelf）、媒体 HUD 和系统通知为主。
   - **Windows**：由于没有物理刘海，大多设计为位于屏幕顶部正中的胶囊型浮动窗口（Floating Pill/Overlay）。主要技术栈分为两大流派：**C# (.NET / WPF / WinUI)** 与 **Tauri (Rust + Web / WebView2)**。早期的 Electron 方案因内存占用大已较少被新项目采用。
2. **功能重合度高**：
   - 基础标配：媒体播放控制（SMTC / Spotify / Apple Music）、音量/亮度/电量系统 HUD、待办便签与剪贴板历史。
   - 进阶特色：文件暂存与中转架（File Shelf）、AI 编码代理监控（如 Claude Code / Codex 终端状态集成，如 Fuyu、agentbro、cc-island）、桌面宠物与插件扩展系统。

---

## 详细清单

### 一、Windows 平台灵动岛项目

| 项目名称与仓库 | 主要技术栈 | 核心定位与特色功能 |
|---|---|---|
| [TixXin/fuyu](https://github.com/TixXin/fuyu) (浮屿) | Tauri 2 + React 19 + Rust | 本项目。待办、笔记归档、剪贴板与文件中转、QQ/微信/多邮箱提醒、快捷翻译、AI Agent (Claude Code/Codex) 状态监控与审批、插件市场。 |
| [flyl1u/fly-island](https://github.com/flyl1u/fly-island) | Tauri + React + Rust | 浮屿的前身上游。轻量级 PC 灵动岛，支持 QQ/微信/邮箱提醒、媒体控制与剪贴板。 |
| [warpirate/pillar-dynamic-island-for-windows](https://github.com/warpirate/pillar-dynamic-island-for-windows) | Tauri + React + Rust | 开源胶囊岛，集成媒体控制、专注定时器、系统通知、硬件监控与本地私有 AI 助手。 |
| [649472774/win-dynamic-island](https://github.com/649472774/win-dynamic-island) | Tauri 2 + React + TS | Windows 桌面悬浮灵动岛，支持媒体播放状态、音量/电量 HUD、系统信息与文件暂存架。 |
| [ypyik0669/winfinger-windows-island](https://github.com/ypyik0669/winfinger-windows-island) (WinFinger) | WPF / .NET 8 (C#) | 结合刘海工具与悬浮岛，支持网速/内存实时展示，展开提供剪贴板历史、番茄钟、AI 对话、OCR 识字等六功能面板。 |
| [BillyNabil/nabyscape](https://github.com/BillyNabil/nabyscape) | C# (.NET) + WPF | 强调极低 CPU/内存占用与零遥测隐私，包含媒体控制、音频波形可视化、便签、剪贴板与本地日历。 |
| [H7gamer/d-island](https://github.com/H7gamer/d-island) | WPF / .NET 8 (C#) | 桌面覆盖层，支持音乐播放控制、天气预报、日历、待办事项、便签、文件暂存架与系统警报。 |
| [Doulor/FluidBar](https://github.com/Doulor/FluidBar) | .NET 10 / C# 14 + SkiaSharp | 分层窗口自绘，高度模仿 macOS 动态岛视觉，包含媒体、系统状态、剪贴板与插件市场模式。 |
| [FlorianButz/DynamicWin](https://github.com/FlorianButz/DynamicWin) / [59xa/DynamicWin](https://github.com/59xa/DynamicWin) | C# (.NET) + WPF + SkiaSharp | 灵感源于 macOS NotchNook 与 iOS 灵动岛，支持快捷键展开、多功能小组件（天气/倒计时/剪贴板/文件架）。 |
| [WinIslandProject/WinIsland](https://github.com/WinIslandProject/WinIsland) | Rust (原生) | 采用 Rust 开发的高性能 Windows 灵动岛组件，主打简洁原生与无追踪遥测。 |
| [sadeeshasathsara/dynamic-island-on-windows](https://github.com/sadeeshasathsara/dynamic-island-on-windows) | WPF + WinRT (C#) | 侧重 Windows 11 原生 Toast 通知拦截与 iOS 风格弹出动效。 |
| [rajsriv/dynamic-island-for-windows](https://github.com/rajsriv/dynamic-island-for-windows) | Python + PyQt6 | 基于 PyQt6 实现的动态胶囊，具备弹性物理动效和模块化状态胶囊。 |
| [ClassIsland/ClassIsland](https://github.com/ClassIsland) | C# / WPF | （细分场景衍生）基于灵动岛交互风格设计的班级课表与课间提醒多媒体悬浮岛。 |

---

### 二、macOS 平台灵动岛 / Notch 交互项目

| 项目名称与仓库 | 主要技术栈 | 核心定位与特色功能 |
|---|---|---|
| [TheBoredTeam/boring.notch](https://github.com/TheBoredTeam/boring.notch) | Swift / SwiftUI | macOS 上知名度极高的开源刘海岛（GPL-3.0）。支持悬浮展开、媒体控制（封面与波形）、日历会议提醒、电池、文件 AirDrop 暂存、镜像检查与自定义 HUD。 |
| [Ebullioscopic/Atoll](https://github.com/Ebullioscopic/Atoll) (原 DynamicIsland) | Swift / SwiftUI | 将 MacBook 刘海转变为操作控制中心，支持媒体控制（Spotify/Apple Music/Cider）、系统硬件状态（CPU/GPU/内存）、计时器与剪贴板历史。 |
| [Lakr233/NotchDrop](https://github.com/Lakr233/NotchDrop) | Swift / AppKit | 专注于把屏幕刘海变为“文件暂存架”与 AirDrop 拖放中转站，支持自动保留期与快捷拖放。 |
| [jackson-storm/DynamicNotch](https://github.com/jackson-storm/DynamicNotch) | Swift / SwiftUI | 流体物理动效刘海岛，支持系统事件（电池/Wi-Fi/蓝牙）、下载进度、录屏指示、硬件 HUD 以及无刘海 Mac 的浮动胶囊模式。 |
| [sayweer/dynamicIsland](https://github.com/sayweer/dynamicIsland) | Swift / SwiftUI | 开源刘海实用工具，主打文件拖拽暂存区、AirDrop 投放区与剪贴板管理。 |
| [AdityaKasal/NotchIsland](https://github.com/AdityaKasal/NotchIsland) | Swift / SwiftUI | 灵感源于 Boring Notch，具有鼠标悬停展开、实时动态事件（Live Activities）与多活动折叠堆叠。 |
| [eliasemon/mac-island](https://github.com/eliasemon/mac-island) | Swift / SwiftUI | 模块化 Mac 灵动岛，包含实时媒体控制、音频频谱可视化、番茄钟、硬件遥测监控与临时文件架。 |
| [vendavalsc/Shima](https://github.com/vendavalsc/Shima) | Swift | 针对现代 macOS 优化的极轻量级刘海岛，强调空闲 CPU 占用接近 0%。 |
| [shirenchuang/agentbro](https://github.com/shirenchuang/agentbro) | Swift / Web | 专为 AI 编码助手（Claude Code、Codex 等）设计的 macOS 灵动岛，实时汇总 Agent 工具调用状态与完成通知。 |
| [bistin/cc-island](https://github.com/bistin/cc-island) | Swift | 针对终端命令行 AI 工具（Claude Code 等）的刘海状态展示器。 |
| [bring-shrubbery/dynamic-landing](https://github.com/bring-shrubbery/dynamic-landing) | Swift / SwiftUI | 贴靠屏幕顶边缘或刘海的动态展开胶囊组件。 |
| [govijr/DynamicNotch-MacOS](https://github.com/govijr/DynamicNotch-MacOS) | Swift (Package) | 面向开发者的 SwiftUI + AppKit 刘海胶囊开发包与状态调度控制器。 |
| [duongductrong/NotchKit](https://github.com/duongductrong/NotchKit) | Swift (Package) | 专注于单形状变形动画（Shape Morphing）的 macOS 刘海 UI 库。 |

---

### 三、跨平台项目（Windows / macOS / Linux）

| 项目名称与仓库 | 主要技术栈 | 核心定位与特色功能 |
|---|---|---|
| [TopMyster/Ripple](https://github.com/TopMyster/Ripple) | Node.js / Electron | 跨平台桌面通知中枢与微件系统，提供静止（Still）、快速（Quick）、大号展开（Large）三种形态。 |

---

## 来源

1. [GitHub: TheBoredTeam/boring.notch](https://github.com/TheBoredTeam/boring.notch)
2. [GitHub: Ebullioscopic/Atoll](https://github.com/Ebullioscopic/Atoll)
3. [GitHub: Lakr233/NotchDrop](https://github.com/Lakr233/NotchDrop)
4. [GitHub: jackson-storm/DynamicNotch](https://github.com/jackson-storm/DynamicNotch)
5. [GitHub: shirenchuang/agentbro](https://github.com/shirenchuang/agentbro)
6. [GitHub: sayweer/dynamicIsland](https://github.com/sayweer/dynamicIsland)
7. [GitHub: warpirate/pillar-dynamic-island-for-windows](https://github.com/warpirate/pillar-dynamic-island-for-windows)
8. [GitHub: 649472774/win-dynamic-island](https://github.com/649472774/win-dynamic-island)
9. [GitHub: ypyik0669/winfinger-windows-island](https://github.com/ypyik0669/winfinger-windows-island)
10. [GitHub: BillyNabil/nabyscape](https://github.com/BillyNabil/nabyscape)
11. [GitHub: Doulor/FluidBar](https://github.com/Doulor/FluidBar)
12. [GitHub: FlorianButz/DynamicWin](https://github.com/FlorianButz/DynamicWin)
13. [GitHub: TopMyster/Ripple](https://github.com/TopMyster/Ripple)
14. [GitHub: flyl1u/fly-island](https://github.com/flyl1u/fly-island)
15. [GitHub: TixXin/fuyu](https://github.com/TixXin/fuyu)
