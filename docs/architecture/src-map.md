---
status: active
last_reviewed: 2026-12-08
---

# 前端目录地图（src/desktop/ui/）

`src/desktop/ui/` 下每个窗口、功能和通用目录放什么、入口文件在哪。这份是用来查的：动一个目录前搜它那一行（`grep -n "<目录名>/" docs/architecture/src-map.md`），不用整份读。分层和写法规则在 [src/desktop/ui/AGENTS.md](../../src/desktop/ui/AGENTS.md)，两处说法不一致时以它为准；单个功能目录里该有哪些文件也写在那里。

新增、移动、删除目录，或目录的职责变了，在同一提交里改这里。

```text
src/
├── main.tsx                 # 唯一入口：按 ?window= 动态加载 windows/ 下对应的根组件，每个窗口只加载自己的代码（不要改回静态导入）；每个窗口的内容都包在同一个错误边界里（components/window-crash/），新窗口不用另加
├── windowServicesLoader.ts  # 渲染前按窗口加载各功能的 plugin/services.ts（窗口服务），main.tsx 先调它
├── windowServicesMap.ts     # 每种窗口要加载哪些功能的窗口服务（岛和侧边翼全要，设置、截图、剪贴板、翻译各要一部分，其余窗口不要）；新功能加了 plugin/services.ts 要登记在这里
├── windows/                 # 每个 Tauri 窗口一个目录，只负责组合与窗口级行为
│   ├── island/              # 主窗口：IslandApp（只做组装）、IslandShell、展开后的页面面板（IslandPages）、岛自己的接线 hook（useIslandTucking / Hover、窗口尺寸/拖拽/贴边、自动化）；外壳不 import 功能（plugin-kernel 除外，边界测试查）：功能的界面在 `features/<领域>/plugin/` 里注册插槽项，接线写进它的 runner，影响岛形状的往贡献表里交（规则见 `docs/architecture/plugins/v3-boundary.md`「岛的贡献表」）；slots/ 是外壳自己的插槽项和插槽句柄，builtins.ts 先载外壳样式再经 pluginFiles.ts 收各功能的插件文件；first-hints/ 是岛上的「第一次」提示
│   ├── side-dock/           # 屏幕左右侧边翼（C182，?window=side&edge=left|right，窗口 side-left / side-right）：SideDockWindow 组装，抽屉里的页面复用 island.page/v1（useSideDockPages.ts），快捷按钮是 side-dock.action/v1 插槽（sideDockActionSlot.ts，SideDockActions.tsx 渲染，插件登记图标和 run），把手拖动（useSideDockHandleDrag.ts），玻璃透出（useSideDockGlass.ts、sideDockGlassCapture.ts），岛这一侧按设置开关窗口在 useSideDocksSync.ts；api.ts 是 sync_side_dock、set_side_dock_geometry、set_side_dock_visible 等命令和 side-dock-* 事件；设置 fuyu-side-docks 的模型在 lib/settings/sideDocks.ts，设置页在 windows/settings/SideDocksSettingsPage.tsx 和 island-layout/SideDock*
│   ├── clipboard/           # 剪贴板独立窗口（ClipboardWindow，列表在 features/clipboard/ClipboardPopup.tsx，弹出、定位和粘贴在 src/desktop/tauri/src/clipboard_history/popup.rs）和空格预览窗口（ClipboardPreviewWindow，?window=clipboard-preview，不抢焦点，窗口在 clipboard_history/preview_window.rs）；ClipboardImageEditor 是图片条目的编辑
│   ├── screenshot/          # 截图的选区窗口（ScreenshotOverlay，?window=screenshot，每个显示器一个）：冻结画面、选区拖动（useSelection.ts）、选区层的键盘和指针（useOverlayKeys.ts、useOverlayPointer.ts）、工具栏和放大镜、标注、测量、长截图、二维码、问 AI；贴图窗口（PinWindow，?window=pin，窗口 pin-<n>）和贴图上的标注
│   ├── settings/            # 设置窗口；slots/ 是窗口这一侧的注册：categorySlot.ts（SettingsPageProps 和分类句柄）、categories.tsx（窗口自己的页面，并用 glob 收进各功能的 features/<领域>/plugin/settings.tsx）、layouts.tsx（将内置 classic 与 island 注册进 settings.layout/v1 自举，附 builtinLayoutContext.ts）、runners.ts（窗口自己的 settings.runner/v1 项）；layoutModel.ts / useActiveSettingsLayout.ts / useSettingsLayoutProps.ts / SettingsLayoutBoundary.tsx / SettingsLayoutGuardBanner.tsx 负责外部设置布局插件的 300ms 冷启动等待、独立崩溃降级与防自锁护栏；分类清单、句柄和快捷键页分节的类型在 features/plugin-kernel/（settingsCategories.ts、settingsSlots.ts），功能的设置页和注册写在功能里，不加进这里；sections/ 是设置页共用的分节组件（外观、行为、主题、预设、快捷键、数据与备份、系统权限）；island-layout/ 是「岛的布局」页（IslandLayoutPage，收起条的排布）、「面板」页（IslandPanelPage）、侧边翼设置的空间拖拽台和显示器预览（SideDock*），page-icon/ 是页面图标的选择器（图标、emoji、文字、图片）；SideDocksSettingsPage.tsx 是「侧边翼」页；island-first/ 是「以岛为中心」的可选设置布局（默认是经典侧栏，顶栏「布局」菜单可切换，选择记在 `fuyu-settings-layout`）：顶栏分岛、功能、AI Agent、通知、通用、插件、关于，岛页是可点的岛示意图，功能页是功能卡片，页面照用 categorySlot 的设置页；分组在 groups.ts，卡片上的常用开关在 quickSettings.ts，搜索在 search.ts；profile/ 是配置包的应用确认弹窗（ProfileApplyHost、ProfileApplyModal、useProfileOpen）和应用步骤（applyProfile.ts，E119.16）；PluginSchemaForm.tsx 按插件 `fuyu.config` 的 schema 画设置表单，plugin-schema/ 是它的各类控件（开关、下拉、多选、数字、文本、多行、密钥、文件和文件夹、列表、对象）和纯逻辑 schemaFields.ts（E119.21）
│   ├── onboarding/          # 新手引导（?window=onboarding）：透明遮罩压暗屏幕、照亮真岛，旁边的卡片分幕讲解（有哪几幕、各在什么情况下出现，看 `OnboardingWindow.tsx` 的 `ACTS` 和它下面的筛选）；新装第一次启动时由 island/useFirstRunGuide.ts 打开，设置 → 关于里能再打开；引导开着时岛放演示内容（island/useOnboardingDemo.ts）
│   ├── tray-menu/           # 托盘卡片（?window=tray-menu）：点托盘 / 菜单栏图标弹出的卡片，以及岛收起态的右键菜单（IslandMenuCard），几种布局、Agent / 媒体 / 会议块、功能按钮和卡片偏好（窗口的创建和定位在 src/desktop/tauri/src/tray_menu/）
│   ├── drag-grid/           # 拖岛时的中线辅助线（?window=drag-grid）：只画横竖两条线，状态由 Rust 经 api.ts 推来
│   ├── taskbar-lyrics/      # Win11 任务栏上的歌词条（?window=taskbar-lyrics）：收岛的音乐 runner 推来的数据（features/media/taskbar/），挂到任务栏、按任务栏状态显示或隐藏；按钮经事件转回岛执行
│   ├── desktop-widgets/     # 桌面组件多屏画布窗口（?window=desktop-widgets&monitor=<key>，C233 / E109）：同时承载 desktop.widget/v1 专槽与 island.widget/v1，支持多实例、16px 网格拖动与自由拉伸（useDesktopCardTransform.ts）、单卡外观/真壁纸液态玻璃/单图与文件夹轮播（DesktopWidgetBackdrop.tsx / DesktopWidgetAppearancePopover.tsx / useDesktopWallpapers.ts）、遮挡暂停与动态穿透
│   ├── plugin-try/          # 插件市场「试用」的试用窗口（?window=plugin-try&id=&theme=&title=）：系统标题栏，里面是 sandbox="allow-scripts" 的框架开协议的 try/<id>/ 路由，深浅色切换，只收来源是 null 的尺寸消息；api.ts 是设置窗口打开、关闭它的命令和关闭事件（E77.8.5）
│   ├── plugin-window/       # 第 3 版插件的独立窗口（?window=plugin-window，宿主代码的 ctx.windows，windows/v1）：overlay 带宿主受控护栏标题条（显示插件名与关闭按钮），渲染 plugin-window.view/v1 插槽
│   └── translation/         # 快捷翻译窗口
├── features/                # 业务领域，每个领域自包含
│   ├── builtins.json        # 内置插件清单：每个内置插件的 id、所在目录、宿主入口（host/index.mjs）、后台项和提供的服务；Rust 的 plugin_kernel/builtins.rs 用 include_str! 编进去，打包脚本也读它
│   ├── todos/               # 待办、每日笔记、归档、Markdown 导出
│   ├── calendar/            # 日历页、收起时的会前倒计时与加入按钮、设置里添加日历
│   ├── media/               # 媒体控制、波形；lyrics/ 为同步歌词（解析 LRC、跟随进度、设置项）
│   ├── system-levels/       # 音量、亮度变化时收起的小岛上显示的提示、Windows 隐藏原生 OSD 开关与配置（SystemLevelsSettings.tsx / systemLevelsConfig.ts）；Fuyu 面板的音量亮度组件（读当前值、拖动调音量与一键切换音频输出）
│   ├── system-widgets/      # Fuyu 面板的系统状态（CPU、内存）、电池、网速和快捷启动组件，几个组件共用一个 2 秒的轮询（statsStore.ts）
│   ├── daily-widgets/       # Fuyu 面板的「日常」组件：今日、番茄钟、打卡、专注统计、习惯、喝水、便签、倒数日、世界时钟、日出日落、年进度，数据在 fuyu-daily-widgets
│   ├── desktop-widgets/     # 桌面组件配置、多实例布局（layout.ts）、单卡外观/配置归一化（appearance.ts）、多屏回落/恢复（monitors.ts）、IPC 与受控背景媒体封装（api.ts）、主岛启动同步 runner（plugin/runners.tsx）与外观设置分节（plugin/settings.tsx），数据在 fuyu-desktop-widgets
│   ├── caps-lock/           # 大写锁定提示（内置插件 caps-lock，默认关）：按 Caps Lock 时收起的小岛上的提示、开着时收起条上的角标（点它关大写）、设置项；图标是自己画的「箭头加锁」
│   ├── device-events/       # 耳机与蓝牙音频连接断开、蓝牙电量低、插拔电源时收起的小岛上显示的提示、设置项；host/ 提供 system-context/v1、system-control/v1、pointer-monitor/v1、实验接口 selection/v1（selectionHost.mjs）和手机网关的授权关口 mobile-grants/v1（mobileGrantsHost.mjs）
│   ├── peripheral-battery/  # Fuyu 面板的外设电量组件和收起条上的外设电量小块（默认不放上去）：读 get_peripheral_batteries、听 peripheral-batteries，两处共用一份（batteryStore.ts）
│   ├── device-use/          # 摄像头、麦克风使用提示：折叠岛上的图标、设置项
│   ├── clipboard/           # 剪贴板历史、快捷键；links/api.ts 是链接收藏的 IPC
│   ├── search/              # 统一搜索（内置插件 search）：host/ 是 search.sources 接缝和 search/v1 服务（来源登记、超时、取消），岛上的搜索页在 SearchPanel.tsx，拼音匹配和排序在 match.ts；来源写在各自插件里（剪贴板、待办的 host/searchSource.mjs）
│   ├── ask/                 # 岛上快问（内置插件 ask，默认关）：host/ 是命令 open 和 ask/v1 服务，岛上的快问页在 AskPanel.tsx，拼对话和裁剪在 conversation.ts，问答走翻译插件的 ai/v1；语音提问用 voice_input_toggle 的 purpose "ask"；本地 / 云端标识在 components/ai-source/
│   ├── text-actions/        # 划词动作条（内置插件 text-actions，默认关）：host/ 是命令 open 和 text-actions/v1 服务（列出、执行 surfaces 含 selection 的剪贴板动作），岛上的「划词」页在 TextActionsPanel.tsx，动作和提示词在 actions.ts；选中文字由 Rust 的 plugin_kernel/keybindings.rs 先取好再随命令交来
│   ├── actions/             # 动作（内置插件 actions，E84.2；定时调度 C234）：schedule.ts 是 5 段式 Cron 解析、下次运行与错过补跑纯逻辑；host/ 是执行器、常驻定时调度器（scheduler.mjs，schedules.json）和 actions/v1（读写动作文件、逐步执行、注册剪贴板动作和快捷键命令、密钥、定时调度 CRUD 与试跑），mirror*.ts 是 fuyu-actions 备份同步镜像；island/ 是岛上的部分（接 run 事件问参数、密钥和确认后重跑，定时失败提醒，结果卡和出错横条，侧边翼按钮和面板「动作」组件，纯逻辑在 runModel.ts）；settings/ 是设置「动作」页、定时调度配置与编辑器（模板、步骤卡片、变量菜单、试运行、接下来 3 次运行预览，校验用 packages/plugin-market 的 checkAction，纯逻辑在 draft.ts、templates.ts）
│   ├── file-shelf/          # 文件中转：拖到岛上的文件（只存路径）、拖出、复制、打开、图片格式转换与 ZIP 打包（convert.ts）
│   ├── screenshot/          # 截图（C41）：选区的纯计算（selection.ts，物理像素和 CSS 像素的换算）、放大镜、api.ts（贴图和录屏的命令分在 pins/api.ts、recording/api.ts，由 api.ts 一并导出）
│   ├── center-pattern/      # 第 3 版内置插件 center-pattern（中心图案）：SVG 动画（眼睛跟随光标）、Codex Pets 宠物 sprite、宠物随 Agent 状态的 mood（经 agents/v1 读），配置在 plugins.yml，设置在 外观 的「中心图案」分组
│   ├── island-bridge/       # 不是插件：Rust 转给岛的请求（local-api-request）的桥，方法分发、待办经 todos/v1，本机接口弹的消息经 island-notices/v1（notice.ts，先查来源有没有被静音），开发版另有岛屿实验台的动作；runner 拥有者 builtin，本机接口和岛屿实验台共用，关掉本机接口不撤它
│   ├── local-api/           # 第 3 版内置插件 local-api（本机接口）：设置是侧栏「扩展」组里单独的一页（页名 generalApi；LocalApiPageView.tsx 组装顶部状态卡与禁用区，LocalApiSettings.tsx 接实况与 Rust 令牌复制；LocalApiAccess.tsx 是权限开关与开放能力卡片网格；LocalApiSenders.tsx 和 senders.ts 是弹过消息的来源和各自的静音开关；LocalApiExample.tsx 和 example.ts 是可复制的示例；关闭时由 windows/settings/slots/builtinModuleSwitches.tsx 渲染灰显禁用态且不调接口命令）。岛上接 Rust 转来的请求（local-api-request）的桥不在这里，在 island-bridge/
│   ├── plugin-kernel/       # 插件平台第 3 版的窗口一侧：向 Rust 要宿主的地址（api.ts）、手机「插件上手机」授权表的命令封装（mobile-surface/api.ts）、selection/v1 授权表的命令封装（selection/api.ts）、连宿主并按宿主登记的界面文件加载插件（runtime.ts，宿主默认启动，设 FUYU_PLUGINS_V3=0 关掉）；插槽：每个窗口一份注册表和各插槽的类型化句柄（slots.ts，名单和规则在 @fuyu/plugin-base/protocol 的 SLOTS）、渲染（SlotView.tsx）、订阅（useSlotEntries.ts），宿主关着时内置功能也经它们注册和渲染
│   ├── messages/            # 消息导航与预览；mail/、qq-notifications/、wechat/ 子目录；banner/ 为岛下方的新消息横幅（分组与计时）；arrivals/ 为新消息自动展开的面板（只列这次到达的消息）；settings/ 是设置页的两个标签（来源列表、提醒方式和它的演示）；island/ 是它们在岛上的接线：读 QQ、微信、邮箱和插件通知（useIslandNotices）、收起条预览、横幅（useIslandBanner）、到达面板（useIslandMessagePanel）、未读时的贴边保持
│   ├── app-notices/         # 其他应用的通知（内置插件 app-notices，默认关，仅 Windows）：设置是 消息 → 即时通讯 的「其他应用的通知」（AppNoticesSettings.tsx，勾选的应用存插件配置 apps，纯逻辑在 appNotices.ts），岛上经 island-notices/v1 弹横幅、点「打开」调 open_notice_app（plugin/runners.tsx）；不进消息页、不落盘
│   ├── agent-status/        # AI 代理状态；sounds/ 为 Agent 音效：内置音效播放、设置 → 声音页、导入音效包；push/ 为手机推送（Bark 或 cc-connect，排队到离开电脑再发，支持额度低/刷新与官网重置公告）；reset-feed/ 为 Codex / Antigravity / Claude 官网重置额度订阅设置、后台轮询、Agent 页动态条、个人窗口铃铛订阅与提前重置二次复核（windowSubs.ts、useWindowResetSubs.ts、WindowResetBellButton.tsx）以及个人重置卡临期与「暂缓烧卡」建议（creditAdvisor.ts）
│   ├── cc-connect/          # 第 3 版内置插件 cc-connect：设置是 AI Agent → 提醒 里的一节（CcConnectSettings.tsx 是程序路径和由岛启动，下面是找到的程序、找不到时下载、是否在运行、各项目聊过的会话）；CcConnectSetup.tsx 为新建机器人向导，FeishuSetup.tsx 为飞书扫码；plugin/services.ts 提供窗口服务 cc-connect/v1（定义在 lib/cc-connect/），手机推送经它发送和列目标
│   ├── claude-usage/        # 收起条上的 Agent 用量双环（内置插件 claude-usage）：Claude Code、Codex 的用量经 agents/v1 取，GLM、Kimi 的用量和 Key 是自己的命令（api.ts）；阈值配色与悬停卡片文案（usageRing.ts），配置在 plugins.yml（usageConfig.ts、useUsageConfig.ts），设置在 AI Agent 页的「用量环」分组；用量的共用类型和工具在 lib/agent-usage/
│   ├── session-ring/        # 收起条上的 Agent 会话环（内置插件 session-ring）：按状态分段计数与悬停卡片文案（ringCounts.ts），会话经 agents/v1 取（useRingSessions.ts），样式和会话数开关在 plugins.yml（ringConfig.ts、useRingConfig.ts），设置在 AI Agent 页的「会话环」分组
│   ├── ssh-tunnel/          # 第 3 版内置插件 ssh-tunnel：设置是 AI Agent → SSH 远程 里的一节（SshTunnelSettings.tsx 是本地代理选择、自定义端口与当前转发信息，SshTunnelHosts.tsx 是主机列表、服务器端口、占用确认、隧道状态与 export 行；useSshTunnelProxy.ts 轮询本地代理，tunnelPort.ts、tunnelConfig.ts 为纯校验）
│   ├── theme-market/        # 设置 → 主题市场：从 TixXin/fuyu-plugins 读取 themes.json，预览并应用或保存为预设
│   ├── ai-services/         # 第 3 版内置插件 ai-services：模型与密钥配置（AiServicesSettingsPage / AiServiceGroup / AiCustomProfilesRow / AiProviderTogglesRow / LocalModelDetect）、9 个 AI/密钥/模型命令（api.ts）、宿主侧 ai/v1 / translator/v1 与 translator.engines 接缝（host/index.mjs）、窗口侧服务注册（plugin/services.ts）与启动同步 runner（plugin/runners.tsx）
│   ├── translation/         # 快捷翻译：翻译窗口与热键命令（api.ts）、请求与自动翻译 hook、划词快捷翻译（经 translator/v1）、岛内翻译页与翻译设置页
│   ├── timer/               # 第 3 版内置插件 timer：计时器页、秒表、收起条的小块、到点提醒和休息提醒；host/ 是宿主部分（服务 timers/v1），plugin/services.ts 提供窗口服务 reminders/v1（岛上的提醒）；快捷键由 Rust 的 timer/ 注册
│   ├── voice-input/         # 第 3 版内置插件 voice-input：收起条上的录音和识别结果（存待办、追加笔记、复制）、设置页（下载语音模型、快捷键）
│   ├── sync/                # 跨设备同步的设置：后端（文件夹、WebDAV）、局域网直连（SyncLanSection.tsx、useSyncLan.ts）、同步哪些类别、端到端加密、设备列表和状态；页面入口是 windows/settings/SyncSettingsPage.tsx
│   └── updater/             # 自动更新（检查、下载、渠道、下载源、版本回退 rollback.ts / VersionRollbackRow.tsx / VersionRollbackCard.tsx、更新说明和版本历史 VersionHistory.tsx、新版本介绍 WhatsNew.tsx）；也是插件市场的宿主（必备插件 updater，提供 market/v1）：host/market*.mjs 是市场的索引、安装、更新、试用（marketTry.mjs）、动作（marketActions.mjs）、套装等；pluginRosterSync.ts 把已装插件名单和本机对账；community/ 是设置 → 关于里的社区群列表（读仓库 docs/assets/community/）
├── components/              # 与领域无关的通用 UI（audio-outputs/ 音乐页与音量亮度组件共用的音频输出设备切换浮层与动态设备类型图标；controls/ 开关、数字输入、下拉等控件，插件页和岛上还在用；settings/ 设置窗口的分组列表：组、行、开关行、滑块行、数字行、颜色、输入框、分段选择、下拉、文字链接，设置页都用它；list/ 岛上列表通用样式、视图切换胶囊（ViewPill）、行操作与分组菜单（RowMenu）、多维显示弹层（DisplayPopover）与相对时间；markdown/ 把外部 Markdown 渲染成元素，不插入 HTML；island-preview/ 是设置和主题市场共用的岛预览；window-crash/ 是每个窗口根上的错误边界和兜底界面；jellyfish/ 是浮屿水母的 SVG 和各状态动作，收起条的水母状态灯和中心图案的「水母」共用；`JellyfishMark` 按设置里的画风分流到矢量或像素，pixel/ 是像素画风的格子数据、逐帧姿态、合成、尺寸吸附和共用时钟；island-widget/ 是 Fuyu 面板组件的外框（WidgetFrame）、打开按钮、闪烁提示、页面图标表和面板醒着的状态（panelAwake.ts），各功能的面板组件都用它；page-icons/ 是自定义页面图标（CustomPageIcon，lucide 图标目录和中文搜索词）；notice/ 是岛上提示卡片的共用样式（IslandNotice.css）；ai-source/ 是 AI 回答的本地 / 云端标识；MiniRing 是收起条上的小圆环（用量环、会话环共用），IslandHoverCard 是收起条小块的悬停卡片）
├── lib/                     # 有副作用的通用基础设施，例如 localStorage 安全读写；audio-outputs/ 是系统音频输出列表、切换命令、事件监听与纯排序归一化逻辑；settings/ 是岛屿设置（fuyu-settings）的模型：范围在 settingsLimits.ts、首次启动值在 settingsDefaults.ts、读取按领域在 normalizeLayoutSettings.ts、normalizeBehaviorSettings.ts，日历、歌词、Agent 会话列表和提醒的设置字段与默认值在 calendarSettings.ts、lyricsSettings.ts、agentSettings.ts，待办项目列表在 lib/todo-projects/，新设置加在这几个文件里，settings.ts 只做入口；theme/ 是主题、强调色、玻璃配色和动效（含 useReducedMotion）；shortcut/ 是快捷键的通用工具和录制（剪贴板专用的在 features/clipboard/shortcut.ts）；settings-backup/ 是设置文件、导出和恢复（只含 BACKUP_KEYS 列出的设置 key，并经 registerBackupSwitches 桥接内置插件开关）、升级前的备份；plugin-roster/ 是已装市场插件的名单（fuyu-market-plugins，进备份和同步）和它与本机状态的对账；system-permissions/ 是系统权限的查询（含 Mac 钥匙串授权状态 useKeychainAccess.ts，条目说明与名称在 keychainLabels.ts）；crash-report/ 是窗口出错时的上报（写数据目录的 frontend-errors.log）和「先重载一次还是显示兜底界面」的判断；agent-usage/ 是 Agent 用量的共用类型和工具；agent-sessions/ 是从会话目录认项目名（认 lane 和 worktree 目录）；cc-connect/ 是窗口服务 cc-connect/v1 的定义和代理、会话的显示名；display-rate/ 是 Mac 上让页面跟屏幕刷新率的命令（set_webview_follow_display_rate）；island-cursor/ 是岛跟踪光标的引用计数（set_island_cursor_tracking、island-cursor-moved）；island-back/ 是展开岛二级视图返回上级的注册栈与 hook（backStack.ts、useIslandBack.ts）；island-overlay/ 是展开岛与侧边翼收起时通知菜单和弹出选项框同步关闭的事件与 hook（dismissOverlays.ts）；island-expand/、island-layer/ 是展开岛、切岛上下层的快捷键命令、事件和冲突提示；island-notices/ 是 island-notices/v1 服务的定义；plugin-notice-mutes/ 是按来源静音插件提醒（存储和 hook）；now-playing/ 是当前曲目的封面和来源应用（音乐那边发布、消息横幅等处读的小 store）；onboarding-bundle/ 是主窗口交给新手引导的推荐插件套装（fuyu-onboarding-bundle）；profile/ 是 `.fuyu-profile` 配置包的命令封装（api.ts）和应用计划纯逻辑（plan.ts，E119.16）；pinyin/ 是按需加载的拼音（全拼和首字母，搜索匹配用）；refresh-scheduler/ 是省电模式与统一刷新调度器（policy.ts、scheduler.ts、usePowerMode.ts、api.ts，按岛状态与省电档位调节后台刷新，跟随系统低电量模式不改用户设置）；sound/ 是用 Web Audio 播放音效（playSound.ts）；taskbar/ 是读 Win11 任务栏布局和挂上、取下的命令；translation-handoff/ 是岛上快捷翻译的结果交给翻译窗口的暂存（fuyu-translation-handoff）；image-translate/ 是原位翻译覆盖层的纯 Canvas 绘制与折行计算（drawCover.ts，截图和剪贴板预览共用）；ai-services/ 是服务商/模型设置存储（fuyu-translation-settings）、自定义端点多配置与单家启停纯逻辑（profiles.ts）、服务商校验与窗口引擎表及纯 useTranslationSettings hook
├── utils/                   # 无副作用的纯函数（文本测量、颜色、日期、数值）
├── i18n/                    # 类型化多语言字典与 Provider；sections/ 按分区放文案（settings/ 再按设置页分），types.ts 与 locales/ 只做汇总
├── styles/                  # 全局 CSS：变量、基础样式、字体
└── assets/                  # 品牌图标、字体及其许可证
```
