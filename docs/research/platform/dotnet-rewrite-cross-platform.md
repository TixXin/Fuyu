# 用 C# / .NET 重写浮屿：还能不能跨 Windows、macOS、Linux，C# + Swift 两套代码行不行

> 日期：2026-12-06。问题：如果把整个浮屿用 C# / .NET 重写（参考项目是 whoissaaif/desk-widgets 和 fediaFedia/BigSurRainmeter），还能不能做到 Windows、macOS、Linux 三个系统跨平台；或者改成 Windows 用 C#、macOS 用 Swift 分开两套代码行不行；要求多调研同类开源项目，给出报告和方案。范围：GitHub（仓库页、README、源码文件、issue、PR、讨论、发布页；用 `gh api repos/<所有者>/<仓库>` 及其 `/languages`、`/releases/latest`、`/contributors` 读星标、许可、日期、贡献者；仓库搜索「dynamic island language:C#」「desktop widgets language:C# stars:>300」「avalonia launcher」「avalonia clipboard」「avalonia screenshot」「avalonia widgets desktop」「avalonia overlay」「dynamic island linux wayland」；issue 搜索 `repo:X wayland in:title,body type:issue`，以及在两个参考仓库里搜 mac、linux、cross-platform）；Microsoft Learn 和 .NET 支持政策页；Avalonia、Uno Platform、Velopack、Tauri 的官方文档和博客，Avalonia 的原生层源码；NuGet、docs.rs；Apple 开发者文档和论坛；wayland.app 的协议支持表、xdg-desktop-portal 文档、GNOME 和 KDE 的论坛与缺陷跟踪；Raycast、1Password、GitHub、DevToys、Devolutions、Fluxzy、Hopp 等的工程博客；InfoQ、The Register、Windows Latest、少数派、V2EX、博客园；「Tauri 改 Avalonia」这类迁移记录中英文各搜了一轮。另外对本仓库做了只读统计（`git ls-files`、`grep`、`wc -l`）。**没有做任何实测**：内存、体积、启动时间全是别人的数字，口径不一，只能看量级。相关任务：无

> 读法：没有标记的事实是调研时打开原页读到的；标「摘要」的只读了搜索结果里的摘要，没有打开原页；标「未核实」的没有找到可靠来源，不能当事实用；标「推断」「估计」的是分析，不是事实；「仓库测量」指 2026-12-06 对本仓库做的只读统计。本文由本次调研的八份分项记录汇总而成（分项记录没有入库），文中说「两份分项记录不一致」指的是它们之间的出入。星标数、版本号、下载量、价格都是 2026-12-06 查的，会变。

> 相邻的既有调研：[桌面框架普查](desktop-frameworks.md)（2026-11-14，只看 Windows 和 macOS）、[原生界面类细项](desktop-frameworks-native.md)、[原生界面下的插件架构](../plugin/native-plugin-architecture.md)、[桌面灵动岛开源项目](../product/dynamic-island-desktop-projects.md)、[macOS 刘海岛应用](../macos/macos-notch-apps.md)、[内存与性能](memory-and-performance.md)、[macOS 系统 API](../macos/macos-platform-apis.md)。本文的结论和它们一致（都是留在 Tauri），只补它们没有的：Linux、.NET 各方案的细节、C# + Swift 两套代码。和它们不一致的几处事实集中写在「详细」第 9 节。全部项目的普查表在 [dotnet-rewrite-cross-platform-projects.md](dotnet-rewrite-cross-platform-projects.md)。

## 结论

**第一个问题：整个用 C# / .NET 重写，还能不能三个系统都跑？技术上能，但到不了「三个系统一样完整」，也不建议这么做。**

- **能到什么程度**。Windows 和 macOS 能做完整。Linux 要分两种显示协议：在 X11（老一代协议，应用可以自己决定窗口放在哪、要不要置顶）下能做完整；在 Wayland（新一代协议，为了安全不让普通应用自己摆窗口、请求置顶、收全局按键、在后台读剪贴板）下只能做一部分，其中 GNOME 桌面最差。这个上限是 Wayland 定的，用 C#、Rust 还是别的语言都一样。
- **靠哪个框架**。一份 C# 界面代码同时把三个桌面系统当正式目标的，现实里只有 Avalonia（.NET 的跨平台界面框架，自己画界面，不用系统控件）。微软自己的 MAUI 没有 Linux，WPF 和 WinUI 只有 Windows。
- **两个参考项目帮不上跨平台的忙**。desk-widgets 用的是只存在于 Windows 的那套 C#（.NET Framework 4 + WinForms），BigSurRainmeter 是 Rainmeter 的皮肤、仓库里没有 C# 源码。照它们的技术路线走，得到的是比现在更绑死 Windows 的应用。
- **同类里没有成熟的先例**。用 .NET 写的灵动岛有十几个，全部只支持 Windows。做到三个系统的 .NET 悬浮类应用只找到三个：ClassIsland（Linux 只支持 X11）、Everywhere（Linux 交给社区维护）、XerahS（还没到 1.0）。知名的 Windows .NET 工具被要求跨平台时，要么拒绝（Flow Launcher），要么离开 .NET（Wox 2 改成 Go）。
- **代价和收益对不上**。浮屿现在手写代码约 46 万行，其中界面约 22.4 万行、插件平台约 6 万行都是 JavaScript，.NET 运行不了，只能重写或者继续内嵌 WebView（应用里内嵌的浏览器内核）和 Node。而现在 Windows 上 330 MB 内存几乎都在 WebView 里：只要为了保住插件把 WebView 留下，换成 .NET 内存就降不下来。

**第二个问题：Windows 用 C#、macOS 用 Swift 分开两套代码，行不行？两套代码什么都不共享，不行；共享现有的 Rust 核心，做得出来，但对浮屿不划算，而且这条路上没有 Linux。**

- **不共享核心**：每个功能要设计两遍、实现两遍、测两遍。公开讲过这件事的团队结论一边倒（GitHub Desktop、1Password、Raycast、Devolutions 都从两套原生收了回来）。还活着的例子只有 Fork 这种「两个人各管一个系统」的结构，和一个人刚用 AI 补出第二个平台首版的 Mole。
- **共享 Rust 核心**：这是两套原生里唯一有多家先例的形态（Ghostty、HandBrake、NordVPN、Proton VPN）。浮屿的 Rust 代码大约六成能原样留下。但插件界面只要还想「往任何窗口加任何界面」，就得留在 WebView 里，结构就变回 Raycast 2.0 那种「原生外壳 + WebView + Node」，和浮屿现在一样，内存不降，界面却要写两遍。

**建议：留在 Tauri（现在的方案，Rust 写的外壳加系统自带的 WebView），不做整体重写。** 想要的好处（省内存、岛窗口更原生、上 Linux、用上 C#）都有比重写便宜的拿法，见下面「按目的选」和「方案」。

### 四条路线放在一起看

| | 留在 Tauri（现状） | .NET + Avalonia 单套代码 | C# + Swift，不共享核心 | C# + Swift，共享现有 Rust 核心 |
|---|---|---|---|---|
| 要重写多少 | 不重写。上 Linux 是新增一套系统模块（现在 Linux 专用代码是 0 处） | 界面约 22.4 万行全部重写；Rust 约 16.3 万行要么改写成 C#，要么编成库留用；526 个命令的桥重做；228 个回归页和快照作废 | 界面重写两遍；Rust 里约 14.8 万行通用逻辑也要用 C# 和 Swift 各写一遍（推断） | 界面重写两遍；Rust 约六成行数所在的文件不碰 Tauri，可以留；526 个命令的边界要在两种语言里各生成一遍；约 1.56 万行窗口代码搬进两个外壳 |
| Windows | 已做完大部分：108 项功能里 83 项已支持 | 能做完整，系统绑定是微软官方的；没有找到用 Avalonia 做悬浮岛的公开项目来印证细节 | 能做完整；WPF 的透明窗口自带按像素穿透 | 同左 |
| macOS | 已在真机运行：52 项已支持，37 项开发中 | 受限：岛窗口要自己把 Avalonia 的窗口改成 NSPanel（macOS 上能设成不抢焦点、浮在全屏应用上面的辅助窗口类型），没有找到 .NET 项目做成过 | 最好：NSPanel 是正路，刘海尺寸有公开接口 | 同左 |
| Linux：X11（也是 XWayland 回退时的表现） | Tauri 能出 Linux 包，同类 Tauri 项目有先例；浮屿没做过 | X11 是 Avalonia 的默认后端，能做完整；置顶以外的窗口增强要自己写 Xlib 调用 | 没有。要做等于第三个完整应用 | 没有。要做是第三套界面，核心能复用 |
| Linux：Wayland 的 KDE 和 wlroots 系 | 受限：岛要用 layer-shell 协议，需要自己接；全局快捷键、剪贴板各走各的协议 | 受限且更弱：Avalonia 的原生 Wayland 后端是实验性的，不能定位窗口，没有 layer-shell；实际只能跑在 XWayland 里 | 没有 | 没有 |
| Linux：Wayland 的 GNOME | 独立应用做不了岛的置顶和定位；只能跑在 XWayland 里，或另写一个 GNOME Shell 扩展 | 同左 | 没有 | 没有 |
| 岛窗口质量 | 靠 tauri-nspanel 和 Win32 补丁已拿到大部分行为；按岛的形状穿透、改尺寸时窗口和内容同帧是弱项（推断） | Windows 好；macOS 是四条路里最弱的 | 最好 | 最好 |
| 内存 | Windows 收起闲置约 330 MB（2026-11-06 实测），几乎都在 WebView2；macOS 上 Tauri 空应用约 97 MB（别人的基准） | 没有实测。完全不带 WebView 估计 100–200 MB；为插件把 WebView 放回来后估计回到 230–400 MB；macOS 上没有可省的 | 外壳本身几十 MB，前提是放弃 JS 插件 | 外壳几十 MB 加 Node 宿主；插件界面只要还在 WebView 里，就回到 Raycast 2.0 的 350–450 MB 一档 |
| 现有 JS 插件生态 | 完整保留 | 只有「每个窗口留一个 WebView + 保留 Node 宿主」才保得住；否则只剩后台逻辑，或整个作废 | 基本作废 | 后台部分保留；界面部分要在「留 WebView」和「改成宿主来画」里选 |
| 长期维护成本 | 一份界面，一份逻辑；Windows 的窗口行为要真机验证；三种 WebView 的差异要自己兜 | 一份界面，一份逻辑；每个系统一份原生窗口代码照旧要写；在 Mac 上开发时官方热重载要付费 | 最高：每个功能写两遍、测两遍，两边版本容易走偏 | 逻辑一份，界面两份；多两套绑定生成器要跟着升级 |
| 同类先例 | 浮屿自己；Raycast 2.0 是同样的结构；Zebar、Pot、coucou 是出了 Linux 版的 Tauri 同类 | 普通窗口应用很多；悬浮岛这类只有 ClassIsland、Everywhere、XerahS，Linux 都不完整 | Fork、Mole；QuotaView、CodeIsland 的 Windows 版都是降级版 | Ghostty、HandBrake、Proton VPN 等；带「JS 插件画界面」的没有 |

几个第一次出现的词：XWayland 是 Wayland 桌面里兼容运行 X11 程序的那一层；wlroots 是 Sway、Hyprland 这类桌面共用的底层库；layer-shell 是一个 Wayland 扩展协议，让面板、停靠栏这类程序把窗口固定在屏幕边缘的某一层上，GNOME 不实现它；WebView2 是 Windows 上基于 Edge 的 WebView。表里每一格的出处在「详细」对应的小节，标了「推断」「估计」的不是实测。

### 这两个参考项目能借什么

能借的是产品思路，不是技术。desk-widgets 值得看的是：一个小组件就是一个源文件、用 PR 审核加哈希校验管理的小组件画廊、接口版本闸门、只在内容变化时重绘并在锁屏时暂停、按显示器的相对位置保存、用壁纸缩略图做假毛玻璃。BigSurRainmeter 值得看的是四档尺寸体系、全局主题变量和小组件挑选器。

不能借的有三样。第一，desk-widgets 的窗口做法是把小组件压在桌面最底层，和悬浮岛要的「置顶、不抢焦点、贴刘海」正好相反。第二，它「运行时编译 C# 源码并完全信任地加载」的插件做法带来了杀毒软件误报和没有沙箱两个后果，而且它的小组件接口直接暴露 Windows 专有的绘图类型，57 个社区小组件换了宿主也到不了别的系统。第三，BigSurRainmeter 的图片和字体有许可限制（皮肤标的是禁止商用的 CC BY-NC-SA 3.0，字体是 Apple 的 SF Pro）。细节和出处见「详细」第 2 节。

### 按目的选

| 真正想要的 | 证据怎么说 | 最便宜的拿法 |
|---|---|---|
| 省内存 | 330 MB 几乎都在 WebView2，Rust 主进程只有 16 MB；换宿主语言后只要 WebView 还在，这部分就还在；macOS 上本来就低 | 不换框架：让隐藏窗口的 WebView 真正休眠、少开 WebView（已有任务 D117、D47、D48）。做完仍不够，再做「只有岛」的原生小样量一次 |
| 岛窗口更原生 | macOS 上浮屿已经通过 tauri-nspanel 用上 NSPanel；剩下的差距在按形状穿透和改尺寸同帧 | 不换语言：只把岛窗口这一层做成原生层，其余窗口不动，量完手感再说（推断） |
| 上 Linux | 上限由 Wayland 决定，和语言无关；Wayland 相关的现成库 Rust 比 .NET 多 | 在现有 Tauri 上加 Linux 模块，先做 X11 和 XWayland |
| 想用 C# 生态 | C# 比 Rust 明显更顺手的只有 Windows 的系统绑定，而浮屿的 Rust 版在 Windows 上已经全部跑通；在 Mac 上写 C# 的日常体验比现在差一档 | 不重写。确实要用某个 .NET 库时，把它做成独立进程接进来，Fluxzy 就是「Tauri 外壳 + .NET 引擎进程」（推断） |

## 方案

### 一、建议路线：留在 Tauri，把想要的好处拆开单独拿

理由有四条，都来自「详细」里的证据。

第一，重写拿不到最想要的东西。内存在 WebView2 里，不在 Rust 里；插件平台要求界面是网页，WebView 就得留着；留着 WebView，换成 .NET 或两套原生外壳之后内存和现在同一量级。Raycast 2.0 走的正是「原生外壳 + WebView + Node」，内存比它自己的原生版还高（详细第 7 节）。

第二，现有资产换不过去。约 46 万行手写代码、526 个命令、228 个回归页、2,065 个 Rust 测试、已经跑通的 Windows 和 macOS 私有接口绕法，重写后都要重新写、重新验（详细第 1、8 节）。

第三，先例的方向相反。为了跨平台，Wox 离开了 .NET，Raycast 把 .NET 只留作 Windows 外壳；留在 .NET 的 Flow Launcher 和 Playnite，代价是不跨平台（详细第 5、8 节）。

第四，上 Linux 不需要重写。Linux 的难点在 Wayland，换语言不会变容易；Rust 这边能借的库反而更多（详细第 3.3 节）。

