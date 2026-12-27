# 浮屿要把窗口管理做到哪一步

> 2026-12-26 · 问题是群友提出的 SwitchToys 是否值得做，纯 Rust 版浮屿应该接住哪部分。读了[金山文档全文](https://www.kdocs.cn/l/cjyST059iqqy)及配图，按工具名、window switcher、workspace recall、task resumption 检索产品官网、GitHub、Microsoft Learn、Apple 支持和人机交互研究。对照本地 main 的 `9e08861e4`，只看新版源码、行为清单和设计。没有安装竞品或做性能实测。本文是产品建议，未立项。

## 结论

**值得做的第一件事，是让用户从浮屿跳出去之后，仍然能一步回到被打断的那个窗口。** 换代前先把现有的跳转、分屏和焦点交还做准。换代后用一个可选官方插件验证「回到刚才」，暂缓独立软件、替换 Alt+Tab 和接管桌面。

最能说明价值的是这个场景。用户在两个 Excel 窗口中的「报价表」改数字，点岛上微信提醒，打开群里的 PDF，再用浏览器核一条数据。此时按一次 Alt+Tab 通常回到 PDF。浮屿可以保留「回到报价表」这个入口。用户点它，原表回到前台，微信和 PDF 照旧开着。若群消息扫一眼就够，连这个入口都不该出现。

这个建议有三个前提。

1. **有实际痛点，市场规模未知。** 群友给出了一条长期使用者的工作路径，评分是个人体验。早期的[微软 CHI 现场研究](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/11/CHI_2007_Iqbal_Horvitz-1.pdf#page=9)也观察到，中断之后找回多应用上下文有困难，恢复提示本身还可能造成干扰。它支持研究这个问题，不能证明今天的浮屿用户都需要这个功能。
2. **功能重合度比原文估计的高。** 群友链接的 [WindowTabs 分支](https://github.com/leafOfTree/WindowTabs)已经把标签、搜索、手势、分屏、工作区、圆盘和卡片放到一起。仓库列有 2026-12-24 的预览记录。不能把原项目的停更判断沿用到这个分支，也不能从功能表推断它在群友机器上不卡。
3. **时机要服从换代。** [此前竞品调研](competitive-landscape.md)认为系统已足够处理窗口管理。对常规平铺我仍同意，对跨应用打断后的返回，值得单独验证。[新版 PRD 的范围](../../architecture/rust-rewrite/prd.md#范围)明确要求功能对齐前不加新功能。下文的试验不改变这一安排。

## 群友的 11 款工具，逐项怎么取舍

第一列和分组来自[群友原文](https://www.kdocs.cn/l/cjyST059iqqy)。第二列只列能核到的能力，末列是产品判断。「卡顿」「界面过时」「80 分」等主观反馈没有当成横向跑分。

| 原文分组和工具 | 核到的能力 | 浮屿应怎样处理 |
|---|---|---|
| 值得做 · WindowTabs | [所链分支](https://github.com/leafOfTree/WindowTabs)支持跨应用标签组、按组搜索、轮盘与卡片、工作区和命令行 | 借鉴一组窗口一个名字。需要分组时先在侧边翼提供入口，避免给每个外部窗口贴标签条。已有用户可以优先试接工作区命令 |
| 值得做 · AltSnap | [项目说明](https://github.com/RamonUnch/AltSnap)支持按住修饰键在窗口任意位置移动、缩放，有排除规则 | 直接操控的手感值得研究。先验证参与者是否真想替换它。只嫌设置难用，重写整套拖拽的回报很低 |
| 值得做 · Alt-Tab Terminator | [官网](https://www.ntwind.com/software/alttabter.html)可按标题和程序名筛选，预览所选应用 | 先做同应用多窗口辨认和键盘确认。只有标题不足以区分的情况才考虑按需预览 |
| 值得做 · WGestures | [官网与更新记录](https://www.yingdev.com/projects/wgestures)包含手势提示、窗口置顶和作用于指针下窗口等能力 | 让手势调用与键盘相同的动作，明确对谁生效。先验证两三个高频动作，保留普通右键 |
| 值得做 · Dexpot | [官网](https://dexpot.de/?lang=en)面向虚拟桌面。[更新记录](https://dexpot.de/?id=changelog)列出 1.6.14，官网另有 2016 年兼容性说明 | 用任务组减少候选窗口。不要为了分组隐藏其他应用或维护一套虚拟桌面 |
| 值得做 · Fences 7 | [Stardock](https://www.stardock.com/products/fences/)提供桌面文件、文件夹、快捷方式的分区和自动归类 | 图标整理与找回运行中窗口是两个需求。前者先用启动台、文件中转和侧边翼承接，不接管系统桌面图标 |
| 值得做 · CLaunch | [作者站](https://ss1.xrea.com/pyonkichi.g1.xrea.com/en/claunch.html)有启动器和窗口操作插件，[窓の杜](https://forest.watch.impress.co.jp/library/software/claunch/)介绍鼠标、键盘和按钮面板 | 沿用启动台的快捷项，让用户从侧边翼直接到常用入口。区分「打开应用」和「切到正在开的某份文件」 |
| 已有成品 · ZTools | [官方说明](https://www.ztools.cn/faq.html)以键盘输入框搜索应用、文件和插件 | 沿用浮屿统一搜索。增加「窗口」这一种结果，避免再造启动器和插件市场 |
| 已有成品 · Quicker | [快捷面板](https://getquicker.net/)有 28 个可视按钮，[轮盘](https://www.getquicker.net/KC/Manual/Doc/circle-menu)另有方向操作和按应用分配 | 借鉴全局与当前应用共用位置的逻辑。轮盘适合少量位置固定的动作，频繁变化的长窗口列表先用搜索 |
| 已有成品 · PowerToys | [Command Palette](https://learn.microsoft.com/en-us/windows/powertoys/command-palette/overview)能切窗，[Window Hopper](https://learn.microsoft.com/en-us/windows/powertoys/window-hopper)切同应用窗口，[FancyZones](https://learn.microsoft.com/en-us/windows/powertoys/fancyzones)能在同区轮换，[Workspaces](https://learn.microsoft.com/en-us/windows/powertoys/workspaces)能移已有窗口并启动缺少的应用 | 把这套组合作为 Windows 对照组。单做「一个快捷键摆好办公软件」很难成为使用浮屿的理由 |
| 浮屿 · Fuyu | 原文描述的是现有桌面版。[纯 Rust 版](../../../src/fuyu/README.md)是另一个内部开发版本，[随包插件清单](../../../src/fuyu/app/packaging/bundled.json)在核对时为空 | 多利用消息、待办、AI 会话提供的跳转理由。岛保持简短，窗口多时把选择交给搜索和侧边翼 |

### 另外几组决定优先级的对照

- **日常两窗切换。** [Windows 贴靠组](https://support.microsoft.com/en-us/windows/experience/snap-your-windows)已能从任务栏、任务视图和 Alt+Tab 找回组合。[macOS 平铺](https://support.apple.com/guide/mac-help/tile-app-windows-mchlef287e5d/27/mac/27)支持拖边、绿色按钮和键盘操作。只在 A、B 间来回时，浮屿多弹一个框很可能更慢。
- **切换器的外观。** Windows 的 [Groupy](https://www.stardock.com/products/groupy/) 和 [AltTabby](https://www.stardock.com/products/alttabby/)已有跨应用标签与按组切换。Mac 的 [AltTab](https://alt-tab.app/)按具体窗口预览切换，[Rectangle](https://rectangleapp.com/)专做摆窗。外观能改善辨认，无法独自解决「到底该回哪一个」。
- **工作区恢复。** [DisplayFusion](https://www.displayfusion.com/HelpGuide/WindowPositionProfiles/?PDF=1#page=4)能保存窗口位置。[Raycast](https://manual.raycast.com/window-management)有恢复位置及多窗布局。[ReCue](https://recue.hamsterbase.com/en/)尤其值得体验，按项目找回编辑器、终端、浏览器窗口和部分标签，还提供命令行。这些产品已经在探索按项目分组。浮屿可以少要求一步预先建组，利用用户从提醒跳出的那一刻。
- **自动平铺。** [GlazeWM](https://github.com/glzr-io/glazewm) 和 [AeroSpace](https://github.com/nikitabobko/AeroSpace)代表另一类长期管理窗口布局的工具。对已用这类工具的人，浮屿先支持只切焦点、完全不动位置，避免两边互相纠正。

## 纯 Rust 版现在走到了哪里

下面区分主程序已经提供的服务、插件源码写好的行为与仍需真机确认的部分。安装、启用、冷启动和系统许可都会改变实际可用性。

| 环节 | 代码证据 | 还差什么 |
|---|---|---|
| 找出普通窗口 | [windows/v1](../../../src/fuyu/sdk/system/desktop/src/windows.rs)有列表、前台窗口、聚焦、摆放、全屏覆盖、Windows 任务栏闪烁。[主程序已注册实现](../../../src/fuyu/app/system/all/src/desktop.rs) | 列表次序不能当完整使用历史。[Windows](../../../src/fuyu/app/system/desktop/src/windows/win.rs)会过滤隐藏、无标题、工具窗口等。跨桌面、托盘和应用内部标签不能靠这个列表包办 |
| 交还焦点 | [外壳记录借用键盘前的目标](../../../src/fuyu/app/shell/native/src/rules/focus.rs)，[Windows 面板](../../../src/fuyu/app/shell/native/src/win/panel.rs)记录窗口，[Mac 端](../../../src/fuyu/app/shell/native/src/mac/order.rs)记录外部进程 | 用户已经转去第三个应用后，需要一个单独的、由用户主动触发的返回动作。Mac 同一进程内多个窗口尤其要区别 |
| 从消息跳出 | [消息插件](../../../src/fuyu/plugins/messages/src/open.rs)优先找匹配应用的第一个窗口并尝试聚焦，另有启动和托盘分支 | 点微信提醒不保证打开对应群聊。不能把成功叫起应用显示成已到会话 |
| 从 AI 提醒跳出 | [会话跳转契约](../../../src/fuyu/sdk/contracts/agents/src/jump.rs)区分没到、到了窗口、到了会话。[提醒界面](../../../src/fuyu/plugins/agent-notices/src/view.rs)也区分结果 | [终端清单](../../../src/fuyu/plugins/terminals/CHECKLIST.md)仍列 Windows Terminal 标签定位等欠缺。[reach/v1](../../../src/fuyu/plugins/terminals/src/missing.rs)在这个版本只找到插件侧声明，未找到主程序提供端。先核对这些迁移缺口 |
| 摆放与跨屏 | [window-snap 清单](../../../src/fuyu/plugins/window-snap/Cargo.toml)声明 12 个命令，含半屏、四角、铺满、居中、移到上一屏、下一屏。[实现](../../../src/fuyu/plugins/window-snap/src/lib.rs)在调用时取前台窗口 | [真机清单](../../../src/fuyu/plugins/window-snap/CHECKLIST.md)仍留混合缩放多屏和 Mac 验证。选中搜索结果后再执行「左半屏」可能摆错窗口，需要把指定目标传到执行端 |
| 搜索、侧边翼、动作 | [搜索](../../../src/fuyu/plugins/search/README.md)支持插件来源，[启动台](../../../src/fuyu/plugins/launcher/README.md)管理应用和快捷项，[侧边翼](../../../src/fuyu/app/shell/ui/src/wing/window.rs)有不主动取焦点的弹窗，[动作](../../../src/fuyu/plugins/actions/src/steps.rs)可调命令与外部程序 | 现有页面和命令可复用。没找到面向全部应用的窗口搜索、跨应用返回或窗口组。[快捷键服务](../../../src/fuyu/sdk/system/input/src/hotkey.rs)也不能直接处理连续拖拽 |

## 产品怎么落地

### 第一个试验只做「回到刚才」

**顶部负责告诉我发生了什么，侧边负责放我主动保留的东西，键盘负责快速找到目标。** 第一轮只需要岛和一个可选命令，窗口列表和分组按实际需求再加。不要把标签、文件、消息、搜索和缩略图同时常驻在岛上。

| 用户动作 | 建议行为 | 不确定时 |
|---|---|---|
| 扫一眼横幅、在岛上完成审批 | 保持原窗口，不创建返回入口 | 不抢焦点，不弹第二条提示 |
| 从消息或 AI 提醒主动跳出 | 在浮屿拿焦点前记下外部窗口 A。确认跳到了另一个应用或窗口 B 后，在原提醒附近提供「回到 Excel」。展开时才显示可辨认的文件名 | 跳转失败、实际没离开 A、来源不明，都不替换已有记录 |
| 在 B 开附件 C、再查资料 D | 保留 A。用户自己切窗不会改写 A。第一轮只保留一个，第二次从岛跳出时若旧入口还在，仍保留最初的 A | 不推测用户什么时候处理完，不倒计时强行切回 |
| 点返回或调用命令 | 重新核对 A，明确操作一次，只切焦点，成功即清除。默认不改位置、不关闭 B/C/D | 已关闭就说明原因。多个同名候选交用户选。权限不足时只提供能保证的操作 |
| 用户自行回到 A、关闭入口、锁屏或退出 | 清掉短期记录，允许按应用排除，插件停用时注销监听和热键 | 内存记录不进入日志、同步或最近项目。敏感场景只显示应用名 |

这里的「回到」以**外部窗口**为最低可验证单位。同一个浏览器窗口里换了标签、同一编辑器换了文件，单靠窗口 ID 不知道原标签和光标。只有应用适配器明确返回会话或标签时才显示更精确的承诺。任务已换了的用户可以忽略或关掉入口，不用先整理工作区。

### 其他想法按证据推进

1. **迁移期间先做已有行为的核对。** 按现有清单验证多窗口下点提醒、搜索后取消、原窗口最小化、多屏搬窗。分开记「找错了」「系统拒绝」「只到了应用」「到了窗口但没到标签」。不以本调研为由扩张换代范围。
2. **换代后验证单次返回。** 先选 Windows，包含普通办公和多终端两类人。额外对照「用户最近在哪个应用」和「从哪一个窗口被打断」是否经常不同。若主要烦恼其实是找陌生窗口，就优先验证下一项。
3. **补正在运行的窗口搜索。** 支持按程序名、标题过滤，区分「切到」和「新开」，辅助信息列出屏幕、最小化状态。同一窗口的副动作可以是左半屏或移到另一屏。鼠标用户从侧边翼看同一批结果。选择期间冻结行序，按 Esc 完整取消。
4. **再做用户主动固定的任务组。** 例如「对账」包含表格、银行网页所在窗口、PDF。先只召回仍开的窗口，默认聚焦上次使用的那个，另给「摆回布局」。窗口缺失不自行启动，拔掉副屏不把窗口放到屏外。先支持当前会话，跨重启涉及文件、网页和应用恢复规则，单独评估。
5. **再看是否需要轮盘和手势。** 适合放返回、左右分屏、搬屏等位置固定的动作。长列表继续用搜索。先允许用户自选触发键与应用排除项，避开 Alt+Tab、浏览器右键、中键开标签、游戏、远程桌面及已有工具。点击和拖动若分不清，优先保留系统行为。

### 架构取舍

| 路径 | 收益 | 代价与判断 |
|---|---|---|
| 全部并入岛的外壳 | 入口直接 | 每个用户承担全局输入和窗口兼容成本，偏离[插件边界](../../../src/fuyu/AGENTS.md)。只把通用的焦点与系统调用留给主程序 |
| 可选官方插件，复用现有入口 | 能拿到「谁触发了这次离开」，与已有通知、会话、命令衔接，能单独停用 | 推荐。现有消息与 AI 插件需在主动跳转前后协作，单个插件靠监听前台变化不能可靠推断原因 |
| 对接已安装的专项软件 | 能低成本验证用户想不想从岛调用工作区 | [WindowTabs](https://github.com/leafOfTree/WindowTabs)列出 `--workspace` 和 `--command`，[ReCue](https://recue.hamsterbase.com/en/)有 CLI。可用[动作插件](../../../src/fuyu/plugins/actions/README.md)试接用户自己配置的命令。尚未做互通验证，尤其要核对首次确认、程序常驻与超时行为 |
| 独立 SwitchToys | 可以专门服务不要岛、只要桌面操控的人 | 先观察关闭岛后是否仍有稳定使用，需求是否集中在持续拖拽、全局切换和深度系统集成。若成立再考虑独立发行，仍优先共用系统层和插件契约 |

主程序按[新版分层](../../../src/fuyu/app/AGENTS.md)负责平台差异、焦点归属和实时输入。插件负责哪些事件需要返回、如何分组、如何呈现。业务插件之间通过 SDK 契约协作，不能互相引用。跨应用返回需要补的最小信息是「这次主动跳转的来源」与「跳转结果」，可先用短期引用传递，不必把所有窗口标题广播给别的插件。

### 影响手感的四个具体问题

- **记准来源。** [前台订阅](../../../src/fuyu/app/system/desktop/src/windows/mod.rs)按 250 毫秒轮询，可能遗漏快速切换。一次切窗实际用了多久需要另测。借键盘前记录来源，发起动作时再核对。不要用最近一次轮询结果盲猜，也不要在每次鼠标移动时跨插件调用 [place](../../../src/fuyu/app/system/desktop/src/windows/service.rs)。
- **不要让搜索记住短命窗口。** [搜索契约](../../../src/fuyu/sdk/contracts/search/src/source.rs)交清单会跨重启保存，每个来源单次现查最多显示 20 项，结果标识按可长期固定设计。[搜索逻辑](../../../src/fuyu/plugins/search/src/book.rs)空文本不发起现查，[固定与使用记录](../../../src/fuyu/plugins/search/src/lib.rs)另有存储。首轮可先只注册一个稳定的「回到刚才」命令。以后列窗口要支持临时结果、空查询与分页，并让临时结果跳过固定和使用历史，不能直接把原始句柄当搜索项 ID。
- **落点要回读。** Windows 的[窗口句柄可复用](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-iswindow)，[系统可以拒绝置前](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)。短期引用也需核验进程、窗口存活及是否仍是预期目标，操作后确认前台，拿不准就停止。[公开的虚拟桌面接口](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ivirtualdesktopmanager)只有查询归属、判断当前桌面和移动窗口等有限能力。[Workspaces 官方问答](https://learn.microsoft.com/en-us/windows/powertoys/workspaces)也说明摆回几何位置不等于恢复系统贴靠关系。
- **分开处理 Mac 权限与预览。** [Mac 聚焦实现](../../../src/fuyu/app/system/desktop/src/windows/mac/forward.rs)可能仅激活应用就返回成功，[摆窗实现](../../../src/fuyu/app/system/desktop/src/windows/mac/place.rs)拒绝原生全屏。缺[辅助功能权限](https://support.apple.com/en-ie/guide/mac-help/mh43185/27/mac/27)时不要宣称精确定位。预览另涉[屏幕录制权限](https://support.apple.com/en-euro/guide/mac-help/mchld6aa7d23/27/mac/27)，可先用图标和可读标题。Windows 若确有需要再评估 [DWM 动态缩略图](https://learn.microsoft.com/en-us/windows/win32/dwm/thumbnail-ovw)，只渲染选中项，关闭即释放。

## 怎么检验「每一环都要 80 分」

建议做一次同人对照，先邀请 6–10 名高频切窗者做方向判断，包含只用系统的人、装多款工具的人和双屏用户。让每个人用自己的熟练方案与原型各做同一组任务，交替先后顺序，保留现有工具作为真实基线。以下门槛是建议值，尚未实测。

| 场景 | 首先看什么 |
|---|---|
| A → B → A，只有两个窗口 | 不增加原有操作，不干扰系统快捷键。直接 Alt+Tab 胜出也可以 |
| 报价表 A → 微信 → 附件 → 浏览器 → A | 从决定返回到正确窗口能输入的耗时、按键或点击次数、切错次数。目标是多跳场景中位耗时至少缩短 30% |
| 20–50 个窗口、同应用同名文档、多个终端标签 | 分开统计应用、窗口、会话命中率和无法确认率。误切与主动拒绝分开记，避免靠拒绝所有请求得到高分 |
| 混合缩放双屏、拔屏、全屏、系统拒绝、Mac 未授权 | 不越界、不强移、不误报成功。用户自行换焦点后，迟到的结果不能再把焦点抢走 |
| 首次用、插件闲置后唤醒、连续快速切换、与现有工具共存 | 分开记录冷启动和热启动。热态从输入到可选择首帧建议看 P95 是否低于 100 毫秒，另记确认到系统实际置前的耗时、误触和空闲资源开销 |

一周后看谁还主动使用，以及他们因此少做了哪一步。若只在演示时吸引人，或用户大量时间仍花在应用内找标签，暂停扩充入口，优先修落点。若主要痛点是调大小时卡顿，应另测拖动帧间隔、指针跟随和松手后回弹，不能拿搜索首帧替代。

最值得向这位群友追问的是最近一次切错的完整经过、当时同时开的工具和显示器，以及卡顿发生在呼出、选中、松手还是窗口落位。一个脱敏的真实操作过程，比再补十款软件更能决定下一步。