| 步骤 | 做什么 | 这一步证明什么 |
|---|---|---|
| 1 | 先定目的：对照上面「按目的选」，确认要的是内存、岛的手感、Linux 还是 C# | 是否真的需要动技术栈。四个目的里没有一个只能靠重写拿到 |
| 2 | 内存：把 WebView 侧已经立项的事做完，并在正式构建上量。包括隐藏窗口同步 `IsVisible`（D117）、长跑测量（D47）、决定 `MemoryUsageTargetLevel` 的去留（D48），见[内存与性能](memory-and-performance.md) | 330 MB 里有多少不换框架就能拿回来。量出来的数字是以后所有对比的基线 |
| 3 | 岛窗口：在现有结构里做一个「只有岛是原生层」的小样（macOS 已有 NSPanel，Windows 用一个独立的分层窗口），其余窗口不动 | 岛的手感差距是不是窗口层造成的，原生层能省多少内存。结果好就沿这条路一点点做，不需要换语言 |
| 4 | 如果要 Linux：按下面第三部分的顺序在现有技术栈上加 | Linux 用户有多少，X11 和 XWayland 这一档够不够用 |
| 5 | 只有第 2、3 步做完仍不满意，才做第二部分的 .NET 小样 | .NET 路线里两个最大的未知数（内存、macOS 和 Linux 上的岛窗口）是否成立 |
| 6 | 小样通过后真要迁，也按「一次换一块、每一步照常发版」的方式，不做一次性切换 | 每一步都能回退。GitHub Copilot 运行时的移植就是 128 个小 PR，期间照常发了 135 个版本（详细第 8 节） |

第 3 步和既有调研的建议一致：[原生界面下的插件架构](../plugin/native-plugin-architecture.md)建议过「先做只有岛的小样量内存，再决定」。

### 二、如果仍想试 .NET：先做一个限时小样，再谈重写

小样只回答本次调研里标为「没有先例」或「没有实测」的问题，不做功能。

**做什么。** 用 Avalonia 12.2 和 .NET 10 做三样东西：一个岛窗口（收起条加展开面板，带开合动画和背景模糊）、一个平时隐藏的第二窗口、三种可切换的配置。配置一是纯 Avalonia；配置二加一个 Avalonia 的 WebView 控件，里面放浮屿现有的一个 React 页面；配置三再接上浮屿现有的 Node 插件宿主（不改它）。发布方式用普通的 JIT（运行时编译），另出一份 Native AOT（提前编译成本机代码，启动快、占用小，但不能在运行时加载别的程序集）只用来看下限，因为带运行时插件的应用用不了它。

**在哪些系统上跑。** Windows 11 真机（Mole 的作者提醒过，虚拟机反映不了高分屏等真实表现）；带刘海的 MacBook（Avalonia 的支持分级表里还没有列 macOS 27，所以 27 也要跑一遍）；Linux 三种会话：纯 X11、GNOME 的 Wayland 会话（程序跑在 XWayland 里）、KDE Plasma 的 Wayland 会话（同样跑在 XWayland 里，再用 Avalonia 的原生 Wayland 后端试一次）。

**量什么、怎样算通过。**

| 项目 | 怎么量 | 通过的标准 | 不通过说明什么 |
|---|---|---|---|
| 闲置内存 | 三种配置各自放置几分钟后，把所有进程的私有内存加起来；同一台机器上同样状态的浮屿也量一遍。Windows 和 macOS 都量 | 配置一不高于 200 MB（本次调研估计区间 100–200 MB 的上限）；配置三比同机的浮屿低三分之一以上。这两个门槛是本文定的，不是行业标准 | 「换 .NET 省内存」不成立。配置三不达标就说明只要保留插件，内存和现在同一量级 |
| 启动和体积 | 冷启动到岛出现的时间；JIT 自带运行时和 Native AOT 两种发布的包大小 | 只记录，不作为通过条件。别人的数字是 JIT 冷启动约 1.6 秒、自带运行时约 75 MB | — |
| macOS 岛窗口 | 逐条看：点岛时前台应用不失去焦点；能盖在别的应用的全屏空间上；切换桌面时一直在；高过菜单栏、贴住刘海；岛形状以外的透明区域点击能穿过去；背景模糊；开合动画时窗口和内容不撕裂；把 Avalonia 的窗口换成 NSPanel 之后连续运行一小时不崩 | 全部做到 | 这些在现在的 Tauri 版里已经在真机跑通。有一条做不到，.NET 单套代码这条路就不如现状 |
| Windows 岛窗口 | 不激活、透明、按岛的形状穿透三样同时开时，和 Avalonia 默认的合成方式有没有冲突；开合动画逐帧改窗口尺寸抖不抖；所有虚拟桌面上都在 | 全部做到 | Windows 是 .NET 最强的一侧，这里出问题基本可以直接停 |
| Linux：X11 和 XWayland | 置顶、定位、所有工作区可见、不抢焦点；岛以外区域的点击穿透（X11 的输入区域）在 GNOME 和 KDE 下是否生效；分数缩放下发不发虚；没有合成器的窗口管理器下透明岛变成什么样 | 三种会话下置顶、定位、不抢焦点、穿透都成立 | Linux 连「X11 这一档」都拿不稳。ClassIsland 在 KDE 的 XWayland 下有频繁崩溃的报告，值得重点看 |
| Linux：XWayland 的已知短板 | 原生 Wayland 窗口在前台时全局快捷键是否失效；剪贴板监听是否只在 X11 窗口有焦点时工作 | 只记录。预期是失效，记下来决定要不要提供「命令行触发 + 用户在系统设置里绑键」这种绕法 | — |
| Linux：原生 Wayland | 用 Avalonia 的 Wayland 后端确认窗口能不能定位 | 只记录。读源码的结论是不能 | — |

**时间。** 既有调研对同类小样（只做 Windows 和 macOS）的估计是两三天到三五天（[原生界面类细项](desktop-frameworks-native.md) 6.5、[原生界面下的插件架构](../plugin/native-plugin-architecture.md)）。这里多了 Linux 三种会话，本文估计放到一周左右，超过就按不通过处理。这是估计，依据只有上面两个数。

**通过之后还剩什么。** 小样通过只说明窗口层和内存这两个最大的未知数成立。重写之前还要回答两件事：插件界面留在 WebView 里还是改成宿主来画（详细第 6 节）；用什么当重写时的「裁判」，因为现有的回归页和快照是针对 React 界面的，换成 XAML 界面后全部作废（详细第 8 节）。

### 三、加 Linux：现在的技术栈和 .NET 各要什么，按什么顺序

**在现在的技术栈上要做的。** 浮屿的 Rust 代码里 `target_os = "linux"` 是 0 处，从没出过 Linux 包（仓库测量）。要补的是和 `win32` 模块（8,307 行）、`macos` 模块（7,140 行）并列的第三套系统模块，以及各功能里的系统分支：岛窗口、托盘、全局快捷键、媒体信息、剪贴板监听和模拟粘贴、截图、读系统通知、凭据、开机自启。已经有的 35 处 `cfg(unix)` 分支（进程组、符号链接）和给 macOS 写的 `.sh` 钩子脚本可以直接受益（推断）。Tauri 在 Linux 上用的 WebView 是 WebKitGTK，要预留处理它的显卡兼容问题的时间。更新清单 `latest.json` 要加 Linux 的平台键，这是对外契约的变更（推断，参照 macOS 适配时加 darwin 键的做法）。

**在 .NET 上要做的。** 先把整个应用重写完，然后同样要写上面这套 Linux 系统模块。.NET 这边能直接用的有 Avalonia 的 X11 后端、D-Bus 库 Tmds.DBus.Protocol、全局键鼠钩子库 SharpHook、打包更新工具 Velopack（Linux 上只出 AppImage）；Wayland 这边只有一个自己标着「开发中」的协议绑定 NWayland，Avalonia 的 Wayland 后端也没有 layer-shell。Rust 这边有 gtk4-layer-shell 的绑定、portal 封装库 ashpd、用 layer-shell 的 Tauri 插件（三项都是摘要）。所以同样的 Linux 工作，在 .NET 上能借的更少，前面还多一次重写。

**顺序。** 本次调研里两份互相独立的分项记录给了同一个顺序：

1. **先做 X11 和 XWayland。** 在这一档里置顶和定位按 X11 的老规则工作。媒体信息（MPRIS，Linux 上播放器暴露「正在播放」和控制的标准接口）、读系统通知、凭据存储都走 D-Bus（Linux 桌面的进程间通信总线），和显示协议无关，一次做完两边都能用。已知的短板是全局快捷键只在 X11 窗口有焦点时生效（摘要），所以要提供一个命令行触发方式，让用户在系统设置里自己绑键，Pot、ueli、Kando 都是这么做的。
2. **再做 KDE 和 wlroots 系（Hyprland、Sway、niri、COSMIC）的原生 Wayland。** 这些桌面有 layer-shell，可以做出顶部居中、不拿键盘焦点的岛；有 ext-data-control 协议可以做剪贴板历史；KDE 和 Hyprland 有全局快捷键的 portal（桌面提供给应用的一组受控接口）。各家仍有缺口：Sway 用的 portal 没有全局快捷键，KDE 的前台窗口检测要走它专有的途径。
3. **GNOME 放最后。** GNOME 不实现 layer-shell，也不实现剪贴板管理协议。岛的置顶定位、剪贴板监听、前台窗口检测都只能靠自己写并长期维护一个 GNOME Shell 扩展（JavaScript，跟着 GNOME 每半年一次的接口变动走），托盘还要用户自己装扩展。Kando、CopyQ、Vicinae 在 GNOME 上都是随应用附带一个自家扩展。不写扩展的话，GNOME 用户就停在第 1 步的 XWayland 这一档。

**值不值得。** 从同类项目最新一版的 GitHub 下载量推算，Linux 大约占 7%–17%（本次调研的估计，发行版仓库和 Flatpak 的下载不在里面，会低估）。同时多个项目选择「官方不做 Wayland」或「Linux 交给社区」。出处见详细第 3.3 节。

### 四、不管走哪条路都不能丢的东西

下面这些来自仓库测量和仓库自己的[对外契约](../../architecture/contracts.md)、[数据存储](../../architecture/data-storage.md)文档。任何路线的计划都要先回答它们怎么保住。

| 类别 | 现状 | 换技术栈时的风险 |
|---|---|---|
| 设置和各功能开关 | 存在 WebView 的 `localStorage` 里，`fuyu-*` 的键去重后 108 个；应用数据目录有 `settings.json` 镜像和备份 | 换 WebView 宿主后 `localStorage` 的存储位置会变，要迁移或兼容读取；可以从 `settings.json` 镜像读 |
| 其他用户数据 | `todos.json`、`file-shelf.json`、剪贴板历史（JSON 或 SQLite）、`plugins-v3/plugins.yml`、`agent-status.json`、同步状态、歌词缓存等，数据目录文件名约 60 项 | 文件名和格式是对外契约，不能改 |
| 密钥 | Windows 凭据管理器、macOS 钥匙串里的邮箱授权码、翻译密钥、日历和 WebDAV 密码、各家 API Key | 条目名不能变；macOS 上签名身份变了会重新弹授权（[macOS 系统 API](../macos/macos-platform-apis.md)） |
| 应用身份 | 应用标识 `com.tixxin.fuyu`、开机自启注册表值 `Fuyu`、旧名（FocuSD、fly-island）兼容代码 | 换安装和更新工具时最容易被改掉 |
| 自动更新 | 更新端点和 `latest.json` 用的是 Tauri 更新器的格式 | 换框架就是换更新器，老用户要靠一个过渡版本迁过去。Fluxzy 换更新器后「有些老用户再也没升上来」，Hopp 因为这一条决定不换框架 |
| 和界面之间的桥 | 526 个命令名和参数名、58 行事件名、11 个固定窗口 label 加 4 个前缀 | 界面如果保留，这层契约要原样保留；界面不保留，就是连前端一起换 |
| 插件生态 | 27 个内置插件、16 个官方插件目录（文档称 12 个已上架签名索引，其余未核实）、Node + Cordis 的宿主、插件命令行和市场工具约 2.1 万行 | 界面不再是网页，插件的界面部分就没有地方画；改成 .NET 插件等于生态清零（详细第 6 节） |
| 测试 | 390 个单元测试文件、81 个脚本测试、110 个包内测试、228 个回归页、127 份快照、2,065 个 Rust 测试 | 前端回归体系只有继续用 WebView 加 React 才能复用；Rust 测试换语言要重写 |
| 平台进度 | macOS 已支持 52 项、开发中 37 项，私有接口绕法和权限处理已在真机验证 | 重写等于把这些重新验一遍 |

## 详细

### 1. 浮屿现在有多大

以下都是 2026-12-06 对本仓库的只读统计（版本 0.3.16-beta.5，`git ls-files` 列文件，按目录和扩展名过滤后数物理行）。

| 部分 | 规模 |
|---|---|
| 界面（`src/` 的 TS、TSX、CSS） | 约 22.4 万行（100,298 + 71,983 + 52,115），2,218 个 ts / tsx 文件，35 个功能目录 |
| Rust 原生层（`src/desktop/tauri/src/`） | 163,149 行、877 个文件；只在 Windows 编译的 `win32` 模块 8,307 行，只在 macOS 编译的 `macos` 模块 7,140 行；最大的模块 `agent_status` 29,522 行 |
| 插件基座和工具（`packages/`） | 约 3.6 万行 |
| 官方插件（`plugins/v3/official/`） | 16 个目录，约 3.6 万行 |
| 和界面之间的桥 | 526 个 Tauri 命令（分布在 138 个文件）、160 处事件发送、50 个暴露给插件宿主的服务 |
| 系统依赖 | `windows` crate 开了 71 个功能开关；macOS 用了 16 个 objc2 系的 crate；Tauri 官方插件 4 个，另有 `tauri-nspanel`、`window-vibrancy`、`global-hotkey` |
| 平台支持（[platforms.md](../../architecture/platforms.md) 的 108 项功能） | Windows：83 项已支持、15 项部分支持、5 项开发中；macOS：52 项已支持、6 项部分支持、37 项开发中、9 项不支持；Linux 没有列为目标 |
| 历史 | 6,544 次提交，首次提交 2026-07-04，11 位贡献者，78 个发布标签 |

三点说明。

第一，手写业务代码合计约 46 万行（界面 22.4 万、Rust 16.3 万、插件基座和工具 3.6 万、官方插件 3.6 万；Rust 里约 1.4 万行是测试）。分项记录里写的合计是「约 44 万」，和它自己列的四项相加对不上，本文按相加的结果写。

第二，界面层和插件平台全是 JavaScript。第 3 版插件平台（[进度](../../architecture/plugins/v3-progress.md)）的宿主是一个没有界面的 Node 进程，内核是第三方框架 Cordis；Rust 负责找到或下载 Node、拉起并看管宿主；插件的界面是 React 组件，经「插槽」加到岛、设置等窗口里。.NET 宿主不能直接运行这些，只能继续内嵌 WebView 和 Node，或者全部重写。

第三，这个规模三周前还不到一半。[桌面框架普查](desktop-frameworks.md)（2026-11-14）写的是「约 6.8 万行 Rust、325 个命令」。本次用只读的 `git grep -c ''` 在 2026-11-14 当天最后一个提交上重数，Rust 是 70,724 行、333 个命令，界面的 TS 加 TSX 是 58,267 行（再加 CSS 是 78,615 行）。也就是旧数字在当时是对的，今天要按 16.3 万行、526 个命令算。另外两份分项记录数出来的 Rust 行数是 163,149 和 163,897，差在数法（`wc -l` 和 `grep`），本文用前一个。

### 2. 两个参考项目

**desk-widgets。** 它确实是 C#，但是最贴 Windows 的那一种：仓库自述是「Windows 11 的小组件」，60 星、MIT 许可，创建于 2026-10-30，只有约 37 天历史、344 次提交、5 位贡献者（[desk-widgets 仓库数据](https://api.github.com/repos/whoissaaif/desk-widgets)）。技术上是 C# 5 加 Windows 自带的 .NET Framework 4，没有工程文件，[build.bat](https://github.com/whoissaaif/desk-widgets/blob/main/build.bat) 直接调用系统自带的编译器；界面是 WinForms 窗体加手写的 GDI+ 绘图，每个小组件是一个用 `UpdateLayeredWindow` 做逐像素透明的分层窗口（[desk-widgets 的 CLAUDE.md](https://github.com/whoissaaif/desk-widgets/blob/main/CLAUDE.md)）。系统接口全部是 Windows 专有的：`user32`、`gdi32`、`dwmapi` 的原生函数，WinRT 的媒体会话，注册表、任务计划、DPAPI，打包是单个 exe、Inno Setup 和 MSIX（[desk-widgets 的 Native.cs](https://github.com/whoissaaif/desk-widgets/blob/main/src/Native.cs)、[desk-widgets README](https://github.com/whoissaaif/desk-widgets/blob/main/README.md)）。README 和官网只写 Windows，issue 和 PR 里没有任何 macOS、Linux 或跨平台的请求或计划（[desk-widgets issue 搜索](https://github.com/whoissaaif/desk-widgets/issues?q=mac+OR+macos+OR+linux+OR+cross-platform)）。

它的小组件模型是：一个 C# 源文件，类上加一个标记，继承基类后实现「量尺寸」和「画」两个方法，直接用 `System.Drawing.Graphics` 作画（[desk-widgets 的示例小组件](https://github.com/whoissaaif/desk-widgets/blob/main/samples/HelloWidget.cs)）。应用在运行时把源码编译成程序集加载进同一个进程，源码的 SHA-256 必须和画廊里审核过的一致；没有沙箱，安全靠「PR 审核、哈希校验、安装前询问」；项目自己披露未签名的 exe 在 VirusTotal 上被约 16–20 家引擎报毒（[desk-widgets 的 SECURITY.md](https://github.com/whoissaaif/desk-widgets/blob/main/SECURITY.md)）。这套绘图接口本身就锁在 Windows 上：微软从 .NET 6 起把 `System.Drawing.Common` 定为只支持 Windows（[Microsoft Learn：System.Drawing.Common 只支持 Windows](https://learn.microsoft.com/en-us/dotnet/core/compatibility/core-libraries/6.0/system-drawing-common-windows-only)）。它自述的「七个小组件约 33 MB 内存」没有第三方实测，而且是不带 WebView 的桌面小组件场景，不能拿来类比带插件界面的悬浮岛。

**BigSurRainmeter。** 它不是程序，是一套 Rainmeter 皮肤：2,061 个文件里 1,177 个是 PNG，其余是 262 个 `.ini`、259 个 `.inc` 皮肤配置、42 个 Lua 脚本、5 个 AutoIt 脚本、10 个插件 DLL 和 3 个 exe，没有任何 `.cs` 文件（[BigSurRainmeter 文件树](https://api.github.com/repos/fediaFedia/BigSurRainmeter/git/trees/main?recursive=1)）。GitHub 语言条上的 Pascal、Pawn 等是把 `.inc` 文件认错了（推断）。57 星、单人维护、57 次提交，但 1.4.0 一个版本就被下载了 34,621 次（[BigSurRainmeter 发布页](https://github.com/fediaFedia/BigSurRainmeter/releases)）。内容是 Apple 风格的桌面小组件套件（四档尺寸共一百来个小组件目录），没有 Dock、菜单栏、刘海或灵动岛组件。安装要先装 Rainmeter 4.5 以上并给管理员权限（[BigSurRainmeter 的安装配置](https://github.com/fediaFedia/BigSurRainmeter/blob/main/RMSKIN/Rainstaller.cfg)）。仓库没有 LICENSE 文件，皮肤元数据写的是 CC BY-NC-SA 3.0（[BigSurRainmeter 皮肤元数据](https://github.com/fediaFedia/BigSurRainmeter/blob/main/Extras/BackgroundBlur/Item.ini)）。10 个插件 DLL 是原生的还是 .NET 的没有核实（没有下载二进制检查）。

**Rainmeter 本体。** GPL-2.0 的 C++ 程序（C++ 占 94.2%），渲染走 Direct2D，插件可以用 C++ 或 C# 写，仓库里唯一的 C# 文件是给插件用的接口封装（[Rainmeter 仓库](https://github.com/rainmeter/rainmeter)、[Rainmeter 开发者文档](https://docs.rainmeter.net/developers/)）。维护者 2019 年回复 Linux 支持请求时说，要在 Windows 以外运行需要整个代码库重写，因为它重度依赖 Windows 接口和 Direct2D（[Rainmeter issue #198](https://github.com/rainmeter/rainmeter/issues/198)）；2026-04 一个号称 Linux 移植的 PR 当天被关闭（[Rainmeter PR #434](https://github.com/rainmeter/rainmeter/pull/434)）。唯一像样的跨系统尝试是别人用 Swift 在 macOS 上重新实现皮肤引擎和常用插件的 [Deskset](https://github.com/jokyme/Deskset)，不是移植 Rainmeter 的代码。

**每个系统各有一套小组件引擎。** macOS 有 Übersicht 和 Deskset，Linux 有 Conky、Eww、Quickshell、AGS / Astal 和 KDE 的小组件，Windows 有 Rainmeter 和 Seelen UI，没有一个主流引擎同时覆盖三个系统（清单见[普查表](dotnet-rewrite-cross-platform-projects.md)第一组）。这类软件的难点在和桌面外壳打交道（桌面层或置顶层、点击穿透、模糊、多显示器、媒体会话、通知），这些在 Windows、macOS、X11、Wayland 上是四套互不相通的接口（推断）。值得注意的是 Windows 上星标最高的 Seelen UI 用的也是 Rust 加系统 WebView，和浮屿同类：用网页技术画界面并不妨碍把桌面集成做深。

### 3. .NET 单套代码路线

#### 3.1 界面框架

.NET 运行时本身在三个系统上都由微软官方支持。当前受支持的版本是 .NET 10（长期支持版，2025-11-11 发布）和 .NET 11（2026-11-10 发布），两者都在 2028-11-14 结束支持；.NET 8 和 9 已在 2026-11-10 停止支持（[.NET 支持政策](https://dotnet.microsoft.com/platform/support/policy/dotnet-core)）。能不能跨平台取决于界面框架，不取决于语言。

| 方案 | 桌面上真正支持的系统 | 谁维护、多成熟 | 许可和费用 | 对悬浮岛的主要问题 |
|---|---|---|---|---|
| Avalonia 12.2 | Windows、macOS、Linux（X11 一等；原生 Wayland 是 12.1 起的实验包） | AvaloniaUI 公司，31,913 星，每月有补丁版 | 框架 MIT 免费；官方热重载、Visual Studio 扩展、打包工具要 Plus 档（每席每年 €299） | macOS 透明度只有一种、岛窗口要自己改原生窗口；Linux 的 Wayland 后端不能定位 |
| Uno Platform 7.0 | Windows、macOS、Linux（X11；Wayland 只经 XWayland） | Uno Platform 公司，10,144 星 | Apache-2.0 免费，热重载在免费档里 | 没有原生 Wayland 宿主；透明、无边框窗口找不到文档（未核实） |
| .NET MAUI 11 | Windows、macOS（经 Mac Catalyst）；官方没有 Linux | 微软 | MIT 免费 | macOS 上拿不到完整的 AppKit；Linux 只有实验性后端 |
| WPF、WinUI 3 | 只有 Windows | 微软 | MIT 免费 | 没有 macOS 和 Linux |
| Avalonia 窗口 + 它的 WebView 控件 | 三个系统 | 控件随 Avalonia 12 开源，仓库 135 星 | MIT 免费 | 内存量级接近现在的 Tauri（推断）；Linux 上落到 WebKitGTK |
| Photino.NET | 三个系统 | 最新发布停在 2025-01，2026-03 后没有推送 | Apache-2.0 | 维护风险 |
| Electron.NET 0.7 | 三个系统 | 志愿者业余维护 | MIT | 自带 Chromium，体积和内存比 Tauri 更差 |
| 三个系统各写一层原生外壳 + 一份网页界面（DevToys 2 的做法） | 三个系统 | 自己维护 | — | 三层外壳各自维护，DevToys 自己说要长期维护分叉 |

出处：[Avalonia 支持的平台](https://docs.avaloniaui.net/docs/supported-platforms)、[Avalonia 仓库](https://github.com/AvaloniaUI/Avalonia)、[Avalonia 定价页](https://avaloniaui.net/pricing)、[Uno Platform 7.0 发布博客](https://platform.uno/blog/uno-platform-7-0/)、[Uno 的 Skia 桌面文档](https://platform.uno/docs/articles/features/using-skia-desktop.html)、[Uno Platform 定价页](https://platform.uno/pricing)、[.NET MAUI 支持的平台](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms)、[Photino.NET 仓库](https://github.com/tryphotino/photino.NET)、[Electron.NET 仓库](https://github.com/ElectronNET/Electron.NET)、[DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)。

关于 Avalonia 还要知道的几件事：

- **版本。** 12.0 发布于 2026-04-07，12.1 于 2026-07-09，12.2.0 于 2026-11-23，12.2.1 于 2026-12-01（[Avalonia 发布页](https://github.com/AvaloniaUI/Avalonia/releases)）。12 起以 .NET 10 为目标，12.2 支持 .NET 11（[Avalonia 12 发布博客](https://avaloniaui.net/blog/avalonia-12)、[Avalonia 12.2 发布说明](https://avaloniaui.net/blog/release-12-2)）。
- **收费项。** 2026-04-07 起分成几档：框架本身 MIT 免费；Community 档免费但只限非商业用途；Plus 每席每年 €299，含 Visual Studio 扩展、开发工具、打包工具 Parcel 和热重载；Pro 每席每年 €899；VS Code 扩展完全免费（[Avalonia 的分档调整说明](https://avaloniaui.net/blog/retiring-accelerate)、[Avalonia 定价页](https://avaloniaui.net/pricing)）。官方热重载 2026-09-02 才正式发布，只在付费档里，官方自己说还是早期（[Avalonia 热重载正式发布](https://avaloniaui.net/blog/hot-reload-ga)）。开源项目算不算「非商业」要看许可条款原文，没有读（未核实）。
- **Native AOT。** 官方支持，但要求不在运行时动态加载界面描述文件（[Avalonia 的 Native AOT 文档](https://docs.avaloniaui.net/docs/deployment/native-aot)）。微软文档列的 Native AOT 限制第一条就是不能动态加载程序集（[Microsoft Learn：Native AOT 概览](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/)）。所以它和「运行时加载 .NET 插件」是硬冲突。
- **WebView 控件。** 原先是收费组件，随 Avalonia 12 转为 MIT 开源，用系统自带的浏览器内核，不捆绑 Chromium（[Avalonia 12 发布博客](https://avaloniaui.net/blog/avalonia-12)）；NuGet 包说明写的是从 11.4.0 起开源（[Avalonia WebView 的 NuGet 包](https://www.nuget.org/packages/Avalonia.Controls.WebView/)，摘要），两处说法差一个版本线，没有进一步核实。各系统的内核是 Windows 用 WebView2、macOS 用 WKWebView、Linux 优先 WPE WebKit、否则 WebKitGTK（[Avalonia 的 NativeWebView 文档](https://docs.avaloniaui.net/controls/web/nativewebview)）。Ubuntu 自 22.10 起不再打包 WPE，所以在 Ubuntu 上会落到必须跑在 X11 上的 WebKitGTK（[Avalonia WebView 快速上手](https://docs.avaloniaui.net/accelerate/components/webview/quickstart)，摘要）。DevToys 团队 2024 年放弃 Avalonia 的理由之一是当时没有可靠的 WebView（[DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)），这一条现在已经过时。
- **.NET 没有和 Tauri 对等的官方 WebView 外壳。** 想保留网页界面，只能用上表里的 Avalonia WebView 控件、维护偏弱的 Photino，或者像 DevToys 2 那样三个系统各写一层外壳。无论哪种，三个系统用三种不同内核这件事和现在的 Tauri 完全一样。

#### 3.2 各系统原生能力矩阵

悬浮岛要的系统集成，界面框架不白给。下表是「从 .NET 能不能做到」，判定词是可做、受限（能做但要绕路、要敏感权限或体验打折）、做不了。结论先说：换成 C# 不改变任何一条操作系统限制。

| 能力 | Windows | macOS | Linux X11（也是 XWayland 回退的表现） | Wayland：KDE、wlroots 系、COSMIC | Wayland：GNOME |
|---|---|---|---|---|---|
| 岛窗口（透明、无边框、置顶、不抢焦点、分区穿透、精确定位、所有桌面） | 可做。Win32 扩展窗口样式，Avalonia 提供窗口句柄和样式回调 | 受限。要 NSPanel 加不激活样式，Avalonia 的顶层窗口默认不是 NSPanel，要自己改；没有 .NET 先例 | 可做。置顶和输入区域是 X11 的老办法（未核实，X11 常识），要自己写原生调用 | 受限。必须用 layer-shell，Avalonia 的 Wayland 后端没有；或退回 XWayland | 原生做不了。只剩 GNOME Shell 扩展或 XWayland |
| 背景模糊 | 可做（Acrylic、Mica） | 受限。Avalonia 文档写 macOS 只支持一种透明 | 取决于合成器 | 有一个还在试行阶段的协议，KDE、Hyprland、COSMIC、niri 支持 | 支持表显示 GNOME 51 支持，但表格符号含义页面没写，需复核 |
| 托盘、自启、单实例、全局快捷键 | 可做 | 可做（快捷键库要辅助功能权限） | 可做 | 托盘可用；快捷键只能走 portal，KDE、Hyprland 有，Sway 用的和 COSMIC 的没有（摘要） | 托盘要用户装扩展；快捷键 portal 自 GNOME 48 起有（摘要） |
| 正在播放、控制、进度 | 可做（系统媒体会话接口 SMTC） | 受限。系统接口是私有的，社区做法是起一个 perl 子进程读 JSON | 可做（MPRIS，走 D-Bus） | 同 X11 | 同 X11 |
| 剪贴板历史（监听、读写、模拟粘贴） | 可做 | 可做（模拟粘贴要辅助功能权限） | 可做（未核实，X11 常识） | 受限。靠 ext-data-control 协议；模拟粘贴走远程桌面 portal | 严重受限。没有这个协议，只能靠 Shell 扩展 |
| 截图、贴图、录屏 | 可做 | 可做（要屏幕录制权限） | 可做 | 受限。截图走 portal；拿不到其他窗口的位置，框选时吸附窗口做不了（推断） | 同左，贴图置顶也做不了 |
| 读其他应用的系统通知 | 可做。未打包的应用只能轮询，事件回调要求应用有包身份 | 做不了（没有公开接口） | 可做（在 D-Bus 上监听，摘要） | 同 X11 | 同 X11 |
| 前台应用、全屏判断、选中文字 | 可做 | 可做（辅助功能接口没有官方绑定，要自己写） | 可做（未核实，X11 常识） | wlroots 系有协议；KDE 要专有途径（摘要） | 只能装扩展（摘要） |
| 任务栏内嵌窗口 | 可做（Windows 专有） | 等价物是菜单栏项 | 各桌面各一套（未核实） | C# 进程内做不了（推断） | Shell 扩展（推断） |
| 自动更新、凭据存储 | 可做 | 可做 | 可做 | 同 X11 | 同 X11 |

各系统的依据：

- **Windows 是 .NET 最顺的一侧。** WinRT（Windows 的现代系统接口）靠带 Windows 版本号的目标框架直接可用（[Microsoft Learn：桌面应用调用 WinRT](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/winrt-apis-desktop-apps)）；Win32 靠微软的源生成器 CsWin32 按需生成调用代码（[CsWin32 仓库](https://github.com/microsoft/CsWin32)）；Avalonia 能给出窗口句柄（[Avalonia 的原生互操作文档](https://docs.avaloniaui.net/docs/app-development/native-interop)），并提供挂窗口样式回调和消息钩子的接口（[Avalonia 的 Win32Properties](https://api-docs.avaloniaui.net/docs/T_Avalonia_Controls_Win32Properties)）；透明级别有 Transparent、AcrylicBlur、Mica 三种（[Avalonia 的 Windows 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/windows)）。要留意的是读通知：文档要求在应用清单里声明能力（[Microsoft Learn：通知监听](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener)），未打包的程序可以授权后轮询，但变化事件只对有包身份的进程生效（仓库既有调研 [im-message-sources.md](../features/im-message-sources.md)）。这是系统行为，C# 和 Rust 一样。
- **macOS 的风险集中在岛窗口。** 读 Avalonia 原生层源码（master 分支，2026-12-06）看到：窗口类在编译期生成 `AvnWindow`（继承 NSWindow）或 `AvnPanel`（继承 NSPanel）两种，创建时二选一；置顶对应的是普通的浮动层级；源码里没有不激活面板的样式，也没有忽略鼠标事件的调用（[Avalonia 的 AvnWindow.mm](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/master/native/Avalonia.Native/src/OSX/AvnWindow.mm)、[Avalonia 的 WindowBaseImpl.mm](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/master/native/Avalonia.Native/src/OSX/WindowBaseImpl.mm)）。而不激活样式只对 NSPanel 有效（[Apple 文档：nonactivatingPanel](https://developer.apple.com/documentation/appkit/nsnonactivatingpanelmask.md)，摘要）。浮屿现在的做法是用 [tauri-nspanel](https://github.com/ahkohd/tauri-nspanel) 在运行时把窗口换成 NSPanel（摘要），已在真机运行；同样的换类做法用在 Avalonia 的窗口类上风险更大，因为它自己重写了大量方法（推断）。没有找到任何公开的 .NET 或 Avalonia 项目做成「不激活的 NSPanel、高于菜单栏、加入所有空间、盖住全屏应用」。
- **macOS 的其他能力和语言无关。** 微软官方的 macOS 绑定已跟到 Xcode 27.2（[dotnet/macios 发布页](https://github.com/dotnet/macios/releases)），Avalonia 不依赖它、自带原生后端（[Avalonia 的 macOS 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/macos)）。「正在播放」从 macOS 15.4 起非 Apple 进程拿不到，通行做法是 [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter)：用系统自带的 perl 加载一个辅助框架，把播放信息以 JSON 打到标准输出，README 自己警告将来系统更新可能再次失效。.NET 只需要起子进程读输出，脆弱性不因语言而变。读系统通知没有公开接口（[macOS 系统 API](../macos/macos-platform-apis.md)）。XerahS 是 .NET 应用在 macOS 上拿到屏幕录制和辅助功能权限的先例，自述「能用，有打包和颜色问题」（[XerahS 仓库](https://github.com/ShareX/XerahS)）。
- **能跨平台共用的现成 .NET 库不多。** Avalonia 的窗口、托盘和原生句柄接口；全局键鼠钩子库 [SharpHook](https://github.com/TolikPylypchuk/SharpHook)（Wayland 下缺功能并需要提升权限）；Linux 的 D-Bus 库 [Tmds.DBus.Protocol](https://www.nuget.org/packages/Tmds.DBus.Protocol)（声明兼容 Native AOT，Avalonia 自己的 Linux 集成层也依赖它）；打包更新工具 Velopack。真正调系统的代码仍然是 Windows、macOS、X11、Wayland 四到五份并行实现，这和现有 Rust 后端「一个后端加各系统模块」的结构是同一种工作，只是换了语言（推断）。
- **和 Rust 比。** Windows 上两边的绑定都是微软官方的，C# 用 WinRT 的异步接口更自然；macOS 上大致持平，但浮屿依赖的几个现成 Rust 库（NSPanel 转换、MediaRemote 封装）在 .NET 没有对应物；Linux 的 Wayland 上 .NET 明显更薄（推断，依据见 3.3）。

#### 3.3 Linux 与 Wayland

**协议层的限制。** Wayland 的核心协议里不存在「把窗口放到指定坐标」，这是 Avalonia 团队自己解释原生 Wayland 支持为什么难时说的（[Avalonia 博客：为 Avalonia 带来 Wayland 支持](https://avaloniaui.net/blog/bringing-wayland-support-to-avalonia)）。没有标准接口让窗口自己置顶（[GNOME 论坛：窗口置顶](https://discourse.gnome.org/t/any-way-to-set-window-always-on-top-programmatically/31579)，摘要）。按键不会发给没有焦点的程序，跑在 XWayland 里的程序只有在某个 X11 窗口有焦点时才看得到按键（[GNOME Shell issue 6170](https://gitlab.gnome.org/GNOME/gnome-shell/-/issues/6170)，摘要）。portal 里的剪贴板接口只能挂在远程桌面这类会话上，不是通用的监听口（[xdg-desktop-portal 的 Clipboard 文档](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html)）。

**逃生口和各桌面的支持**（wayland.app 的支持表，2026-12-06 读取；页面没有注明符号含义，按「有版本号就是支持」理解）：

| 协议或接口 | 用来做什么 | 支持的 | 不支持的 |
|---|---|---|---|
| [wlr-layer-shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1) | 岛的置顶、贴边、不拿键盘焦点 | KDE（KWin 6.7）、COSMIC、Hyprland、niri、Sway、labwc、river、Wayfire | GNOME（Mutter 51）、Weston |
| [ext-data-control](https://wayland.app/protocols/ext-data-control-v1) | 剪贴板管理 | KDE、COSMIC、Hyprland、labwc、niri、river、Sway | GNOME、Wayfire、Weston |
| [ext-background-effect](https://wayland.app/protocols/ext-background-effect-v1)（试行阶段） | 背景模糊 | KDE、Hyprland、COSMIC、niri；表上 GNOME 51 也显示支持，需复核 | Sway、Wayfire、labwc、river |
| 全局快捷键 portal | 全局快捷键 | GNOME 48 起、KDE、Hyprland（[GNOME 48 开发者说明](https://release.gnome.org/48/developers/)、[Xfce 跟踪器里的汇总](https://gitlab.xfce.org/xfce/xfwl4/-/issues/93)，都是摘要） | wlroots 通用的 portal、COSMIC、GTK 的 portal（摘要） |

**.NET 这边的现状。** Avalonia 在 Linux 上默认用 X11 后端，在 Wayland 桌面里不手动切换的话就跑在 XWayland 里（[Avalonia 的 Linux 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/linux)）。原生 Wayland 后端随 12.1 结束私有预览，但「视为实验性」，要单独引用 `Avalonia.Wayland` 包并手动启用（[Avalonia 12.1 发布说明](https://avaloniaui.net/blog/release-12-1)）。这个包最新是 12.2.1（2026-12-01），NuGet 页显示 MIT 许可（[Avalonia.Wayland 的 NuGet 包](https://www.nuget.org/packages/avalonia.wayland/)）；2025 年那篇博客说过在考虑改成 AGPL 加商业双许可，现在包页显示的是 MIT。读它的源码（main 分支，2026-12-06）：移动窗口的方法是空的，注释写 Wayland 不支持；文件里没有置顶、输入区域、layer-shell 的实现（[Avalonia.Wayland 的 WindowImpl.cs](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/main/src/Avalonia.Wayland/WindowImpl.cs)）。2026-11-24 有人提了给它加 layer-shell 的提案，提案里点名了面板、停靠栏和「桌面岛」这类窗口，提案和对应的 PR 都还开着（[Avalonia issue #22944](https://github.com/AvaloniaUI/Avalonia/issues/22944)、[Avalonia PR #22945](https://github.com/AvaloniaUI/Avalonia/pull/22945)）。.NET 的 Wayland 协议绑定只有 AvaloniaUI 组织下的 [NWayland](https://github.com/AvaloniaUI/NWayland)，简介写「开发中」，20 星。托盘在 Linux 上依赖桌面支持，GNOME 用户可能要装扩展（[Avalonia 的 TrayIcon 文档](https://docs.avaloniaui.net/docs/reference/controls/tray-icon)）。

**别的同类应用在 Linux 上怎么办。** 不分技术栈，结论都是「X11 能用，Wayland 靠用户或扩展绕」：

| 项目（技术栈） | 在 Wayland 上的做法 |
|---|---|
| [Kando](https://kando.menu/installation-on-linux/)（Electron，141 位贡献者） | 对 Linux 写得最细：GNOME 靠自家 Shell 扩展注册快捷键、读窗口名和鼠标位置；KDE 用全局快捷键 portal 加配套的 KWin 集成；Hyprland 要用户在配置里绑键、加窗口规则；Niri 只部分支持；Sway、COSMIC 不支持 |
| [CopyQ](https://copyq.readthedocs.io/en/latest/known-issues.html)（Qt，Linux 起家） | 剪贴板监控在 KDE、Sway、Hyprland 上可用，GNOME 不行，要启用随应用附带的 GNOME Shell 扩展；读鼠标位置和修饰键状态不可用；退回 XWayland 能修复监控和定位，但副作用多 |
| [Vicinae](https://docs.vicinae.com/quickstart/gnome)（Qt，类 Raycast 启动器） | 在 GNOME 上推荐装自家扩展：扩展提供剪贴板事件、窗口管理，模仿 layer-shell 显示浮动窗口；全局快捷键要用户自己在系统设置里绑 |
| [Pot](https://github.com/pot-app/pot-desktop#wayland-支持)（Tauri 1，已归档） | README 承认 Tauri 的快捷键方案不支持 Wayland，要用户用系统快捷键调用它的本机 HTTP 接口；内置截图在纯 Wayland 下不可用；拿不到鼠标坐标 |
| [Zebar](https://github.com/glzr-io/zebar/issues/293)（Tauri） | 维护者说 Wayland 上定位做不好，缺 layer-shell 支持，能做但现在没做 |
| [Espanso](https://espanso.org/docs/install/linux/)（Rust） | X11 和 Wayland 要分别构建打包，Wayland 官方称实验性，还要给读写输入设备的权限 |
| [Flameshot](https://github.com/flameshot-org/flameshot)（Qt） | 截图走 portal；README 仍把 GNOME 和 KDE 的 Wayland 支持写成实验性 |

**.NET 的三个跨平台同类。** ClassIsland 的 README 写明 Linux 需要 X11 环境，「不支持 Wayland」，通过 XWayland 运行不在支持范围内（[ClassIsland README](https://github.com/ClassIsland/ClassIsland/blob/master/README.md)）；有用户报告在 KDE Plasma 6 的 XWayland 下频繁崩溃（[ClassIsland issue #1928](https://github.com/ClassIsland/ClassIsland/issues/1928)）。它的做法是一个平台抽象层加 Windows、macOS、Linux 三个平台项目，Linux 项目直接调用 Xlib，用 X11 的输入区域做点击穿透（[ClassIsland 的 platforms 目录](https://github.com/ClassIsland/ClassIsland/tree/master/platforms)、[ClassIsland 的 Linux 窗口服务](https://github.com/ClassIsland/ClassIsland/blob/master/platforms/ClassIsland.Platforms.Linux/Services/WindowPlatformService.cs)）。Everywhere 的 Linux 标为「社区支持」，2026-10 一次重构后 Linux 项目在主分支上有 53 个编译错误，唯一的主维护者说主力机是 Windows、没有时间和硬件维护 Linux，随后由外部贡献者补上了 Hyprland 的实现（[Everywhere issue #520](https://github.com/Sylinko/Everywhere/issues/520)）。XerahS 在 Linux 上截图可用（X11 和经 portal 的 Wayland），录屏未完成，Wayland 上有没修的间歇卡死（[XerahS 仓库](https://github.com/ShareX/XerahS)）。

**Linux 上的 WebView。** 只要界面还是网页，Linux 上就落到 WebKitGTK，这和宿主用什么语言无关。Tauri 官方文档有专门一页讲它和显卡驱动不合导致渲染异常或白屏的问题，最常见于 NVIDIA 显卡（[Tauri：Linux 图形问题](https://v2.tauri.app/develop/debug/linux-graphics/)，摘要）。从 Electron 迁到 Tauri 的 Fluxzy 在 Wayland 下要关掉硬件加速（[Fluxzy 的迁移复盘](https://www.fluxzy.io/resources/blogs/electron-to-tauri-migration-fluxzy-desktop)）；Hopp 发现默认的 WebKitGTK 构建不带 WebRTC（[Hopp 博客：对 WebKit 的不满](https://gethopp.app/blog/hate-webkit)）；用了六个月 Tauri 的 Tabularis 说窗口坏掉的报告大多来自 Linux 的 Wayland 这一层（[Tabularis：用了六个月 Tauri](https://hackernoon.com/six-months-with-tauri-the-benefits-and-the-bill)）。

**Linux 用户有多少。** 本次调研按 2026-12-06 最新一版的 GitHub 下载量加总：Zebar 的 Linux 约占 8%，Kando 约 11%，Espanso 约 11%，Everywhere 约 16%，ClassIsland 约 17%，Wox 约 7%。这是估计值，只代表最新一版，发行版仓库和 Flatpak 的下载不在里面。没有找到维护者直接谈 Linux 用户占比的话（未核实）。

#### 3.4 打包、签名、在 Mac 上开发

- **打包和更新。** Velopack 一个工具覆盖三个系统的安装包和自更新：Windows 出 `Setup.exe` 或 `.msi`；macOS 出 `.app`、签名的 `.pkg` 和 `.zip`，不直接出 DMG，不支持应用沙盒；Linux 只出 AppImage（[Velopack 的 Windows 文档](https://docs.velopack.io/packaging/operating-systems/windows)、[Velopack 的 macOS 文档](https://docs.velopack.io/packaging/operating-systems/macos)、[Velopack 的 Linux 文档](https://docs.velopack.io/packaging/operating-systems/linux)）。在 Mac 上可以打三个系统的包（[Velopack 的交叉打包文档](https://docs.velopack.io/packaging/cross-compiling)）。
- **macOS 签名。** 不用 Native AOT 的 .NET 应用必须带允许 JIT 的权利才能签名公证，Native AOT 的不需要任何权利（[Microsoft Learn：发布 macOS 上的 .NET 应用](https://learn.microsoft.com/en-us/dotnet/core/deploying/macos)）。这是常规做法，不构成障碍。
- **构建机。** Native AOT 不支持跨操作系统编译（[Microsoft Learn：Native AOT 交叉编译](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/cross-compile)）。用 JIT 发布的话一台 Mac 能出三端的安装包；调试 Windows 和 Linux 版本仍然需要对应的机器或虚拟机，而且 Linux 要分别看 X11 和 Wayland、GNOME 和 KDE，测试矩阵比现在大（推断）。
- **开发工具。** 微软的 Visual Studio for Mac 已经退役（2024-08-31，摘要）；JetBrains Rider 对非商业用途免费，开发商业产品要买许可（[JetBrains：Rider 非商业免费](https://blog.jetbrains.com/blog/2024/10/24/webstorm-and-rider-are-now-free-for-non-commercial-use/)，摘要）。对比现在 Vite 的热更新是免费且成熟的，在 Mac 上写 C# 的迭代体验比现在差一档（推断）。
- **从业者评价。** Playnite 的作者 2025-02 说 Avalonia 的开发体验「不够好」，尤其对业余的扩展和主题作者，所以新版先留在只支持 Windows 的 WPF（[Playnite issue #59](https://github.com/JosefNemec/Playnite/issues/59)）。

### 4. C# + Swift 两套代码路线

#### 4.1 谁在用，谁退出了

**退出的。** 有全职团队的公司几乎都在从「每个系统一套原生界面」往回收，公开理由高度一致：

| 谁 | 原来 | 后来 | 自己说的理由 |
|---|---|---|---|
| [GitHub Desktop](https://github.blog/engineering/architecture-optimization/how-four-native-developers-wrote-an-electron-app/)（2017） | macOS 和 Windows 两个原生产品，各有团队 | Electron | 两倍的工作、两倍的缺陷，同一功能要设计和实现两次 |
| [1Password 8](https://1password.com/blog/1password-8-the-story-so-far)（2021） | 四套各自独立的客户端 | 一个 Rust 核心加 Electron 界面，停掉了做到一半的 SwiftUI Mac 版 | 多一套界面技术会拖慢进度 |
| [Raycast 2.0](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)（2026） | 只有 macOS 的 Swift + AppKit 原生应用 | macOS 用 Swift 外壳、Windows 用 C# + WPF 外壳，各自包系统 WebView；界面是共用的一份 React；共用一个 Node 后端 | 两套原生界面是「两倍的工作，却不会更快」 |
| [Devolutions](https://devolutions.net/blog/modernizing-the-codebase-of-rdm-a-journey-from-2008-to-2024/)（2025 起） | 每个系统分别做界面 | 全面改用 Avalonia | 每个平台分别重建界面组件，重复劳动、迭代变慢 |
| WhatsApp 的 Windows 版（2025） | 原生版 | WebView2 套壳；Mac 版仍是原生 | Meta 没有公开解释；内存变化见第 7 节 |

Raycast 的时间线，几份材料的说法要对一下：Windows 版 2025-11-20 开始公测（[Raycast for Windows 公告](https://www.raycast.com/blog/raycast-for-windows.md)）；讲新结构的技术说明发表于 2026-05-14；2.0 结束测试的日期，[原生界面类细项](desktop-frameworks-native.md)读更新日志记的是 2026-08-21，本次只在搜索摘要里看到 2026-08-25，没有再打开更新日志核对，本文沿用 08-21。对本题重要的是：Raycast 没有用 .NET 跨平台，.NET 只是 Windows 上的那一层外壳。

**还在这么做的。** 有两种。一种是界面以外的东西只有一份：Ghostty 的核心是 Zig 写的库，macOS 界面用 Swift，Linux 界面用 GTK4（[Ghostty 的设计说明](https://ghostty.org/docs/about)）；HandBrake 的核心是 C 库，Windows 界面是 C# + WPF（[HandBrake 的 Windows 构建文档](https://handbrake.fr/docs/en/latest/developer/build-windows.html)）；Proton VPN 是三套各自原生的客户端，Windows 版用 C# 和 WPF（[Proton VPN 的 Windows 客户端](https://github.com/ProtonVPN/win-app)）。另一种是极小的团队一人管一个系统：Git 客户端 Fork 是一家人做的，一个人负责 Swift，一个人负责 .NET 和 WPF（[Fork 的关于页](https://fork.dev/about)）。

**用 AI 补出第二个平台的。** 系统清理工具 Mole 的作者 2026-11 记录：Mac 版是 Swift，做 Windows 版时让 AI 分析了十几万行 Swift，能脱离系统界面框架复用的不到 20%，所以 Windows 版几乎从零写（C# + WinUI 3），大约一个月写出 8 万多行代码和 4,000 多个测试；没有共享代码层，复用的是设计规范、文案和规则（[少数派：Mole 作者谈客户端开发](https://sspai.com/post/117713)，作者与产品有利益关系）。它是普通窗口应用，没有运行时插件，文章写于首版前后，长期维护成本还没有数据。

**开源的岛类应用里，没有对等的两套原生。** 找到的三个「同一产品两个系统」都是 macOS 为主：QuotaView 的 Windows 版自述是「在 macOS 版基础上做的功能降级适配」，界面用 WebView2 渲染，版本号落后一条线（[QuotaView 的 Windows 说明](https://github.com/Duoasa/QuotaView/blob/HEAD/Windows/README.md)）；CodeIsland 的 Windows 目录写明是「独立移植，不是官方 Windows 版」（[CodeIsland 的 Windows 说明](https://github.com/wxtsky/CodeIsland/blob/HEAD/windows/README.md)）；coucou 的 Mac 版是 Swift，Windows 和 Linux 版用的是 Tauri 2（[coucou 仓库](https://github.com/Louis-CFM/coucou)）。系统监控工具 Stats 的作者被问到做 Windows 的 C# 移植时回答：同时维护两个版本需要大量时间，会保持只做 macOS（[Stats issue #3786](https://github.com/exelban/stats/issues/3786)）。

#### 4.2 共享核心怎么做

| 做法 | 成熟度 | 谁在用 |
|---|---|---|
| 什么都不共享 | — | Mole、Fork（两边有没有共用代码未核实） |
| 共享 Rust 核心，用工具生成两边的绑定 | Mozilla 的 UniFFI 官方支持 Swift，自述可以用于生产但离 1.0 还远；C# 的生成器是 Nord Security 维护的第三方项目，196 星，落后上游一个小版本，自述还年轻 | Firefox、Bitwarden、Matrix 的 SDK、NordVPN |
| 共享 Rust 核心，但核心做成独立进程，外壳经本机通信和它说话 | 普通的进程间通信，不依赖绑定工具 | Tailscale 是「守护进程加薄界面」；浮屿现在的 Node 插件宿主就是这样接的 |
| 共享一个 JS 后端 | 成熟，但占内存 | Raycast 2.0：这个 Node 进程在主窗口隐藏时占 150–200 MB |
| 共享 C#，编成库给 Swift 调 | 工具 Beyond.NET 自述处于 alpha，没有确认在产的应用 | 没有找到 |

出处：[UniFFI 的 README](https://raw.githubusercontent.com/mozilla/uniffi-rs/main/README.md)、[UniFFI 的变更日志](https://raw.githubusercontent.com/mozilla/uniffi-rs/main/CHANGELOG.md)、[uniffi-bindgen-cs 仓库](https://github.com/NordSecurity/uniffi-bindgen-cs)、[Tailscale 的守护进程文档](https://tailscale.com/docs/reference/tailscaled)、[Beyond.NET 仓库](https://github.com/royalapplications/beyondnet)。UniFFI 从 0.29 到 0.33 每个小版本都有影响绑定生成器的破坏性变更；C# 生成器修过一个让异步回调一直挂着不结束的缺陷。手写 C 接口的例子是 Ockam：第一版用 Tauri，因为对菜单栏的控制太少改成 SwiftUI 界面加原有的 Rust 库，共享的数据结构要在 Rust 里写两份、Swift 里再写一份（[Ockam：Swift 应用调用 Rust](https://dev.to/build-trust/how-we-built-a-swift-app-that-uses-rust-102f)）。

#### 4.3 浮屿现有的 Rust 能留多少

仓库测量（2026-12-06，按文件里有没有出现 `tauri::` 或 `use tauri` 来分）：877 个 Rust 文件里，580 个文件、约 10 万行完全不提 Tauri，占行数约 61%；297 个文件提到 Tauri，其中 219 个只在命令、应用句柄、事件这一层用到，78 个文件（约 1.56 万行）碰到窗口类型。526 个命令里约 291 个是异步的。

这说明 Rust 核心大体能留（推断，只是按搜索做的上限估计，没有看每个文件耦合多深）。难点在边界：526 个命令现在靠 Tauri 自动转成 JSON 过桥，改成库之后每个参数和返回类型都要重新声明，并在 Swift 和 C# 各生成一遍，升级绑定工具要同时等两边。把核心做成独立进程可以绕开这一点，命令的 JSON 形状能大体保留，代价是多一个进程（推断）。

#### 4.4 两个系统各用什么界面技术

**macOS 一侧的原生收益是明确的。** 刘海的尺寸有公开接口（[Apple 文档：safeAreaInsets](https://developer.apple.com/documentation/appkit/nsscreen/safeareainsets.md)）。盖过全屏应用且跨桌面空间的窗口，Apple 工程师在开发者论坛给过配方：应用设成不进程序坞的辅助型，用带不激活样式的 NSPanel，再配上加入所有空间、全屏辅助这几个行为标志（[Apple 开发者论坛 826308](https://developer.apple.com/forums/thread/826308)）。这个帖子里窗口层级该取哪一档，两份分项记录记的不一样（一份记屏保层，另一份只读了摘要、记的是浮动层或状态栏层）；开源刘海应用读源码看到的取值也各不相同，boring.notch 用主菜单层加 3（[boring.notch 的窗口类](https://github.com/TheBoredTeam/boring.notch/blob/HEAD/boringNotch/components/Notch/BoringNotchWindow.swift)），DynamicNotchKit 用屏保层（[DynamicNotchKit 的面板类](https://github.com/MrKai77/DynamicNotchKit/blob/HEAD/Sources/DynamicNotchKit/Utility/DynamicNotchPanel.swift)）。但浮屿已经通过 tauri-nspanel 拿到了 NSPanel，刘海接口在 Rust 里也能调，所以在 macOS 上改成 Swift 的增量不大（推断）。

**Windows 一侧没有同样干净的答案。** WinUI 3 到 2026 年仍没有内建的透明窗口和按像素穿透：微软自己的文档说它的合成方式和传统的分层透明窗口互相冲突，建议另开一个窗口走 Win32（[微软 UI Reactor：高级窗口指南](https://microsoft.github.io/microsoft-ui-reactor/main/guides/windowing-advanced)）；社区讨论里的结论是只能手动拼窗口区域（[microsoft-ui-xaml 讨论 #10746](https://github.com/microsoft/microsoft-ui-xaml/discussions/10746)）。WPF 的透明无边框窗口是老办法，透明像素天然把点击放给下面的窗口（[Microsoft Learn：Window.AllowsTransparency](https://learn.microsoft.com/en-us/dotnet/api/system.windows.window.allowstransparency)）。从业者的选择也相反：Raycast 认为 WinUI 3 风险太大选了 WPF，Mole 的作者认为 WPF 有上一代的感觉选了 WinUI 3。开源的 Windows C# 灵动岛几乎清一色用 WPF（见第 5 节）。按现有证据，岛窗口本身 WPF 比 WinUI 3 更合适（推断）。

**原生不等于省。** 两个 SwiftUI 刘海应用的作者自述：NotchPulse 早期版本收起时占约 115 MB 图形内存，重做后收起约 13 MB（[NotchPulse 的自述](https://www.producthunt.com/products/notchpulse-by-alpstar)）；TickerNotch 未优化时占单核约 30%（[TickerNotch 作者的复盘](https://setapp.com/tech-talks/reduce-notch-app-cpu-usage)）。

#### 4.5 Linux 在这条路线上

两套原生路线下 Linux 只有三种结局：不做、再加第三套界面、或者 Linux 单独用跨平台技术兜底。有共享核心的项目里第三套界面是常态（Ghostty 用 GTK4，HandBrake 用 GTK，Proton VPN 的 Linux 版是单独的 Python + GTK 应用），而且 Linux 普遍最晚拿到新东西：Proton VPN 2026 年的新核心先到 Android 和 Windows，Linux 排在「随后几个月」（[Proton VPN 2026 路线图](https://protonvpn.com/blog/2026-spring-summer-roadmap)）。没有找到任何产品采用「C# 加 Avalonia 管 Windows 和 Linux、Swift 管 macOS」这种拆法。

#### 4.6 AI 改变了什么

AI 把「补出第二个平台」的首次成本压到了个人可承受的量级：Mole 一个月 8 万行；微软的 Mark Russinovich 用 Copilot 在一个周末把 ZoomIt 移植到 macOS，媒体评价是基本能用但有缺陷，权限、签名、公证、打包仍是传统工程（[WindowsForum：ZoomIt 的 Mac 移植](https://windowsforum.com/news/zoomit-for-mac-arrives-via-github-copilot-assisted-port.444783/)）。但目前所有一手记录都停在首版，没有找到任何团队报告用 AI 并行维护 Swift 和 C# 两套代码一年以上的结果。Drew Breunig 的判断是：代理做前九成很顺，最后一成的边角和真实环境支持仍要大量人工，三个原生应用意味着缺陷和支持面变成三倍（[Breunig：为什么 Claude 是 Electron 应用](https://dbreunig.com/2026/02/21/why-is-claude-an-electron-app.html)）。

不写代码的成本一点没少。Mole 的作者记录：WinUI 3 不能在 macOS 上构建，代码留在 Mac、让虚拟机编译调试，另外买了一台真机验证；Windows 签名对个人开发者门槛高，刚签名的包仍被拦，要靠一次次提交给微软积累信誉（[少数派：Mole 作者谈客户端开发](https://sspai.com/post/117713)）。

### 5. 同类开源项目

本次调研一共看了一百来个项目，完整的表在 [dotnet-rewrite-cross-platform-projects.md](dotnet-rewrite-cross-platform-projects.md)。这里只列对两个问题有直接证明力的。

| 项目 | 技术栈 | 支持的系统 | 说明了什么 |
|---|---|---|---|
| [ClassIsland](https://github.com/ClassIsland/ClassIsland)（2,959 星） | .NET 8 + Avalonia，三个平台项目各写原生窗口代码 | Windows、macOS、Linux（只 X11） | .NET 岛应用能在三个系统上跑的存在性证明，也标出了代价。它是教室大屏上的课表条，没有刘海贴合、媒体、剪贴板、截图、全局快捷键 |
| [Everywhere](https://github.com/Sylinko/Everywhere)（6,386 星） | .NET 11 + Avalonia | Windows、macOS 正式；Linux 社区支持 | 最接近的悬浮类 .NET 应用；Linux 靠外部贡献者 |
| [XerahS](https://github.com/ShareX/XerahS)（378 星） | .NET 11 + Avalonia，自述完全用 AI 代理开发 | 三个系统，还没到 1.0 | 「用 AI 把 Windows 的 .NET 工具搬上 Avalonia」的直接样本：约一年后 macOS 和 Linux 上系统层的功能没做完 |
| [DevToys 2](https://github.com/DevToys-app/DevToys)（32,369 星） | .NET 逻辑 + 一份网页界面 + 三个系统各一层原生外壳 | 三个系统，2.x 至今标预发布 | 最常被举的「.NET 跨平台工具」其实是「系统 WebView + 原生外壳」，结构和 Tauri 一样 |
| [Wox 2](https://github.com/Wox-launcher/Wox)（27,744 星） | 从 .NET 改成 Go；界面先用 Flutter，2.4.0 起换成内嵌的 Go 原生界面 | 三个系统 | 为了跨平台离开了 .NET；Linux 要按桌面环境逐个打补丁 |
| [Flow Launcher](https://github.com/Flow-Launcher/Flow.Launcher)（16,191 星） | C#，Windows 启动器 | 只有 Windows | 维护者三次表态不做跨平台；2026-10 有一个没合并的草稿 PR 在试 Avalonia 版 |
| [BrimDeck](https://github.com/MoFeng2223/BrimDeck)（1,213 星）等十来个 C# 灵动岛 | 几乎都是 WPF + .NET 10 | 只有 Windows | Windows 上 C# 岛的主流做法；没有一个用 Avalonia |
| [WinLand](https://github.com/luolangaga/WinLand)（89 星） | WinUI 3，插件是 C# 程序集，有插件市场 | 只有 Windows | 「.NET 插件 + 插件市场的灵动岛」只做 Windows 时做得出来 |
| [boring.notch](https://github.com/TheBoredTeam/boring.notch)（11,540 星）、[Atoll](https://github.com/Ebullioscopic/Atoll)（5,429 星） | Swift，NSPanel 承载 SwiftUI | 只有 macOS | macOS 岛窗口有一套几乎统一的配方 |
| [SuperIsland](https://github.com/shobhit99/SuperIsland)（689 星） | Swift，扩展是跑在 JavaScriptCore 里的 JS | 只有 macOS | 本次唯一确认「原生岛加载第三方 JS 并渲染界面」的项目；近三个月没有推送 |
| [coucou](https://github.com/Louis-CFM/coucou)（7,596 星） | macOS 用 Swift，Windows 和 Linux 用 Tauri 2 | 三个系统 | 需要三端的岛类项目，Windows 和 Linux 选的是 Tauri，不是 C# |
| [Zebar](https://github.com/glzr-io/zebar)（3,153 星） | Tauri | 三个系统都有安装包 | Tauri 的同类能出 Linux 包；Wayland 同样卡在 layer-shell |

几处分项记录说法不同、需要对一下的：

- **ClassIsland** 现在是 Avalonia，不是 WPF。README 和 `platforms` 目录都能印证；一份分项记录和 2026-11-12 的既有调研写的 WPF 是旧信息。它的 2.0 是基于 Avalonia 的重构（[ClassIsland issue #880](https://github.com/ClassIsland/ClassIsland/issues/880)）。
- **Wox** 的界面一份分项记录写 Flutter，另一份写「2.4.0 起不再用 Flutter」，两者是先后关系：官方更新日志说 2.4.0 用内嵌原生界面替换了 Flutter，典型内存约降一半到 150 MB 左右（[Wox 2.4.0 更新日志](https://www.woxlauncher.com/changelog/2.4.0.html)）。
- **Flow Launcher** 一边是维护者的拒绝：2025-07 说支持 Linux「不只是编译一下」（[Flow Launcher issue #3800](https://github.com/Flow-Launcher/Flow.Launcher/issues/3800)），2026-08 把 macOS 的请求以不计划关闭，说「跨平台要花的力气不如先把 Windows 做好」（[Flow Launcher issue #4526](https://github.com/Flow-Launcher/Flow.Launcher/issues/4526)）；另一边是 2026-10 提出的草稿 PR，把 Avalonia 版扩展到 macOS 和 Linux，改动两万多行，尚未合并（[Flow Launcher PR #4705](https://github.com/Flow-Launcher/Flow.Launcher/pull/4705)）。两件事都是真的。
- **DevToys** 的「最新版本」，一份分项记录读到 v2.0.9.0（2026-01-08），另一份读到 v1.0.13.0（2023-07-25）。原因是 2.x 全部标着预发布，GitHub 的「最新正式版」接口返回的还是 1.0。
- **DynamicWin** 主仓库的默认分支现在只有 README 和许可文件，README 写明仓库只用来放发布包、没有源码；2.x 建在作者自己的 Windows 界面框架上；能读到源码的只剩旧版分支（WPF + SkiaSharp）（[DynamicWin 仓库](https://github.com/FlorianButz/DynamicWin)、[DynamicWin 旧版的工程文件](https://github.com/59xa/DynamicWin-Legacy/blob/release/DynamicWin/DynamicWin.csproj)）。
- **名叫 Atoll 的有两个互不相关的项目**：macOS 的 Atoll，和 Windows 上自称 Atoll 的 [Fuwni/dynamic-island-windows](https://github.com/Fuwni/dynamic-island-windows)。macOS 那边的维护者声明过任何 Windows 版本都与其团队无关（[Atoll issue #944](https://github.com/Ebullioscopic/Atoll/issues/944)）。

### 6. 插件平台怎么办

浮屿的插件能「往任何窗口加界面、换界面」，靠的是界面本身是网页的 DOM，而 DOM 只在 WebView 里有（推断）。宿主换成 .NET 或两个原生外壳之后，有三条路。

**路线一：保留 WebView，插件界面仍在里面画。** 这是唯一能保住现有能力的路。它有两个现成的样本，都是「原生外壳 + 系统 WebView」：DevToys 2 和 Raycast 2.0。Raycast 的扩展（React、TypeScript、Node）继续能用，因为扩展接口当初就设计成可移植的；代价是要跨四个运行时调试（[Raycast 2.0 的技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)）。对浮屿，这等于岛、侧翼、剪贴板、翻译这些窗口里仍然各有一个 WebView，结构和现在一样，只是把 Rust 外壳换成了别的，内存不会降（推断）。

**路线二：在宿主里嵌一个 JS 引擎。** 候选有三个：纯托管的解释器 Jint，README 写明浏览器和 Node 的接口默认没有，它也不是操作系统级的安全边界（[Jint 仓库](https://github.com/sebastienros/jint)）；把 V8 嵌进 .NET 的 [ClearScript](https://github.com/ClearFoundry/ClearScript)；微软的 node-api-dotnet 能把真正的 Node 嵌进 .NET 进程，但 README 第一行就写着是公开预览（[node-api-dotnet 仓库](https://github.com/microsoft/node-api-dotnet)）。三者都只给 JS 语言和部分 Node 接口，不给 DOM，所以最多保住插件的后台逻辑，React 界面保不住（推断）。浮屿用的 Cordis 能不能在这些引擎里跑，没有任何资料；[桌面框架普查](desktop-frameworks.md)说过它的加载器依赖 Node 内部的模块加载器。

**路线三：放弃 JS，改成 .NET 插件。** 等于现有插件和市场全部作废。它还和 Native AOT 直接冲突（见 3.1）。有真实插件生态的 .NET 应用只有两种做法：

- 进程内加载程序集，完全信任。DevToys 的扩展是运行时发现和加载的程序集，作者说这让整个应用用不了 Native AOT、启动变慢（[DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)）。WinLand 的插件也是这种，README 称有依赖隔离、热插拔、连续三次启动失败自动进安全模式（[WinLand 仓库](https://github.com/luolangaga/WinLand)）。.NET 的卸载是协作式的，任何还指向插件的引用都会挡住它（[Microsoft Learn：程序集的可卸载性](https://learn.microsoft.com/dotnet/standard/assembly/unloadability)，摘要）。
- 进程外运行，界面由宿主按数据来画。PowerToys 的命令面板里每个扩展是独立进程，只能提供列表、详情、表单、Markdown、网格这几种页面，而且这套机制只在 Windows 上有（[Microsoft Learn：命令面板的扩展模型](https://learn.microsoft.com/en-us/windows/powertoys/command-palette/extensibility-overview)）。

没有找到任何 .NET 应用让第三方插件隔着安全边界改宿主的任意界面。

**两个原生外壳时多出来的一种：插件只描述界面，宿主用原生控件画。** 这是 Raycast 1.x 的做法，开发者文档至今写着渲染树用来构建由 AppKit 支撑的原生视图（[Raycast 开发者 FAQ](https://developers.raycast.com/faq)）。用在两个系统上，那套组件要在 Swift 和 C# 各实现一遍并保证行为一致。组件做成高层的（列表、表单、详情），歌词、日历、截图标注这类内置功能表达不了；做成低层的，等于自己把一套界面框架的底层写两遍。这是[原生界面类细项](desktop-frameworks-native.md)第 5 节的结论，本次没有发现反例。Raycast 2.0 里扩展界面到底改由谁来画，官方文章没有说（未核实）。

**换过插件模型的应用后来怎样。** Playnite 11 的官方文档写明不支持任何现有的 Playnite 10 插件和主题（[Playnite 11 文档](https://api.playnite.link/docs/wpfdevel11/manual/intro.html)）。Wox 从 1 到 2 把插件从 .NET 进程内换成了 Node 和 Python 宿主（[Wox v2 计划讨论](https://github.com/Wox-launcher/Wox/discussions/3937)）。保住了生态的 Raycast，是换了整个界面技术但没换扩展接口。

### 7. 内存、体积与性能

没有找到一份把 Avalonia、WPF、WinUI 和 Tauri、Electron 放在同一个应用、同一台机器上量的可复现基准。下面的数字口径各不相同（私有内存、工作集、各进程之和、任务管理器读数），只能看量级，不能相减。

| 对象 | 数字 | 口径和来源 |
|---|---|---|
| 浮屿，Windows，收起闲置 | 约 330 MB，其中 Rust 主进程 16 MB，其余在 WebView2 | 2026-11-06 本机实测，[内存与性能](memory-and-performance.md) |
| 浮屿的 Node 插件宿主 | 空载约 22–27 MB；2026-11-20 开发版带着插件的一次快照约 80 MB | 仓库既有记录，[原生界面下的插件架构](../plugin/native-plugin-architecture.md)、[内存与性能](memory-and-performance.md) |
| 空应用基准：Tauri | Windows 约 313 MB，macOS 约 97 MB，Linux 约 95 MB | 主进程加子进程的中位数，[Elanis 的框架基准](https://github.com/Elanis/web-to-desktop-framework-comparison)（2026-12 更新；没有任何 .NET 界面框架） |
| 空应用基准：Electron | Windows 约 282 MB，macOS 约 368 MB，Linux 约 595 MB | 同上 |
| Avalonia，一个中等复杂的业务应用 | 闲置工作集约 140 MB，稳定后私有内存约 165 MB；冷启动约 1.6 秒，Native AOT 后约 0.6 秒 | 个人博客单机数字，没写测量工具和次数，[ctco.blog：MAUI 对 Avalonia](https://www.ctco.blog/posts/maui-vs-avalonia-2026-cross-platform-dotnet-ui/) |
| Avalonia，小示例 | 用显卡渲染时 70–100 MB 以上，纯软件渲染约 30–50 MB | 2023 年的论坛讨论，偏旧，[V2EX 帖子](https://www.v2ex.com/t/955040) |
| 同类 C# 灵动岛（WPF，聊天页嵌了 WebView2） | 「通常 250–400 MB」 | 项目自述，[Fuwni/dynamic-island-windows 的 README](https://github.com/Fuwni/dynamic-island-windows) |
| Raycast，原生渲染的 1.x | 约 200–300 MB | 厂商自述，[Raycast 2.0 的技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast) |
| Raycast 2.0，原生外壳 + WebView + Node | 约 350–450 MB：WebView 内容进程 120–200 MB、Node 后端 150–200 MB、Swift 外壳约 40 MB；空 WebView 约 50 MB，空 Node 进程约 12 MB | 同上 |
| WhatsApp 的 Windows 版 | 旧的原生版闲置不到 100 MB；换成 WebView2 后闲置约 600 MB | 媒体作者单机测试，[Windows Latest 的实测](https://www.windowslatest.com/2025/11/22/i-tested-the-new-whatsapp-for-windows-11-a-web-wrapper-and-its-a-performance-nightmare) |
| Wox 2.4.0 | 约 150 MB | 项目自述，见第 5 节 |
| 安装包 | Tauri 约 1–3 MB；Avalonia 自带运行时约 75 MB、裁剪后约 40 MB、Native AOT 约 25 MB | Elanis 的基准；ctco.blog（方法没写） |

由这些数字能说的（都是推断或估计，不是实测）：

- **完全不带 WebView 的 .NET 岛**，本次调研的估计是 100–200 MB，比现在少 130–230 MB。但同类的 C# 岛自报 250–400 MB，说明用了 .NET 原生界面并不自动等于省内存。
- **为了插件把 WebView 放回来**，WebView2 一启动就是一组进程。按浮屿自己量到的各进程数字估计合计 230–400 MB，和现在同一量级。Raycast 2.0 的构成是同一个结论的独立旁证。
- **macOS 上没有可省的。** Tauri 空应用在 macOS 上只有约 97 MB。内存问题是 Windows 上 WebView2 的问题，不是 Rust 或 Tauri 的问题。
- **启动和安装包会变差。** Avalonia 用 JIT 冷启动约 1.6 秒，比 Tauri 空应用在 Windows 上的约 0.66 秒慢；Native AOT 能追平，但和 .NET 插件互斥。安装包从几 MB 变成 25–75 MB。

这一节和既有调研的结论一致：[内存与性能](memory-and-performance.md)说「内存在 WebView2，不在 Rust」，[桌面框架普查](desktop-frameworks.md)说换 Electron 省不了内存。本文补的是：换 .NET 也一样，只要 WebView 留着。

### 8. 重写的代价和先例

**有记录的重写花了多久。**

| 谁 | 做了什么 | 时间和结果 |
|---|---|---|
| [DevToys 1 到 2](https://devtoys.app/blog/the-journey-to-devtoys-2.0) | 从只有 Windows 改成三端（网页界面 + 三个原生外壳） | 两个人业余做，约 17 个月，其中 6 个月花在选框架上；目标达到，启动变慢 |
| [Wox 1 到 2](https://github.com/Wox-launcher/Wox/discussions/3937) | 从 .NET 改成 Go，为了跨平台 | 2023-10 公布计划，2025-02 第一个测试版，2026-02 正式版，约 27 个月；最初预计 3–4 个月（摘要）；中途换过一次界面技术 |
| [Playnite 11](https://github.com/JosefNemec/Playnite/issues/59) | 「基本从头重写」，原计划连界面一起换成 Avalonia | Linux 支持的请求从 2021 年谈到现在；2025-02 改口说 11 版先留在 WPF；截至 2026-12-06 发布页最新仍是 10.x |
| [XerahS](https://github.com/ShareX/XerahS) | 把 ShareX 搬上 Avalonia，自述完全用 AI 代理开发 | 约一年，主要贡献者 3,311 次提交，仍是 1.0 之前；README 自己建议偏好传统开发方式的用户继续用原版 |
| [Fluxzy](https://www.fluxzy.io/resources/blogs/electron-to-tauri-migration-fluxzy-desktop) | Electron 改成 Tauri，.NET 引擎作为独立进程保留 | 安装包 190 MB 降到 55 MB；两家的更新器不兼容，只能发一个过渡版让用户手动装，「有些老用户再也没升上来」 |
| Nexus Mods App | 和旧应用并行开发的新 .NET 应用 | 2026-01 宣布停止，理由是每个功能要做两遍（摘要，原文没打开） |

没有找到任何「Tauri 改 Avalonia」或反方向的公开记录，中英文各搜了一轮。所以这一步的工期只能类比，本文不给人月估计。能给的只有两头的参照：要搬的量是约 46 万行；上表里 DevToys 和 Wox 的重写分别用了约 17 和 27 个月（它们的代码量没有查，不能直接换算）。

**2026 年用 AI 做大规模移植：成功的例子和它们的条件。**

| 项目 | 规模和代价 | 靠什么验证 | 出了什么问题 |
|---|---|---|---|
| [Bun，Zig 移到 Rust](https://www.infoq.com/news/2026/09/bun-ai-rewrite-zig-rust-4-months/) | 535,496 行，四个月，64 个 AI 实例并行，按接口价约 16.5 万美元 | 原有的测试集超过一百万条断言，不依赖实现语言 | 19 个隐蔽的语义回归 |
| [GitHub Copilot 运行时，TypeScript 移到 Rust](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/) | 约 43 万行，约 14.5 周；[The Register 报道](https://theregister.com/devops/2026/09/18/microsoft-agentically-ports-copilot-runtime-to-rust-for-120k/5297549)代价约 12 万美元 | 128 个小 PR 逐个替换组件，每一步都要过全部既有的端到端测试，期间照常发了 135 个版本 | 「几十个」回归，有些进了稳定版 |
| [Ladybird 的 JS 引擎前端，C++ 移到 Rust](https://simonwillison.net/2026/Feb/23/ladybird-adopts-rust/) | 约 2.5 万行，约两周 | 新旧两条管线的输出逐字节相同，加上标准一致性测试集 | 报告零回归 |

这三个成功的例子有共同的前提：行为不变、只换语言；手里有一套和实现语言无关的大测试集，或者能和旧实现逐一比对输出。这些前提在浮屿身上是否成立，要分两半看（推断）：

- **Rust 后端换成 C#** 属于「行为不变、只换语言」，但 2,065 个 Rust 测试是用 Rust 写的，会跟着作废，得先建一层不依赖语言的行为测试才有裁判。而且浮屿的后端是常驻的系统层逻辑（窗口定位、穿透、托盘、注册表、WinRT、AppKit），正是 Copilot 那篇里回归最集中的「生命周期、隐式输入、平台细节」。
- **界面从 React 加 CSS 换成 XAML** 不是这种移植。没有可以比对的旧输出，228 个回归页和快照是针对网页界面的，全部作废，等于重新设计、重新验收。

即使在最理想的条件下也有回归：Bun 19 个，Copilot 几十个。Copilot 那篇作者的原话是「『能编译就是对的』只能当笑话用」。

**关于整体重写的老告诫**（都是摘要）：Joel Spolsky 2000 年以 Netscape 为例主张不要整体重写（[Joel on Software：永远不要做的事](https://www.joelonsoftware.com/2000/04/06/things-you-should-never-do-part-i/)）；Herb Caudill 2019 年看了六个案例，结论是在旧产品旁边做新的，而不是原地替换（[Simon Willison 摘录的六个重写故事](https://simonwillison.net/2019/Feb/19/lessons-6-software-rewrite-stories/)）。

### 9. 对既有调研的更正

本文和既有调研的结论没有冲突。下面是事实层面过时或需要补充的几处，原文不改，在这里按日期更正。

| 既有文档 | 原来写的 | 2026-12-06 查到的 |
|---|---|---|
| [桌面灵动岛开源项目](../product/dynamic-island-desktop-projects.md)（2026-11-12） | ClassIsland 是 C# / WPF | 现在是 .NET 8 + Avalonia，发布 Windows、macOS、Linux 安装包（macOS 和 Linux 自 1.7.105.1 起） |
| 同上 | DynamicWin 是 C# + WPF + SkiaSharp | 主仓库默认分支已不含源码，只用来放发布包；WPF + SkiaSharp 说的是旧版分支 |
| [桌面框架普查](desktop-frameworks.md)（2026-11-14） | 约 6.8 万行 Rust、325 个命令 | 当时是对的。现在是 163,149 行、526 个命令，界面约 22.4 万行（见第 1 节） |
| 同上 | 只看 Windows 和 macOS | 本文补了 Linux：任何方案在 Wayland 上都受限，见第 3.3 节 |
| 同上 | Elanis 基准：Windows 上 Electron 约 279 MB、Tauri 约 312 MB；macOS 上约 370 和 96 MB | 2026-12 更新后是 282、313、368、97 MB，只差几 MB，结论不变 |
| [原生界面类细项](desktop-frameworks-native.md)（2026-11-14） | Avalonia 最新 12.1.6；Windows App SDK 最新 2.6.5 | Avalonia 12.2.1（2026-12-01）；Windows App SDK 2.7.0（2026-11-17，[Windows App SDK 发布页](https://github.com/microsoft/WindowsAppSDK/releases)） |
| 同上 | Avalonia 的 macOS 后端里有 `AvnPanelWindow`（用了 NSPanel） | 本次读源码看到的类名是 `AvnPanel`，创建窗口时和 `AvnWindow` 二选一；源码里没有不激活样式，也没找到让应用选用它的公开接口 |
| 同上 | Raycast 2.0 于 2026-08-21 结束测试 | 本次搜索摘要里看到的是 08-25，未能确认哪个对，本文沿用 08-21 |

### 10. 没能核实的清单

**关于内存和性能**

- 同一应用、同一机器、三个系统上 Avalonia、WPF、WinUI 对 Tauri、Electron 的可复现基准：没找到。最接近的一份 Windows 11 对比只有二手转述，原文打不开，没有采用。
- Avalonia 空窗口在 JIT 和 Native AOT 下的内存、冷启动、发布体积：没有带方法说明的独立实测。社区模板自称的「约 18 MB 体积、约 20 MB 内存」没写测法。
- 透明、置顶、带模糊和动画的多窗口 Avalonia 应用的内存，Avalonia 里嵌一个 WebView 之后的总内存：没有任何公开数据。
- WPF、WinUI 3 常驻工具的闲置内存：没有可靠的公开实测。
- desk-widgets 的 33 MB、BigSurRainmeter 的 40–80 MB、WinOrbit 的约 80 MB：都是项目自述。

**关于岛窗口**

- 任何公开的 .NET 或 Avalonia 项目做成 macOS 上「不激活的 NSPanel、高于菜单栏、加入所有空间、盖住全屏应用」：没找到。
- Avalonia 在 macOS 上能不能用系统的毛玻璃视图做模糊；透明窗口逐帧改尺寸抖不抖。
- Windows 上 Avalonia 的不激活、分层透明、逐区域穿透组合起来的已知缺陷。
- Uno Platform 桌面的透明、无边框、点击穿透、不激活显示：没找到文档。
- 开源刘海应用（boring.notch、Atoll）的内存数字；boring.notch 的最低系统版本两份分项记录不一致（15.6 和 14）。

**关于 Linux**

- XWayland 回退下各项能力的实际表现：置顶、不激活显示、X11 输入区域是否被 GNOME 和 KDE 尊重、分数缩放下是否发虚、剪贴板同步是否只在 X11 窗口有焦点时进行。只能实机测。
- wayland.app 支持表的符号含义页面没写；GNOME 51 支持背景模糊协议这一格需要去 GNOME 的发布说明复核。
- Wayland 给窗口增加置顶请求的协议提案现在的状态。
- KDE 的专有协议对第三方应用是否开放；NWayland 的协议包里有没有 layer-shell。
- Avalonia 的 Wayland 后端是否向应用暴露底层的表面句柄。
- Tauri 的窗口能不能挂到 layer-shell 上：只有一个 Tauri 插件的源码页（摘要）和 Zebar 维护者的表态，没有实证。
- Avalonia 的 WebView 在 Linux 上落到 WebKitGTK 后能否透明、能否被 Avalonia 控件盖住。
- 各 Linux 岛类项目的置顶和定位实现没有读源码；Albert、Vicinae、Cap、Rubick 的逐系统细节没有逐页核实。
- 维护者关于 Linux 用户占比的直接说法；发行版仓库和 Flatpak 的下载量。
- .NET 的 D-Bus 库是否直接支持监听模式（读系统通知要用）；Flatpak 沙盒里能否监听。

**关于插件**

- Cordis 能不能在 Jint、ClearScript 或嵌入式 Node 里跑。
- 嵌入式 Node 放进 .NET 进程后的常驻内存和稳定性，以及在 macOS、Linux 上的打包签名。
- Avalonia 的 WebView 在 Native AOT 下是否可用。
- Raycast 2.0 里扩展界面由谁来画。
- NotchPeninsula 工程里的 JS 解释器依赖是不是用来跑第三方 JS 插件。
- 用描述式的动画能不能做出岛开合的手感。

**关于两套代码**

- Raycast、Fork、Telegram 各原生客户端的团队人数；Fork 两个版本之间有没有共享代码。
- Tailscale、NordVPN 的 Windows 和 macOS 图形界面用什么语言。
- C# 的 UniFFI 绑定生成器在 Native AOT 下是否可用。
- 用 AI 长期并行维护两套原生代码的复盘；Mole 的 Windows 版上线后的缺陷率。
- 浮屿各 Rust 模块对 Tauri 应用句柄的实际依赖深度（搜索只能给上限）。

**关于重写代价和参考项目**

- Tauri 改 Avalonia 或反方向的任何公开记录；桌面应用重写的金钱成本。
- Nexus Mods 停止开发的两条来源只读到摘要；Stability Matrix、Nexus Mods App 的界面是不是 Avalonia。
- 开源项目能不能用 Avalonia 的免费 Community 档和 Rider 的免费许可，要看条款原文。
- BigSurRainmeter 的 10 个插件 DLL 和辅助程序是原生的还是 .NET 的；Rainmeter 论坛上关于移植的讨论（论坛拒绝抓取）。
- Seelen UI 是否基于 Tauri（一份分项记录按 Tauri 归类，另一份注明框架名没有直接核实）、是否只有 Windows。
- 浮屿官方插件 16 个目录和「12 个已上架」的差异，macOS「开发中」37 项的真实完成度。

## 来源

下面是正文里实际引用过的链接，按来源类型分组，组内按在正文里第一次出现的顺序排列。

**本仓库文档**

- [桌面框架普查](desktop-frameworks.md)
- [原生界面类细项](desktop-frameworks-native.md)
- [原生界面下的插件架构](../plugin/native-plugin-architecture.md)
- [桌面灵动岛开源项目](../product/dynamic-island-desktop-projects.md)
- [macOS 刘海岛应用](../macos/macos-notch-apps.md)
- [内存与性能](memory-and-performance.md)
- [macOS 系统 API](../macos/macos-platform-apis.md)
- [同类开源项目普查表（本文附表）](dotnet-rewrite-cross-platform-projects.md)
- [对外契约](../../architecture/contracts.md)
- [数据存储](../../architecture/data-storage.md)
- [功能平台支持表 platforms.md](../../architecture/platforms.md)
- [插件平台第 3 版进度](../../architecture/plugins/v3-progress.md)
- [即时通讯消息来源调研 im-message-sources.md](../features/im-message-sources.md)

**GitHub 上的仓库、源码、issue、PR 和发布页**

- [desk-widgets 仓库数据](https://api.github.com/repos/whoissaaif/desk-widgets)
- [desk-widgets 的 build.bat](https://github.com/whoissaaif/desk-widgets/blob/main/build.bat)
- [desk-widgets 的 CLAUDE.md](https://github.com/whoissaaif/desk-widgets/blob/main/CLAUDE.md)
- [desk-widgets 的 Native.cs](https://github.com/whoissaaif/desk-widgets/blob/main/src/Native.cs)
- [desk-widgets README](https://github.com/whoissaaif/desk-widgets/blob/main/README.md)
- [desk-widgets issue 搜索](https://github.com/whoissaaif/desk-widgets/issues?q=mac+OR+macos+OR+linux+OR+cross-platform)
- [desk-widgets 的示例小组件](https://github.com/whoissaaif/desk-widgets/blob/main/samples/HelloWidget.cs)
- [desk-widgets 的 SECURITY.md](https://github.com/whoissaaif/desk-widgets/blob/main/SECURITY.md)
- [BigSurRainmeter 文件树](https://api.github.com/repos/fediaFedia/BigSurRainmeter/git/trees/main?recursive=1)
- [BigSurRainmeter 发布页](https://github.com/fediaFedia/BigSurRainmeter/releases)
- [BigSurRainmeter 的安装配置](https://github.com/fediaFedia/BigSurRainmeter/blob/main/RMSKIN/Rainstaller.cfg)
- [BigSurRainmeter 皮肤元数据](https://github.com/fediaFedia/BigSurRainmeter/blob/main/Extras/BackgroundBlur/Item.ini)
- [Rainmeter 仓库](https://github.com/rainmeter/rainmeter)
- [Rainmeter issue #198](https://github.com/rainmeter/rainmeter/issues/198)
- [Rainmeter PR #434](https://github.com/rainmeter/rainmeter/pull/434)
- [Deskset 仓库](https://github.com/jokyme/Deskset)
- [Avalonia 仓库](https://github.com/AvaloniaUI/Avalonia)
- [Photino.NET 仓库](https://github.com/tryphotino/photino.NET)
- [Electron.NET 仓库](https://github.com/ElectronNET/Electron.NET)
- [Avalonia 发布页](https://github.com/AvaloniaUI/Avalonia/releases)
- [CsWin32 仓库](https://github.com/microsoft/CsWin32)
- [Avalonia 的 AvnWindow.mm](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/master/native/Avalonia.Native/src/OSX/AvnWindow.mm)
- [Avalonia 的 WindowBaseImpl.mm](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/master/native/Avalonia.Native/src/OSX/WindowBaseImpl.mm)
- [tauri-nspanel](https://github.com/ahkohd/tauri-nspanel)
- [dotnet/macios 发布页](https://github.com/dotnet/macios/releases)
- [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter)
- [XerahS 仓库](https://github.com/ShareX/XerahS)
- [SharpHook 仓库](https://github.com/TolikPylypchuk/SharpHook)
- [Avalonia.Wayland 的 WindowImpl.cs](https://raw.githubusercontent.com/AvaloniaUI/Avalonia/main/src/Avalonia.Wayland/WindowImpl.cs)
- [Avalonia issue #22944](https://github.com/AvaloniaUI/Avalonia/issues/22944)
- [Avalonia PR #22945](https://github.com/AvaloniaUI/Avalonia/pull/22945)
- [NWayland 仓库](https://github.com/AvaloniaUI/NWayland)
- [Pot README 的 Wayland 支持一节](https://github.com/pot-app/pot-desktop#wayland-支持)
- [Zebar issue #293](https://github.com/glzr-io/zebar/issues/293)
- [Flameshot 仓库](https://github.com/flameshot-org/flameshot)
- [ClassIsland README](https://github.com/ClassIsland/ClassIsland/blob/master/README.md)
- [ClassIsland issue #1928](https://github.com/ClassIsland/ClassIsland/issues/1928)
- [ClassIsland 的 platforms 目录](https://github.com/ClassIsland/ClassIsland/tree/master/platforms)
- [ClassIsland 的 Linux 窗口服务](https://github.com/ClassIsland/ClassIsland/blob/master/platforms/ClassIsland.Platforms.Linux/Services/WindowPlatformService.cs)
- [Everywhere issue #520](https://github.com/Sylinko/Everywhere/issues/520)
- [Playnite issue #59](https://github.com/JosefNemec/Playnite/issues/59)
- [Proton VPN 的 Windows 客户端](https://github.com/ProtonVPN/win-app)
- [QuotaView 的 Windows 说明](https://github.com/Duoasa/QuotaView/blob/HEAD/Windows/README.md)
- [CodeIsland 的 Windows 说明](https://github.com/wxtsky/CodeIsland/blob/HEAD/windows/README.md)
- [coucou 仓库](https://github.com/Louis-CFM/coucou)
- [Stats issue #3786](https://github.com/exelban/stats/issues/3786)
- [UniFFI 的 README](https://raw.githubusercontent.com/mozilla/uniffi-rs/main/README.md)
- [UniFFI 的变更日志](https://raw.githubusercontent.com/mozilla/uniffi-rs/main/CHANGELOG.md)
- [uniffi-bindgen-cs 仓库](https://github.com/NordSecurity/uniffi-bindgen-cs)
- [Beyond.NET 仓库](https://github.com/royalapplications/beyondnet)
- [boring.notch 的窗口类](https://github.com/TheBoredTeam/boring.notch/blob/HEAD/boringNotch/components/Notch/BoringNotchWindow.swift)
- [DynamicNotchKit 的面板类](https://github.com/MrKai77/DynamicNotchKit/blob/HEAD/Sources/DynamicNotchKit/Utility/DynamicNotchPanel.swift)
- [microsoft-ui-xaml 讨论 #10746](https://github.com/microsoft/microsoft-ui-xaml/discussions/10746)
- [ClassIsland](https://github.com/ClassIsland/ClassIsland)
- [Everywhere](https://github.com/Sylinko/Everywhere)
- [DevToys 2](https://github.com/DevToys-app/DevToys)
- [Wox 2](https://github.com/Wox-launcher/Wox)
- [Flow Launcher](https://github.com/Flow-Launcher/Flow.Launcher)
- [BrimDeck](https://github.com/MoFeng2223/BrimDeck)
- [WinLand](https://github.com/luolangaga/WinLand)
- [boring.notch](https://github.com/TheBoredTeam/boring.notch)
- [Atoll](https://github.com/Ebullioscopic/Atoll)
- [SuperIsland](https://github.com/shobhit99/SuperIsland)
- [Zebar](https://github.com/glzr-io/zebar)
- [ClassIsland issue #880](https://github.com/ClassIsland/ClassIsland/issues/880)
- [Flow Launcher issue #3800](https://github.com/Flow-Launcher/Flow.Launcher/issues/3800)
- [Flow Launcher issue #4526](https://github.com/Flow-Launcher/Flow.Launcher/issues/4526)
- [Flow Launcher PR #4705](https://github.com/Flow-Launcher/Flow.Launcher/pull/4705)
- [DynamicWin 仓库](https://github.com/FlorianButz/DynamicWin)
- [DynamicWin 旧版的工程文件](https://github.com/59xa/DynamicWin-Legacy/blob/release/DynamicWin/DynamicWin.csproj)
- [Fuwni/dynamic-island-windows](https://github.com/Fuwni/dynamic-island-windows)
- [Atoll issue #944](https://github.com/Ebullioscopic/Atoll/issues/944)
- [Jint 仓库](https://github.com/sebastienros/jint)
- [ClearScript](https://github.com/ClearFoundry/ClearScript)
- [node-api-dotnet 仓库](https://github.com/microsoft/node-api-dotnet)
- [Wox v2 计划讨论](https://github.com/Wox-launcher/Wox/discussions/3937)
- [Elanis 的框架基准](https://github.com/Elanis/web-to-desktop-framework-comparison)
- [Windows App SDK 发布页](https://github.com/microsoft/WindowsAppSDK/releases)

**微软和 Apple 的官方文档**

- [Microsoft Learn：System.Drawing.Common 只支持 Windows](https://learn.microsoft.com/en-us/dotnet/core/compatibility/core-libraries/6.0/system-drawing-common-windows-only)
- [.NET 支持政策](https://dotnet.microsoft.com/platform/support/policy/dotnet-core)
- [.NET MAUI 支持的平台](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms)
- [Microsoft Learn：Native AOT 概览](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/)
- [Microsoft Learn：桌面应用调用 WinRT](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/winrt-apis-desktop-apps)
- [Microsoft Learn：通知监听](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener)
- [Apple 文档：nonactivatingPanel](https://developer.apple.com/documentation/appkit/nsnonactivatingpanelmask.md)
- [Microsoft Learn：发布 macOS 上的 .NET 应用](https://learn.microsoft.com/en-us/dotnet/core/deploying/macos)
- [Microsoft Learn：Native AOT 交叉编译](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/cross-compile)
- [Apple 文档：safeAreaInsets](https://developer.apple.com/documentation/appkit/nsscreen/safeareainsets.md)
- [Apple 开发者论坛 826308](https://developer.apple.com/forums/thread/826308)
- [微软 UI Reactor：高级窗口指南](https://microsoft.github.io/microsoft-ui-reactor/main/guides/windowing-advanced)
- [Microsoft Learn：Window.AllowsTransparency](https://learn.microsoft.com/en-us/dotnet/api/system.windows.window.allowstransparency)
- [Microsoft Learn：程序集的可卸载性](https://learn.microsoft.com/dotnet/standard/assembly/unloadability)
- [Microsoft Learn：命令面板的扩展模型](https://learn.microsoft.com/en-us/windows/powertoys/command-palette/extensibility-overview)

**界面框架和打包工具的官方文档、博客、包页面**

- [Rainmeter 开发者文档](https://docs.rainmeter.net/developers/)
- [Avalonia 支持的平台](https://docs.avaloniaui.net/docs/supported-platforms)
- [Avalonia 定价页](https://avaloniaui.net/pricing)
- [Uno Platform 7.0 发布博客](https://platform.uno/blog/uno-platform-7-0/)
- [Uno 的 Skia 桌面文档](https://platform.uno/docs/articles/features/using-skia-desktop.html)
- [Uno Platform 定价页](https://platform.uno/pricing)
- [Avalonia 12 发布博客](https://avaloniaui.net/blog/avalonia-12)
- [Avalonia 12.2 发布说明](https://avaloniaui.net/blog/release-12-2)
- [Avalonia 的分档调整说明](https://avaloniaui.net/blog/retiring-accelerate)
- [Avalonia 热重载正式发布](https://avaloniaui.net/blog/hot-reload-ga)
- [Avalonia 的 Native AOT 文档](https://docs.avaloniaui.net/docs/deployment/native-aot)
- [Avalonia WebView 的 NuGet 包](https://www.nuget.org/packages/Avalonia.Controls.WebView/)
- [Avalonia 的 NativeWebView 文档](https://docs.avaloniaui.net/controls/web/nativewebview)
- [Avalonia WebView 快速上手](https://docs.avaloniaui.net/accelerate/components/webview/quickstart)
- [Avalonia 的原生互操作文档](https://docs.avaloniaui.net/docs/app-development/native-interop)
- [Avalonia 的 Win32Properties](https://api-docs.avaloniaui.net/docs/T_Avalonia_Controls_Win32Properties)
- [Avalonia 的 Windows 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/windows)
- [Avalonia 的 macOS 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/macos)
- [Tmds.DBus.Protocol](https://www.nuget.org/packages/Tmds.DBus.Protocol)
- [Avalonia 博客：为 Avalonia 带来 Wayland 支持](https://avaloniaui.net/blog/bringing-wayland-support-to-avalonia)
- [Avalonia 的 Linux 平台指南](https://docs.avaloniaui.net/docs/platform-specific-guides/linux)
- [Avalonia 12.1 发布说明](https://avaloniaui.net/blog/release-12-1)
- [Avalonia.Wayland 的 NuGet 包](https://www.nuget.org/packages/avalonia.wayland/)
- [Avalonia 的 TrayIcon 文档](https://docs.avaloniaui.net/docs/reference/controls/tray-icon)
- [Tauri：Linux 图形问题](https://v2.tauri.app/develop/debug/linux-graphics/)
- [Velopack 的 Windows 文档](https://docs.velopack.io/packaging/operating-systems/windows)
- [Velopack 的 macOS 文档](https://docs.velopack.io/packaging/operating-systems/macos)
- [Velopack 的 Linux 文档](https://docs.velopack.io/packaging/operating-systems/linux)
- [Velopack 的交叉打包文档](https://docs.velopack.io/packaging/cross-compiling)

**Linux 桌面、Wayland 协议和各项目的 Linux 文档**

- [GNOME 论坛：窗口置顶](https://discourse.gnome.org/t/any-way-to-set-window-always-on-top-programmatically/31579)
- [GNOME Shell issue 6170](https://gitlab.gnome.org/GNOME/gnome-shell/-/issues/6170)
- [xdg-desktop-portal 的 Clipboard 文档](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html)
- [wayland.app：wlr-layer-shell 协议和支持表](https://wayland.app/protocols/wlr-layer-shell-unstable-v1)
- [wayland.app：ext-data-control 协议和支持表](https://wayland.app/protocols/ext-data-control-v1)
- [wayland.app：ext-background-effect 协议和支持表](https://wayland.app/protocols/ext-background-effect-v1)
- [GNOME 48 开发者说明](https://release.gnome.org/48/developers/)
- [Xfce 跟踪器里关于全局快捷键 portal 支持情况的汇总](https://gitlab.xfce.org/xfce/xfwl4/-/issues/93)
- [Kando 的 Linux 安装文档](https://kando.menu/installation-on-linux/)
- [CopyQ 已知问题](https://copyq.readthedocs.io/en/latest/known-issues.html)
- [Vicinae 的 GNOME 说明](https://docs.vicinae.com/quickstart/gnome)
- [Espanso 的 Linux 安装页](https://espanso.org/docs/install/linux/)

**产品官网、工程博客、媒体报道和个人文章**

- [DevToys 2.0 的技术回顾](https://devtoys.app/blog/the-journey-to-devtoys-2.0)
- [Fluxzy 的迁移复盘](https://www.fluxzy.io/resources/blogs/electron-to-tauri-migration-fluxzy-desktop)
- [Hopp 博客：对 WebKit 的不满](https://gethopp.app/blog/hate-webkit)
- [Tabularis：用了六个月 Tauri](https://hackernoon.com/six-months-with-tauri-the-benefits-and-the-bill)
- [JetBrains：Rider 非商业免费](https://blog.jetbrains.com/blog/2024/10/24/webstorm-and-rider-are-now-free-for-non-commercial-use/)
- [GitHub 工程博客：四位原生开发者怎么写出 Electron 应用（GitHub Desktop，2017）](https://github.blog/engineering/architecture-optimization/how-four-native-developers-wrote-an-electron-app/)
- [1Password 8 的回顾](https://1password.com/blog/1password-8-the-story-so-far)
- [Raycast 2.0 的技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)
- [Devolutions：RDM 代码库的现代化](https://devolutions.net/blog/modernizing-the-codebase-of-rdm-a-journey-from-2008-to-2024/)
- [Raycast for Windows 公告](https://www.raycast.com/blog/raycast-for-windows.md)
- [Ghostty 的设计说明](https://ghostty.org/docs/about)
- [HandBrake 的 Windows 构建文档](https://handbrake.fr/docs/en/latest/developer/build-windows.html)
- [Fork 的关于页](https://fork.dev/about)
- [少数派：Mole 作者谈客户端开发](https://sspai.com/post/117713)
- [Tailscale 的守护进程文档](https://tailscale.com/docs/reference/tailscaled)
- [Ockam：Swift 应用调用 Rust](https://dev.to/build-trust/how-we-built-a-swift-app-that-uses-rust-102f)
- [NotchPulse 的自述](https://www.producthunt.com/products/notchpulse-by-alpstar)
- [TickerNotch 作者的复盘](https://setapp.com/tech-talks/reduce-notch-app-cpu-usage)
- [Proton VPN 2026 路线图](https://protonvpn.com/blog/2026-spring-summer-roadmap)
- [WindowsForum：ZoomIt 的 Mac 移植](https://windowsforum.com/news/zoomit-for-mac-arrives-via-github-copilot-assisted-port.444783/)
- [Breunig：为什么 Claude 是 Electron 应用](https://dbreunig.com/2026/02/21/why-is-claude-an-electron-app.html)
- [Wox 2.4.0 更新日志](https://www.woxlauncher.com/changelog/2.4.0.html)
- [Raycast 开发者 FAQ](https://developers.raycast.com/faq)
- [Playnite 11 文档](https://api.playnite.link/docs/wpfdevel11/manual/intro.html)
- [ctco.blog：MAUI 对 Avalonia](https://www.ctco.blog/posts/maui-vs-avalonia-2026-cross-platform-dotnet-ui/)
- [V2EX：Avalonia 内存占用的讨论（2023）](https://www.v2ex.com/t/955040)
- [Windows Latest：新版 WhatsApp 的实测](https://www.windowslatest.com/2025/11/22/i-tested-the-new-whatsapp-for-windows-11-a-web-wrapper-and-its-a-performance-nightmare)
- [InfoQ：Bun 用 AI 从 Zig 移到 Rust](https://www.infoq.com/news/2026/09/bun-ai-rewrite-zig-rust-4-months/)
- [GitHub 博客：用 Copilot 把 Copilot 运行时移到 Rust](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)
- [The Register：Copilot 运行时移植到 Rust 的报道](https://theregister.com/devops/2026/09/18/microsoft-agentically-ports-copilot-runtime-to-rust-for-120k/5297549)
- [Simon Willison：Ladybird 的 JS 引擎前端移到 Rust](https://simonwillison.net/2026/Feb/23/ladybird-adopts-rust/)
- [Joel on Software：永远不要做的事](https://www.joelonsoftware.com/2000/04/06/things-you-should-never-do-part-i/)
- [Simon Willison 摘录的六个重写故事](https://simonwillison.net/2019/Feb/19/lessons-6-software-rewrite-stories/)
