---
status: proposed
last_reviewed: 2026-12-26
---

# 浮屿设置菜单

> 这是动工前的设计稿。设置窗口已经做好并随 Fuyu Next 发布，代码在 `src/fuyu/app/shell/settings/src/fresh/`，页面和入口以代码为准，东西在哪看[旧设置窗移除](settings-old-window-removal.md)。

[打开离线原型](../../design/settings-next/index.html) · [旧版批注与硬要求](../../investigations/settings/settings-paico-brief.md) · [旧版行为](shell.md) · [外壳分工](shell-framework.md)

先把设置窗口、插件表单和开发工具做通。下文的页面和交互是提案。标了文件和行号的才是本次读到的实现。原型用示例状态，只改内存，不安装、不联网、不读取电脑配置。刷新还原。产品冷启动进首页，原型先展示外观，方便直接看岛。

原型可按这几条路径走。它只演示界面。窗口按钮、系统颜色、市场、代理和目录选择用模拟状态。自绘区只列入口，不运行插件。示例开关、候选、运行状态和已装名单不代表出厂配置。完整行为以各表为准。

1. 外观调圆角、字号和透明度，切换展开与收起。去收起的岛，把时钟拖到左边。
2. 搜「提醒」，直接改一个开关。进首页的「我改过的」恢复。在展开与收起里改一个页面，再选跟随全局。
3. 已装插件从 60 个起步。去市场筛 Node 插件，模拟安装看板，启用后去谁当家选它。停用后回首页看待处理提示。
4. 顶栏切换中英文、深浅色和系统。通用里的开发者可以把原型限宽到 680，第二次点恢复。真实窗口还需验 480×400。

## 入口只留七个

第一层是固定入口，第二层是页面。点入口立即到默认页，同时在该入口下露出同级页。页面里面只有组、行和原地展开的编辑器。没有面包屑、页内标签、第三层目录。窄窗点图标打开同一份页单，选中后收回。插件列表本身就是选页器，详情和列表并排，窄窗返回列表时保留筛选、焦点和滚动位置。

| 入口 | 默认页 | 其余同级页 |
|---|---|---|
| 首页 | 概览 | 我改过的 |
| 岛与外观 | 外观 | 收起的岛、展开面板、展开与收起、动画、贴边隐藏、全屏与软件、侧边翼、桌面组件 |
| 已装插件 | 上次看的插件，首次选首行 | 每个已装插件一页。没有安装时只给去市场的入口 |
| 谁当家 | 默认处理者 | 无 |
| 快捷键 | 快捷键 | 无 |
| 插件市场 | 发现与更新 | 无。详情在行内打开 |
| 通用 | 启动与语言 | 提醒、托盘或菜单栏、网络、系统权限、关于与更新、故障排查、开发者 |

首页只放当下的岛、最近变更、待处理问题。功能开关集中在已装列表，首页只给开着的数量和跳转。AI、待办等跟插件走，没安装时不占入口。提醒按来源汇集。给「谁当家」和市场独立入口，避免把选择处理者藏进某一个候选插件。开发者、关于留在通用。顶部始终只有一个搜索框。

按 [旧稿](../../investigations/settings/settings-paico-brief.md) 第 1–11 点验收，依次看两层导航、常用优先、首行高度、控件距离、常驻预览、单层表面、选项规则、唯一编辑位置、数据与设置分开、说明直写、字号递减。沿用 [设置规范](../../design/settings.md) 的岛上定位、最近五项和系统窗口行为。按新简报取消[说明气泡](../../design/settings-row-hints.md)里的密集信息图标。旧 [布局插槽](../plugins/settings-layout.md) 允许换整个外壳，新版按 shell-framework.md:379–384 只留一套。旧排法退回默认，兼容打开目标，不让插件替换导航、搜索或故障入口。

## 每页放什么

以下 S 指 `src/fuyu/app/shell/settings/src/`，C 指 `src/fuyu/app/shell/core/src/`，K 指 `src/fuyu/app/kit/src/`，A 指 `src/fuyu/sdk/api/src/`。行号按本次克隆。原页表在 S/pages.rs:26–205，分派在 248–355。保留旧页 id 作路由别名，跨页移动的行按键定位。每行代表一个组。括号里的「补」指只找到模型、没在对应表单找到可改的行，或全新提案。「记」只记状态，不加设置。字段写相对路径，同一前缀下省略重复部分。

### 首页、岛与外观

岛的存储和默认值见 C/settings.rs:41–154，清理见 165–237。外观见 C/settings/look.rs:6–32、55–95。保留原始精度和空值，百分比只用来显示。所有带预览的页同屏只画一座岛。

| 页（组数） | 组 | 行和键 | 依据 |
|---|---|---|---|
| 概览 overview（3） | 当前状态 | 岛预览，开着的插件数，点击直达原页 | S/window/overview.rs:50–82 |
| 概览 | 需要处理 | 故障插件数、修复入口，仅异常时出现 | 同上 |
| 概览 | 最近改过 | 补最近 5 个不同键，只记键和时间，批量改 4 项以上不刷榜。链接全部差异 | docs/design/settings.md:39–41 |
| 我改过的 changed（1） | 按来源列差异 | 当前值、默认值、定位、单条恢复，补批量预览和确认 | S/pages.rs:335–355 |
| 外观 look（4） | 配色 | 深浅 shade，强调色来源 accent_from_system 和自选 accent 合成一行，岛底色 base、字色 ink | S/look.rs:121–180 |
| 外观 | 字体与形状 | 字体 face / font 共用选择器，保留 custom_font（补导入），字号 font_scale，面板圆角 corner_radius 从 panel 移来，默认 24，0–60 px | S/look.rs:183–203、282–300，S/island/panel.rs:62–72 |
| 外观 | 透明与闲置 | 底色 opacity、整体 island_opacity、闲置变淡 idle_dim、等待 idle_dim_seconds、淡到 idle_dim_opacity | S/look.rs:205–260 |
| 收起的岛 bar（4） | 位置和大小 | 显示器 screen、宽度模式 bar_mode、对应微调 bar_width_extra / 固定 bar_fixed_width / 长条占比 bar_strip_percent、厚度 bar_height | S/island/bar.rs:77–142、176–193 |
| 收起的岛 | 排列 | bar_items 按 id 选自动、左、中、右、收入 +N 或隐藏，写 zone / in_more / hidden。只在岛上拖排，提供键盘移动。溢出收纳 shows_more | 同文件:28–47、201–263，C/bar/items.rs:39–45 |
| 收起的岛 | 文字 | 摘要 shows_text、名字 shows_name、文字对齐 text_align | S/island/bar.rs:48–75 |
| 收起的岛 | 手势 | gestures 下 double_click、middle_click、wheel_up、wheel_down，未设合成一行 | 同文件:143–175 |
| 展开面板 panel（3） | 页面 | layout.order / hidden 共用 layout.pages，排序、显隐，至少留一页。补 names、icons 原地改名换图标 | S/island/panel.rs:80–153，C/pages/layout.rs:32–38 |
| 展开面板 | 尺寸 | panel.width、panel.height、same_size_everywhere，记 page_sizes 每页宽高。统一大小不删除各页记录 | S/island/panel.rs:27–61，C/settings.rs:72–75 |
| 展开面板 | 切页 | 补 hover_switch、hover_switch_delay_ms、wheel_switch、wheel_modifier。箭头等去快捷键 | C/settings.rs:89–99 |
| 展开与收起 opening（4） | 展开 | trigger、open_delay_ms、opens_for_files、start、选「指定」才有 fixed_page | S/island/opening.rs:30–90、127–154 |
| 展开与收起 | 悬停预览 | 仅预览模式。peek.layout、rotates、follows_item、empty，peek_auto_expand_ms。补卡片 order / hidden | S/island/peek.rs:12–115，C/bar/peek.rs:36–43 |
| 展开与收起 | 收起 | collapse、close_delay_ms、collapse_by_page 按 page key 覆盖 | S/island/opening.rs:92–124、156–202 |
| 展开与收起 | 触控板（Mac） | hover_haptic、hover_haptic_strength | S/mac.rs:116–142 |
| 动画 motion（2） | 开合 | motion.reduced、preset、bounce、speed。只有弹开有回弹，无动画不调速，减少动画优先 | S/island/motion.rs:6–60 |
| 动画 | 切换桌面（Mac） | space_sweep、space_number | S/mac.rs:81–109 |
| 贴边隐藏 tuck（3） | 时机 | scenes.when 是组合行，写 when_idle / tucks_in，记 kept。场景含全屏、最大化、浏览器、指定软件。tuck.idle_seconds、waits | S/island/tuck.rs:23–72、164–210，C/open/scenes.rs:35–57 |
| 贴边隐藏 | 露边 | tuck.style、lip_height、narrow（lip_width 是否大于零）、lip_width。隐身时不占行 | S/island/tuck.rs:75–109、213–262 |
| 贴边隐藏 | 唤醒 | tuck.touched、touch_delay_ms、shows_messages、retracts、retract_delay_ms | 同文件:110–158，C/settings/tuck.rs:26–53 |
| 全屏与软件 yielding（2） | 全屏 | scenes.quiet_in_fullscreen、never_fullscreen 排除名单 | S/island/apps.rs:16–42、58–97 |
| 全屏与软件 | 软件规则 | scenes.apps 按进程增删，名称、action（贴边、勿扰或两者）、only_when_filled（仅铺满）；不重复场景开关 | 同文件:100–188，C/open/apps.rs:28–39 |
| 侧边翼 wings（5） | 两侧 | left.on、right.on、hides_in_fullscreen。各侧记 along、pinned、last_page | S/wings.rs:44–69，C/wing/settings.rs:78–118 |
| 侧边翼 | 打开和收起 | opens、hover_delay_ms、leave_delay_ms、strip、reveals、takes_files | S/wings.rs:70–130 |
| 侧边翼 | 抽屉 | drawer_width、drawer_height、radius、header、strip_look、density、gap | 同文件:131–197 |
| 侧边翼 | 把手 | handle_width、handle_height、handle_opacity、handle_dot | 同文件:198–235 |
| 侧边翼 | 页面去处 | wing_page/ 按页写 layout.docks，岛、左或右。两边都关时收起 | 同文件:237–330，S/pages.rs:255–268 |
| 桌面组件 desktop（2） | 桌面 | 显示 on、锁定 locked | S/desktop.rs:33–81 |
| 桌面组件 | 组件 | 按来源添加移除，留旧卡提示。记 cards.items 的 id、plugin、widget、home（id、key）、frame 的 left/top/width/height 和计数 made；内容设置归组件 | 同文件:14–31、82–149，C/desktop/cards.rs:9–26、frame.rs:9–14、ground.rs:8–13 |

### 插件、谁当家、快捷键和市场

| 页（组数） | 组 | 行和动作 | 依据 |
|---|---|---|---|
| 已装插件 plugins（2） | 名单 | 开关、标题、类型、运行状态，补按类型、开关和异常筛选 | S/source.rs:46–85，S/window/plugins.rs:106–164 |
| 已装插件 | 详情 | 版本、说明、流水，卸载保留数据或连数据删除。旧 plugin-settings 与详情合页，插入附表中的组 | S/words.rs:58–98，S/pages.rs:324–334 |
| 谁当家（4） | 同一件事 | 补按能力列当前处理者、候选、顺序、缺项、换回 | src/fuyu/app/kernel/src/kernel.rs:478–496、roster.rs:181–216 |
| 谁当家 | 审批接收 | hooks: 按 Agent 选接收者，有竞争才显示 | S/deputy.rs:73–95 |
| 谁当家 | 代答 | deputy 可选无人，deputy-off 一键停用或确认来源变化。启用前确认，和接收分开 | 同文件:40–71，S/store.rs:56–85 |
| 谁当家 | 配对设备 | phone-allows: 按设备控制能否点允许，显示指纹、配对时间，同名区分 | S/phones.rs:8–51 |
| 快捷键 shortcuts（3） | 全局 | fuyu 的 open-island、island-layer，默认均未设 | S/island_keys.rs:3–5、35–64 |
| 快捷键 | 岛内 keys | 翻页箭头 arrows、方向键 arrow_keys、悬停接管键盘 hover_takes_keyboard、滑动 swipe、数字修饰键 digits、next、previous | S/island/keys.rs:7–69，C/pages/shortcut.rs:3–5 |
| 快捷键 | 插件命令 | command/ 按插件和命令 id 录入、清除、恢复，显示占用者或系统拒绝。清单 hotkey 若绑定同一命令只给定位 | S/commands.rs:11–96，S/desk.rs:216–255 |
| 插件市场 market（3） | 更新偏好 | by_itself 自动更新市场版、立即检查、上次检查 | S/shop.rs:59–79，S/words.rs:141–149 |
| 插件市场 | 目录 | 名称、类型、作者、官方标记、版本、大小、安装或更新、进度和失败重试 | S/shop.rs:6–57，S/window/shop.rs:1–278 |
| 插件市场 | 行内详情 | 说明、版本说明、该插件 beta，仓库或签名变化另行确认，撤下、过旧或不可信显示原因 | S/words.rs:150–165，S/shop.rs:13–57 |

**60 个插件也不加左栏入口。** 名单宽 224，按本地化名称排序，重名显示作者和 id，键盘上下移动，回车选中。用虚拟列表，前后各多画 6 行。关掉的留在原位，标停用。S/store.rs:32–51 过滤了 Off，需改成从安装清单读静态项，插件没运行也能改。动态选项只读上次值，自绘区给启动入口。首次空名单不预装任何插件。流水是记录，不设插件权限页。

**换谁处理。** 安装后只提示可替换。按事情分组，使用内核的 family 和 holders 顺序。候选列出 Rust 插件或 Node 插件、是否已启用、少哪些功能、数据去向。先看差异再确认。整份搬数据另问，失败仍用原来的。只替换该项，不关整个插件。无数据且去向不变的按契约回退，其余停下让用户选。同步也跟着当家者，不支持就暂停并说明。依据见 [三种改法](../plugins/v4-rust-plugins.md#三种改法) 第 254–266、398–400 行。S/source.rs:144–177 只找到代答、接收等专用入口，通用选择需接内核。

**两种插件同等展示。** 清单和市场目录的 `runtime` 只认 `rust`、`node`，缺省为 rust。未知值或包和目录不符时拦下并说明，不能猜。类型与作者、来源分列，筛选和搜索都能选类型。A/manifest.rs:114–150、S/source.rs:46–57、S/shop.rs:38–57 尚未见显式类型字段。按暂定方案，第一次装 Node 插件先展示官方运行环境的版本、大小和共用说明，下载、校验哈希、安装分步显示。可取消，失败能重试，不改已有版本。安装包不带 Node，各插件共用一份运行环境，每个运行中的 Node 插件独立进程。没装或全停时不留进程。崩溃只在这行显示重启和日志，主程序与 Rust 插件继续用。旧 v3 的业务和设置要适配，不能把旧 React 布局直接塞进 GPUI。

### 通用

| 页（组数） | 组 | 行和动作 | 依据 |
|---|---|---|---|
| 启动与语言 general（2） | 启动 | at-login 开机自启，区分系统拦截和另一份副本。补岛总开关，关前说清找回入口 | S/startup.rs:9–49，S/words.rs:103–109 |
| 启动与语言 | 语言 | language 跟系统、中文、英文，标出需重开的插件 | S/language.rs:10–45，C/settings/language.rs:5–10 |
| 提醒（2，补） | 暂停 | 不暂停、1 小时、到早上、一直。到期自动恢复，不改各来源值 | shell-framework.md:308–317 |
| 提醒 | 来源 | 动态列出能提醒的插件及实际支持的岛上、声音、手机渠道。展开读同一条声明，只给定位到所属插件的链接。不复制开关，不留空格子 | 同上 |
| 托盘 tray（2） | 图标 | visible、style 入口型/状态型/精简型。隐藏前告诉用户再次启动可找回。Mac 叫菜单栏 | S/tray.rs:14–103 |
| 托盘 | 插件卡片 | cards 按开启顺序，最多 4 张，满时提示先关一张 | 同文件:108–179，C/tray/settings.rs:20–24 |
| 网络 network（2） | 连接 | mode 跟系统、手动、直连 | S/proxy.rs:25–54、300–317 |
| 网络 | 手动代理 | scheme、host、port、username、bypass、单独的 password、保存并启用 | 同文件:248–297、318–362，S/window/proxy.rs:20–67 |
| 系统权限 permissions（1） | Mac 状态和系统入口 | 辅助功能、屏幕录制、自动化、从其他 App 粘贴、通知、钥匙串、文件与文件夹。只显示系统给的状态和操作 | S/permissions.rs:45–149 |
| 关于与更新 updates（2） | 当前版本 | 版本、上次失败或回退、通道 update-channel 正式/测试 | S/updates.rs:70–157 |
| 关于与更新 | 更新 | update-check 检查、下载进度、安装并重开或便携版手动下载。补版本历史、帮助链接 | 同上 |
| 故障排查 trouble（3） | 安全模式 | 当前模式、原因、正常或安全重开。区分只开已装官方插件和全停 | S/trouble.rs:6–38，S/words.rs:110–120 |
| 故障排查 | 找问题插件 | 开始、问题还在/没了、停止、再找、去看结果 | S/words.rs:121–132，S/window/trouble.rs:1–346 |
| 故障排查 | 诊断 | 可选附流水、脱敏预览、复制 | S/words.rs:133–139 |
| 开发者（3，补） | 本地开发 | 选开发目录、辨认 runtime、检查清单、临时加载、重载、停止。退出结束临时加载 | 新提案 |
| 开发者 | 检查界面 | 选择测试插件，模拟语言、系统、窄宽、停用、空数据，列出冲突键和缺翻译，定位到声明 | 新提案 |
| 开发者 | 运行状态 | Rust 实例、共用 Node 版本、各自进程状态、最近错误、重启单个插件，跳到脱敏诊断 | 新提案 |

窗口位置、宽高、最大化只记一次，不进表单（S/place.rs:3–17、46–73，S/desk.rs:28–36）。默认提议 1120×760，验收 760×600、680×420，也保留代码允许的 480×400，当前默认 980×720。找不到原屏时重定位，标题至少露 120×24。未指定目标时开概览，带目标时复用窗口、还原、置前。S/window/mod.rs:54–59 的 Target 只有概览、页、插件三种，补带行键的目标。旧请求 10 秒内消费一次，按 section / plugin / tab / key 翻译到新位置，保留 open_settings。关掉的插件定位到停用行，卸载的给市场入口。不可用的系统项不跨平台跳转。兼容要求见 shell.md 第 0、6 节，窗口打开代码在 S/window/open.rs:17–85。

## 改一次，所有入口看到同一份值

- **搜索**用 Ctrl/⌘+F 或 K。S/window/hits.rs:19、100–175 已搜双语和市场，最多 80 条。补拼音首字母、旧别名、命令组合键、插件 id、类型、说明和选项。空格分词取交集，标题精确命中优先，再按页面分组。搜「提醒」时普通开关可直接改，用原行的写入口；其他显示现值，点后打开折叠、滚到行、聚焦高亮。条件不满足时列出前置项并定位它，不偷偷改值。无结果给清空和换词。返回恢复查询和滚动，不索引用户输入、路径值和密钥。
- **收起冗余**。每页先给 5–8 个常用项，不足不凑数。余下写「更多选项 · 12 项，改过 2 项」。按页覆盖只列例外，另有「其余 10 页跟随全局」可展开。跟随就是删掉该页覆盖，显式选了与全局相同的值仍算例外（S/island/opening.rs:156–202）。条件暂时隐藏保留值，整组为空连标题一起去掉。
- **写入**。开关、选择立即生效，拖动逐帧预览，松手合成一次写入。文本停 300 ms 或失焦后校验，输入法组词中不提交。写入沿用 S/window/writes.rs:14–57 的串行队列，失败只回退对应版本，保留草稿，行内重试。断网只影响联网操作。手动代理沿用成组校验和「保存并启用」，密码独立保存。重启项先存再标「重开插件生效」。危险动作先列影响、再确认，取消不改。
- **默认与同步**。改过的标题旁显示小点，悬停或键盘聚焦出现恢复箭头和默认值。单条恢复用原类型，插件传 None 删除覆盖。批量先列范围，排除项目、业务数据、凭据、配对和当家选择。迁入缺字段的旧配置先按 shell.md 第 0 节还原，再按新版默认比对。读坏不回写空表，远端重置不被旧窗口覆盖，正在拖动的值等松手后处理冲突。
- **标记**。按 v4-rust-plugins.md:480–481，插件 sync 缺省 yes，local 标「仅本机」，ask 标「可选同步」并跳到同步设置。yes 表示允许同步，只有同步服务确认后才显示「已同步」。主程序按实际字段策略显示，未查到的标「同步状态未知」。换系统隐藏不适用的项、搜索结果和空页，缺依赖则保留灰行说明。Mac 触感和桌面切换原挂载见 S/mac.rs:145–154。无市场源、无登录能力等按 S/pages.rs:247–251、S/startup.rs:23–49 判断。
- **键盘**。Tab 顺序为入口、搜索、正文、预览。方向键切选项，空格切开关，回车确认，Esc 先结束录制或弹层，再清搜索，再关窗口。录制显示作用域、原占用者和系统拒绝原因，候选替换需确认。处理 Mac Option、Windows Alt+Space，输入法选字时不抢键。Mac 保留 ⌘W/M。窗口控制用系统习惯，不盖拖动区。

## 插件能声明到哪一步

A/manifest.rs:68–110 定义 17 种 kind。S/spec.rs:12–37、51–199 决定能否显示和回写。K/form/spec.rs:7–53 是宿主控件，宿主能画不等于清单能写。以下两种运行时共用同一个规范化结果，旧 Node 清单由适配层转换。兼容不了的块标明原因和作者可改的字段，不能假装能用。

| 现有声明 | 当前表现 | 第三方的卡点与拟加字段 |
|---|---|---|
| toggle、number、slider | 开关、数字、有上下限才画滑块，step 默认 1 | 需要单位和提示。加 unit、placeholder（双语），非有限数和越界由宿主拒绝 |
| choice、select、multi | 固定 options，单选、多选、下拉，保留原 value 类型 | 项目列表会变。加 options_from 指向查询、depends_on 列依赖键、searchable 开筛选、options[].preview 指向包内缩略图。查询失败保留旧选项，不能选第一项覆盖 |
| text、multiline、color | 单行、固定四行、颜色 | 加 lines、max_length、validate、allow_auto，自动色用空值，不写死主题色 |
| time、weekday、date、hotkey | 时间、星期多选、日期、录键 | 加 timezone、command、scope。命令快捷键复用冲突检查，避免同时写两份 |
| list | 字符串列表，默认上限 100，Many 写回字符串数组 | 无法编辑多列规则。加 item_fields、id_key、sortable、unique_by、min_items。对象列表用新值类型，按稳定 id 排序，不能经 many 转成字符串 |
| password | 只画 Later 状态，没接插件密钥编辑 | 加 secret_id，固定 local，无默认明文。复用 Secret，只回已设置与否，替换、清除走专用接口，不进普通值、日志、搜索或预览 |
| file、folder | 系统单选，可拖入首项（S/window/mod.rs:542–568，K/form/picks.rs:148–168） | 加 extensions、multiple、must_exist、mode=open/save。多选回数组，取消不写，路径默认本机，原单选仍为字符串 |
| title、help、systems、hidden、show_if | 同插件按 key 匹配 is，省略即 true，多条件全满足，数组任一值命中。父项隐藏则子项隐藏 | 加 disabled_if、disabled_reason 和 show_any（多组或，组内且）。沿用 A/show_if.rs:8–92，缺键和环在打包时报错，运行时坏条件退回可见并标错 |
| page、section、since、restart、sync | 可保存在 extra；S/spec.rs:51–84 只拼每插件一节，没查到这些字段的完整展示 | 加 settings_groups 数组，每组 id、title、order、collapsed。section 引用 id，旧 page 折成组名，绝不插左栏。加 primary、keywords；restart 区分 none/plugin/app |
| 按钮、说明卡、状态 | 宿主有 Button、Status，SettingKind 无对应枚举 | 加 settings_blocks，kind 为 action / note / status。共用 id、section、order、title、help、tone、show_if。动作带 command、confirm、busy_text、result_from，执行中禁重复，结果可重试。说明卡不存值 |
| 实时预览、自己画一块 | 已有 settings.page/v2 接入点，没查到设置窗到该界面的挂载通路 | settings_blocks 增 preview / view，给 view_id、watch、height、fallback。view_id 复用本插件 settings.page/v2 的 id，不新开接入点。预览只读草稿，点热点发 focus_key。自绘用 SDK 界面树，只改自己的声明键，不能接管导航。超时、停用或崩溃改画 fallback 和重试，普通表单继续可用 |

例子是**拟议**清单片段。静态组不等插件启动。动态选项、对象列表、动作和自绘区要接扩展协议。两个运行时同样校验。新字段按宿主能力声明最低版本，旧版不能把对象误写成字符串。未知组回到「其他」，重复键、坏引用、非法范围、凭据进入 watch、缺另一种语言由开发工具定位。原有检查见 src/fuyu/sdk/cli/src/manifest.rs:43–104。

```toml
points = [
  { kind = "settings.page/v2", id = "sample", title = { zh = "预览", en = "Preview" } }
]
settings_groups = [
  { id = "rules", title = { zh = "规则", en = "Rules" }, order = 1 }
]
settings = [
  { key = "active", kind = "toggle", title = { zh = "启用规则", en = "Enable rules" }, default = false, section = "rules", primary = true },
  { key = "items", kind = "list", title = { zh = "匹配顺序", en = "Match order" }, default = [], section = "rules", show_if = { key = "active" }, sortable = true, id_key = "id", item_fields = [
    { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
    { key = "pattern", kind = "text", title = { zh = "包含文字", en = "Contains" } }
  ] }
]
settings_blocks = [
  { id = "sample", section = "rules", kind = "preview", view_id = "sample", watch = ["items"], height = 128, fallback = { zh = "启动插件看预览", en = "Start the plugin to preview" } }
]
```

## 实现尺寸

用逻辑像素。复用 K/theme/palette.rs:6–55、76–118、scale.rs:13–79 和 motion.rs:32–55。只用主题名字。底板 base，侧栏 surface，分组靠留白和 line，不套卡。输入区 sunken，菜单 popup，正文 text，说明 dim，次要计数 faint。选中 accent 配 on_accent，选区 selection。进度 good、待处理 warn、错误 danger、已完成 faint，同时写状态文字。说明对比至少 4.5:1，焦点至少 3:1，用户换色后仍按 legible 校正。

| 部位 | 数值与行为 |
|---|---|
| 布局 | 侧栏宽 212，外距 8，圆角 12。顶栏高 52，搜索高 32、最大宽 360。Windows 右上按钮各 46×32，Mac 左上留 80×40。正文边距 24，表单上限 720，标题列 42% 且最多 280，列距 16。窄行控件移到下一行，英文换行不裁字 |
| 字体与留白 | 系统字体。页标题 22/28、600，组标题 16/22、600，行标题 14/20、500，说明 13/19、400，辅助 12/17。字号跟 font_scale。组距 24，标题下 8，行高至少 48，上下 10，说明距标题 4。单行组省标题。图标 16，描边 1.6 |
| 预览 | 宽窗右轨宽 280–360，和表单隔 24，外观页滚动只动表单。宽度不足 960 改为顶部独占 76 高，先分配空间再滚动，禁止覆盖。宽度不超过 760 收成 52 图标栏，插件分栏转单栏。窄窗首行上沿按 52 + 76 + 40 + 28 = 196 以内排。点字、边角分别定位字体、圆角，点桌面定位显示器 |
| 开关、单选、多选 | 开关 36×20，圆点 16，命中高 32。2–4 个短词用高 32 的分段，内距 4，长词或 5 项起改下拉。多选用 16 方框或可换行选项。仅材质等必须看图的用至少 112×68 缩略图，选中描边 2 加勾 |
| 数字、颜色 | 滑轨 4 高，滑块 14，旁边 72×32 数字框和单位。纯数字用 96×32 步进框。颜色块 24，加色值与恢复自动。只改色不让标签跟着变到看不清 |
| 文本和日期 | 输入高 32，圆角 8，内距 8。多行 4×19 加 16。日期宽 152，时间 112，星期七个 32 方按钮，可换行。录键最小宽 120，高 32，冲突文案另起一行 |
| 路径、密钥、列表 | 路径可换行，选择和清空按钮高 32。密钥只显状态和替换、清除。列表行至少 40，拖柄 16，增加、删除、上下移动命中 32。对象字段原地展开。排序键盘空格拿起、方向键移、Esc 取消 |
| 说明、动作、自绘 | 说明卡内距 12，圆角 8。动作按钮高 32，左右 12。状态图标 16 加文字，错误就地显示。自绘区默认高 160，允许 80–360，超出交给页面滚动。弹层离边 8，最大高为可用高度减 16 |
| 状态 | hover 悬停，press 按下，focus 2 外描边偏移 2。禁用用 dim 和原因。改过点 6，恢复按钮 28。命中行用 mark。反馈首帧在 100 ms 内，切色 fast 120 ms，展开 base 160 ms，减少动画时去位移，无装饰循环 |

## 分成五份做

先定第 1 份的数据结构，再接其余四份。每个文件只归一份。路径中「新」表示要建，下面只列实施范围，本次不改源码。

| 份 | 独占文件 | 交付和验收 |
|---|---|---|
| 1. 清单与开发工具 | A/manifest.rs、A/show_if.rs、A/settings_blocks.rs（新）、src/fuyu/sdk/cli/src/manifest.rs | 和运行时负责人共用 runtime 定义，不重复加。两种清单归一，校验引用、类型、条件环、版本和翻译，旧清单仍可读 |
| 2. 窗口和查找 | S/pages.rs、place.rs、words.rs、window/{mod,frame,open,turn,find,hits,names,overview}.rs | 七入口、唯一搜索、旧定位、平台和键盘、窄窗。负责注册其他份交来的模块及接线 |
| 3. 主程序表单 | S/look.rs、island/*.rs、wings.rs、desktop.rs、mac.rs、tray.rs、proxy.rs、commands.rs、window/preview.rs（新） | 按表迁组、预览定位、覆盖折叠、快捷键和代理例外。保留默认和读写键 |
| 4. 通用表单与存取 | S/spec.rs、store.rs、window/writes.rs、K/form/{spec,mod,items,picks}.rs、K/form/blocks.rs（新） | 一套控件、默认差异、停用仍可编辑、对象列表、动态选项、敏感值专用写入、自绘降级。两种运行时同页对照 |
| 5. 插件管理和系统页 | S/source.rs、desk.rs、shop.rs、deputy.rs、phones.rs、updates.rs、permissions.rs、window/{plugins,shop,trouble}.rs、window/developer.rs（新） | 60 项列表、内核选择、两类标签、环境状态、市场和诊断。运行时下载、校验与进程生命周期由外部运行时任务提供，界面只订阅结果 |

## 附表一 · 旧设置里还没找到对应入口的项

以旧版 `src/desktop/ui/windows/settings/searchIndex.json` 的 entries 为准。共 520 条，含重复入口、按钮、数据和速查说明。下面逐页列出**没查到对等设置行**的题名。编号从 1 开始，冒号后是旧文件行号。已对照主程序字段、命令、附表二的声明和附表三列出的手绘页。岛内操作或其他窗口可能已能做，不能据此判定功能没实现。部分对应也要复核语义，不能直接迁值。

| 旧页 | 尚缺或需单独核对的入口（序号:行号） |
|---|---|
| general | 5:65 设置窗口的排法、6:78 灵动岛 |
| generalNetwork | 10:138 启用 GitHub 加速、11:151 选站方式 |
| generalData | 12:172 数据文件夹、15:211 崩溃诊断日志、16:224 画面花屏或黑屏时试试、17:237 清理画面缓存 |
| islandLayout | 28:390 岛的形态、29:413 吸附到、30:424 两侧内容对齐、31:447 想让项目在正中间、32:460 显示右侧快速收起圆点、39:547 水母画风、53:757 环和悬停卡片显示、54:776 收起的岛电池显示、55:797 显示电量曲线、56:810 显示会话数、515:7210 有摘要文字时，居中项目 |
| theme | 58:836 保持深色、60:882 内置主题、61:895 更多主题、62:908 调整哪一套、64:940 任务/待办字样 |
| themeStyle | 68:994 界面风格、69:1016 外观模式、70:1035 圆角样式、72:1065 贴边圆角、76:1127 导入的字体、79:1166 开启面板渐隐、80:1180 档位、81:1203 渐隐起点、82:1214 渐隐终点、83:1225 经典底部不透明度、84:1236 液态玻璃底部不透明度、85:1247 过渡曲线、86:1270 渐隐方向、87:1291 淡出底色、88:1310 作用范围、92:1366 预设、93:1377 风格、94:1388 玻璃强度、95:1399 玻璃背后、96:1422 颜色来源、97:1443 色彩浓度、98:1454 模糊、99:1466 饱和度、100:1478 噪点、101:1490 流动速度、102:1501 展开收起、103:1522 色块大小、104:1533 收起时流动、105:1552 油膜边、106:1563 边宽、107:1574 扫光、108:1585 镜面高光、109:1598 文字保护 |
| appearance | 113:1658 顶部栏、114:1681 顶部距离、115:1692 回到默认位置、116:1703 收起的岛大小、120:1773 边缘拖动调宽、121:1798 拖动时显示宽度、122:1811 展开面板大小、126:1857 拖动时显示中线辅助线 |
| islandDisplay | 132:1931 会议、133:1942 歌词、134:1953 Agent 标题、135:1964 待办、136:1975 外框、137:1988 内圈、138:2001 颜色、139:2014 什么时候亮、140:2035 粗细、141:2056 亮度、142:2067 内圈离刘海、143:2080 收起时内圈的底边、144:2101 动效、145:2114 待办、146:2125 歌词、147:2136 Agent 标题、148:2147 会议、149:2158 刘海两侧最宽 |
| behaviorMotion | 167:2402 悬停效果、168:2415 小组件出场动效、169:2428 数据动效、170:2441 新通知光效、171:2454 面板换页、172:2467 设置窗口换页、173:2480 标签和侧栏的高亮、174:2503 速度、175:2524 跟着方向 |
| behaviorTuck | 189:2721 隐身记号、190:2734 记号颜色、191:2747 记号呼吸、195:2803 最小化按钮 |
| behaviorPower | 200:2876 最近用过的应用、202:2902 正在运行的程序、204:2932 省电模式 |
| noticeCenter | 207:2977 暂停提醒 |
| agentNoticeLook | 215:3085 Mac 刘海时、216:3096 通知弹窗宽度、217:3109 通知最大高度、219:3149 悬停时展开至、223:3231 滚动条、228:3310 允许拖拽通知边缘调整大小、229:3323 记住调整后的通知尺寸、232:3370 按钮顺序、233:3389 按钮上显示快捷键 |
| agentPush | 249:3589 cc-connect 程序路径、250:3602 由浮屿启动 cc-connect |
| messages | 253:3641 提示方式、254:3652 收起时新消息显示 |
| todosReminders | 264:3782 勾选完成时播放轻音效 |
| calendarAlerts | 272:3884 点击加入会议时自动暂停媒体 |
| behaviorAlerts | 279:3976 外设电量放到展开的面板、280:3989 外设电量显示在收起的岛上、281:4002 低电量提醒、282:4015 低于多少时提醒 |
| shortcuts | 290:4129 按键查询 |
| shortcutsIsland | 293:4167 按键查询 |
| shortcutsReference | 299:4243 移动岛、300:4254 空格大图 / 全文预览、301:4265 切换历史与常用语、302:4276 粘贴为纯文本、303:4287 AI 改写或总结、304:4298 快速粘贴第 1–9 条、305:4309 翻译、306:4320 换行、307:4331 填入剪贴板（独立窗口）、308:4342 允许、309:4353 拒绝、310:4364 到终端 |
| todos | 315:4423 列表排序方式、317:4445 已完成任务显示方式、318:4456 默认展开子任务 |
| calendar | 333:4677 添加日历、334:4690 国家/地区节假日订阅、335:4703 默认日程视图 |
| messagesIm | 346:4860 显示联系人和消息摘要 |
| timer | 358:5016 计时器页布局 |
| music | 363:5091 在任务栏显示歌词、364:5105 显示内容、365:5127 不在播放时 |
| musicLyrics | 371:5212 Apple Music 令牌、372:5225 网易云精确同步（InfLink-rs） |
| clipboard | 385:5420 窗口宽度、391:5506 共享屏幕时隐藏、392:5519 读取链接标题和图标、393:5532 启动时预先准备剪贴板窗口 |
| clipboardHistory | 413:5803 导出书签、414:5816 导入书签、415:5829 导出剪贴板历史、416:5842 从文件导入、417:5855 历史存储方式 |
| screenshot | 421:5916 快捷键说明的位置、430:6033 发给 Agent 时附上来源、432:6059 选区工具栏显示「问 AI」、433:6072 识别语言 |
| screenshotRecord | 435:6100 默认格式、436:6121 帧率、437:6142 画质、438:6163 录系统声音、439:6176 录麦克风、440:6189 录制浮屿自己的窗口 |
| voiceInput | 446:6265 SenseVoice-Small 模型和识别组件 |
| shelf | 448:6289 双击文件 |
| aiServices | 464:6487 岛上快问、465:6500 划词动作条 |
| agents | 466:6513 自动连接新 Agent、467:6526 自动更新旧版连接、468:6539 全部重新连接、469:6552 断开全部连接、475:6652 允许手机在这台电脑上新建 AI 会话、476:6666 权限最多到哪一档 |
| agentApprovals | 478:6699 在岛上允许或拒绝 Agent 的操作、479:6710 终端在前台时也在岛上弹出、480:6723 权限审批时自动展开岛、481:6736 Agent 提问时自动展开岛 |
| agentAppearance | 482:6749 在收起的岛上显示会话标题、483:6762 什么时候显示 |
| agentSessions | 484:6783 显示方式、485:6796 卡片光效、486:6809 归档动画、487:6830 会话来源、488:6843 显示模型和推理强度、489:6854 显示最近提问和正在用的工具、490:6867 显示运行时长、492:6893 子 Agent / 子会话默认展开、493:6906 只显示进行中的会话、494:6919 隐藏已退出的会话、495:6932 列出 Orca 里的其他会话、496:6946 没有会话时显示 |
| agentRings | 500:7005 现在的花费 |
| pluginsV3 | 508:7119 让插件处理系统里的文件 |
| about | 509:7132 重置所有设置、510:7145 退出浮屿 |
| aboutHelp | 511:7158 新手引导、512:7171 在岛上显示小贴士、514:7197 内存监控 |

**怎么处理。** 排法退役，旧图形缓存和网页进程专项不照搬。岛总开关、提醒总控、全部恢复和开发工具是基座待补。外观材质、刘海、主题导入等先保留迁入值，不用相近的开关冒充。备份、同步、接口、业务数据、账号和引导跟各自插件或专用流程走，不给主程序加业务。旧窗口单独保存的最近项、更新提示已读、关于标签和各布局大小见 shell.md 第 6 节，提议保留最近项和更新已读，标签与分布局大小不再新写。

旧搜索没有收全的手写区按 shell-framework.md:289–354 补核。概览和差异合到首页，插件管理和设置共页，插件系统统计进名单，内存监控进诊断，版本历史与回退进关于。常用语编辑、动作试跑和定时、账号向导、项目编辑、数据图表、帮助群和贡献者墙由各自插件负责。预算留设置页，今天花了多少放只读预览。旧布局扩展没有等价的新入口。

另有一批已找到插件自绘页或命令，不能算成漏做。其余条目这样归位。这里记对应能力，含同一键的别名、组合项和模型已有但需补行的项，未验证行为和默认值等价。

| 新去处 | 旧 entries 序号 |
|---|---|
| 备份和恢复（backup/src/page.rs:81–120、384–505） | 13–14 |
| 同步方式、目录、加密（sync/src/settings_view.rs:17–194、320–411） | 18–20 |
| 本机接口与命令（local-api/src/manage.rs:193–240、344–387） | 21–23、27 |
| 选择和导入音效包（agent-notices/src/view.rs:535–538、text/zh.toml:112–138） | 236、241 |
| 设备配置与测试（push/src/view.rs:82–121、174–192） | 245、248 |
| AI 服务商、模型、用途和启停（ai-services/src/page.rs:46–169、196–272） | 445、454–463 |
| 手动防休眠（keep-awake/src/view.rs:40–54） | 474 |
| 启动、语言、托盘、桌面与侧边翼 | 1–4、7–8、127–128、205–206 |
| 网络 | 9 |
| 本机接口 | 24–26、405 |
| 收起条布局、中心图案、待办、世界时钟、AI 额度 | 33–38、40–52、129–131、516 |
| 外观 | 57、59、63、65–67、71、73–75、77–78、89–91 |
| 面板与位置（名称、图标、分页面尺寸只有模型） | 110–112、117–119、123–125、150、517 |
| 展开、切页和手势（155–158 只有模型） | 151–163、518 |
| 动画与触感 | 164–166、176–177 |
| 贴边、全屏与软件 | 178–188、192–194、196–199、201、203、519 |
| 会话提醒与声音 | 208–214、218、220–222、224–227、230–231、234–235、237–240 |
| 手机推送、AI 额度 | 242–244、246–247、251–252、520 |
| 消息、待办、日历、计时器、健康提醒 | 255–263、265–271、273–275 |
| 系统提示、设备 | 276–278、283–289 |
| 快捷键与剪贴板命令 | 291–292、294–298、383、394–395 |
| 待办、每日笔记 | 311–314、316、319–332 |
| 日历、消息、邮件 | 336–345、347–357 |
| 音乐、歌词 | 359–362、366–370、373–382 |
| 剪贴板历史、短语和书签 | 384、386–390、396–404、406–412、418 |
| 截图与贴图 | 419–420、422–429、431、434 |
| 快捷翻译、文件中转和展开 | 441–444、447、449–453 |
| 防休眠、代理标记（仅部分来源）、会话、花费、额度、SSH | 470–473、477、491、497–499、501–507 |
| 故障排查 | 513 |

## 附表二 · 已装插件的全部声明

本次读到 `src/fuyu/plugins/<目录>/Cargo.toml` 共 63 份，其中 54 份有 settings，共 498 个键位。下表目录后是该文件行号。每个目录对应一张详情页，每行一组，外加通用的名单和详情操作。组名是建议，不要求改官方插件。没声明组的第三方默认一组「偏好」，前 6 项常用，其余折叠。带 * 的键原本 hidden，仍保留值，不显示、不搜。每插件命令另归快捷键，最后一列只在首组列一次。无设置也保留启停、版本和流水。「无声明」只指没有 settings 数组项，自绘内容见附表三。

| 目录与行号 | 组 | 设置键 | 命令 id |
|---|---|---|---|
| about:28 | 无声明 |  | `refresh` |
| actions:34 | 无声明 |  | `new`、`import` |
| agent-antigravity:48–56 | 审批 | `mode`、`skipReadOnly`、`followCliRules`、`allowCloudAi`、`allowPrefixes` |  |
| agent-antigravity:57–59 | 会话 | `replyMarker`、`doneNotice`、`waitingNotice` |  |
| agent-antigravity:60 | 配置目录 | `configDir` |  |
| agent-claude:48–50 | 偏好 | `doneNotice`、`waitingNotice`、`configDir` |  |
| agent-codex:48–49 | 偏好 | `doneNotice`、`configDir` |  |
| agent-copilot:47–48 | 偏好 | `doneNotice`、`configDir` |  |
| agent-cost:46–52 | 偏好 | `claude`、`codex`、`dailyBudget`、`weeklyBudget`、`autoRefreshPrices`、`claudeDir`、`codexDir` | `refresh` |
| agent-cursor:45–46 | 偏好 | `doneNotice`、`configDir` |  |
| agent-droid:47–49 | 偏好 | `doneNotice`、`waitingNotice`、`configDir` |  |
| agent-grok:44–46 | 偏好 | `doneNotice`、`waitingNotice`、`configDir` |  |
| agent-history:37–68 | 偏好 | `retentionDays`、`excludedProviders`、`includeRemote`、`recordTitle`、`followHidden` |  |
| agent-kimi:45–47 | 偏好 | `doneNotice`、`waitingNotice`、`configDir` |  |
| agent-notices:51–55 | 提醒事件 | `agentAlertApproval`、`agentAlertQuestion`、`agentAlertCompleted`、`agentAlertFailed`、`agentAlertStarted` | `recent`、`dismiss` |
| agent-notices:61–95 | 停留时间 | `agentRemindSeconds`、`agentAlertSeconds`、`agentNoticeYourTurnSeconds`、`agentNoticeFailedSeconds`、`agentNoticeHoverHold`、`agentNoticeAfterHoverSeconds`、`agentNoticeHoverMaxSeconds` |  |
| agent-notices:101–134 | 通知样式 | `agentNoticeStyle`、`agentNoticeStack`、`agentNoticeMessageLines`、`agentNoticeCommandLines`、`agentNoticeMarkdown`、`agentNoticeMeta`、`agentNoticeClick`、`agentNoticeRecentBar`、`agentNoticeRecentLimit` |  |
| agent-notices:139–151 | 声音 | `soundEnabled`、`soundVolume`、`soundEvents`、`soundQuietWhenInFront` |  |
| agent-notices:152–154 | 静音时段 | `soundQuietHours`、`soundQuietStart`、`soundQuietEnd` |  |
| agent-opencode:59–62 | 偏好 | `doneNotice`、`waitingNotice`、`configDir`、`mimoDir` |  |
| agent-qoder:60–65 | 偏好 | `doneNotice`、`waitingNotice`、`configDir`、`qoderCnDir`、`codebuddyDir`、`qwenDir` |  |
| agent-usage:49–59 | 额度来源 | `claude`、`codex`、`antigravity`、`glm`、`kimi`、`openrouter`、`newapi`、`sub2api`、`dsh`、`cursor`、`workbuddy` |  |
| agent-usage:60–64 | 官网重置 | `officialReset`、`officialResetInterval`、`officialResetCompleted`、`officialResetScheduled`、`officialResetBanked` |  |
| agent-usage:65–79 | 显示与提醒 | `glmPlatform`、`show`、`bar`、`barThreshold`、`alertPercent` |  |
| agent-usage:85–89 | 查询 | `askWhenStale`、`askAnthropic`、`intervalMinutes`、`codexOfficial`、`proxy` |  |
| agent-usage:90–94 | 本机目录 | `claudeDir`、`codexDir`、`geminiDir`、`dshDir`、`workbuddyDir` |  |
| agents:51–80 | 偏好 | `sessionHours`、`hiddenAgents`、`hiddenFolders`、`hiddenPrompts` | `next-waiting` |
| ai-services:26 | 无声明 |  |  |
| ask:47–48 | 偏好 | `keepOpenWhileAsking`、`pasteClipboardOnOpen` | `open`、`selection`、`screenshot` |
| backup:46–61 | 偏好 | `scheduleEnabled`、`schedulePeriod`、`scheduleTime`、`scheduleFolder`、`scheduleKeep`、`scheduleIncludeZip`、`scheduleNotify` | `export-settings`、`export-profile`、`run-scheduled` |
| bookmarks:28 | 无声明 |  | `search` |
| calculator:42–103 | 偏好 | `hidden`、`openOn`、`keypad`、`digits`、`ratesHours`、`insuranceRate` | `open` |
| calendar:52–83 | 会议提醒 | `remindMinutes`、`countdownScope`、`countdownFormat`、`holdMinutes`、`showTitle`、`bannerEnabled`、`bannerMinutes`、`holidayEveReminder` | `join` |
| calendar:84–91 | 日历显示 | `hideDeclined`、`ignoreFreeInCountdown`、`mergeDuplicateEvents`、`includeTimedTodos`、`foldAllDay`、`showWeekNumbers`、`showInternationalFestivals`、`weekStartsOn` |  |
| calendar:96 | 会议链接 | `customMeetingDomain` |  |
| center-pattern:47–57 | 偏好 | `pattern`、`pet`、`size`、`jellyfishNightDoze` | `rescan` |
| clipboard-history:50–62 | 打开和粘贴 | `openIn`、`popupPosition`、`winV`、`enabled`、`autoPaste`、`terminalImagePath`、`flattenTerminalCommands` | `open`、`pause` |
| clipboard-history:63–68 | 记录与保留 | `captureImages`、`captureFiles`、`captureHtml`、`ocr`、`maxItems`、`retentionDays` |  |
| clipboard-history:75–95 | 隐私 | `secrets`、`secretExpiryMinutes`、`maxTextKb`、`excludedApps`、`recordRemote`、`forgetCleared` |  |
| clipboard-history:96–105 | 显示 | `copyCardSeconds`、`copyCardContent`、`pinFavorites` |  |
| countdown:45–60 | 列表 | `order`、`pageRows`、`pastMode`、`showDate` | `open` |
| countdown:61–68 | 提醒 | `remindOnDay`、`remindAhead`、`aheadDays`、`remindTime` |  |
| countdown:69–74 | 岛上显示 | `showInBar`、`barTarget`、`barStyle` |  |
| daily-widgets:22 | 无声明 |  |  |
| devices:38 | 偏好 | `deviceAlerts` |  |
| external-storage:48–62 | 偏好 | `promptOnInsert`、`snoozeMinutes`、`sortBy`、`showHidden`、`confirmDelete`、`showOnBar` | `open`、`refresh` |
| file-search:47–61 | 偏好 | `resultLimit`、`showRecent`、`rememberQuery`、`autoCollapse`、`macScope`、`everythingPath`、`esPath` | `open` |
| file-shelf:60–69 | 偏好 | `showCount`、`autoCleanupDays`、`removeAfterDragOut`、`removeMissing`、`maxItems` | `open` |
| github-issues:47–57 | 列表 | `perRepo`、`sort`、`labels`、`includePulls`、`showUpdated`、`showComments`、`showAuthor` | `refresh` |
| github-issues:58–61 | 更新和提醒 | `refreshMinutes`、`refreshOnOpen`、`notifyNew`、`showInBar` |  |
| health-reminders:51–55 | 久坐 | `sedentaryEnabled`、`sedentaryIntervalMinutes`、`idleResetMinutes`、`sedentarySnoozeMinutes`、`awayBehavior` | `drink`、`stand`、`eyeRestDone`、`togglePause` |
| health-reminders:59–64 | 喝水 | `waterEnabled`、`waterIntervalMinutes`、`waterGoalCups`、`waterCupMl`、`waterSnoozeMinutes`、`waterQuietAfterGoal` |  |
| health-reminders:65–68 | 护眼 | `eyeEnabled`、`eyeIntervalMinutes`、`eyeRestSeconds`、`eyeSnoozeMinutes` |  |
| health-reminders:69–72 | 提醒和显示 | `pauseOnQuiet`、`sound`、`showInBar`、`barMetric` |  |
| image-host:29 | 无声明 |  |  |
| keep-awake:44–50 | 偏好 | `agentKeepAwake`、`agentKeepAwakeScope`、`agentKeepAwakeOnBattery`、`agentKeepAwakeDisplay` | `hour` |
| launcher:46–65 | 偏好 | `emptyView`、`recentShown`、`recordRecent`、`historyLimit`、`showFolder`、`showCount`、`autoCollapse` | `open`、`rescan` |
| local-api:73–76 | 偏好 | `allowWrite`、`allowNotify`、`allowActivities`、`allowClipboardRead` | `open` |
| lyrics:46–55 | 来源与校准 | `lyricsFolder`、`lyricsOnline`、`lyricsChinese`、`lyricsAppleMusic`、`lyricsAdaptiveLead`、`lyricsOffsetMs` |  |
| lyrics:56–62 | 岛上显示 | `lyricsOnIsland`、`lyricsIslandCenter`、`lyricsIslandPriority`、`lyricsIntro` |  |
| lyrics:67–85 | 逐字样式 | `lyricsKaraoke`、`lyricsKaraokeFallback`、`lyricsKaraokeFill`、`lyricsKaraokeColor`、`lyricsKaraokeCustomColor`、`lyricsCoverColor`、`lyricsKaraokeDim`、`lyricsKaraokeGlow`、`lyricsKaraokeFollow` |  |
| mail:55–59 | 偏好 | `mailEnabled`、`remoteImages`、`otpCopy`、`bannerEnabled`、`showInBar` | `open`、`compose`、`refresh` |
| messages:51–58 | 提醒和布局 | `layout`、`otpCopy`、`autoClear`、`showInBar`、`autoTuckHoldMessages` |  |
| messages:59–68 | 消息来源 | `qq`、`wechat`、`telegram`、`discord`、`whatsapp`、`tim`、`feishu`、`dingtalk`、`wecom`、`line` |  |
| mobile-bridge:52–59 | 偏好 | `enabled`、`desktopName`、`lan`、`port`、`discoverable`、`relay`、`relayUrl`、`keepAwake` |  |
| music:54–69 | 播放提示 | `musicEnabled`、`autoNotify`、`durationSec`、`content`、`showControls`、`lastOnly`、`skipFrontmost` | `play-pause`、`previous`、`next`、`show` |
| music:70–71 | 操作 | `musicWheelReverse`、`autoTuckHoldMusic` |  |
| music:72–77 | 来源 | `browsers`、`appMode`、`apps` |  |
| notes:49–50 | 偏好 | `noteTemplate`、`dayStartHour` | `open`、`today` |
| off-work-countdown:44–56 | 工作时间 | `workStart`、`workEnd`、`lunchEnabled`、`lunchStart`、`lunchEnd`、`showLunchCountdown`、`restMode`、`bigWeekAnchor`、`useHolidays` | `open`、`refresh-holidays` |
| off-work-countdown:57–66 | 薪资 | `paydayEnabled`、`paydayDay`、`paydayAdjust`、`showEarnings`、`monthlySalary`、`currencySymbol` |  |
| off-work-countdown:72–79 | 岛上显示 | `showInBar`、`barStyle`、`showSeconds`、`offWorkBubble` |  |
| pins:46–60 | 偏好 | `restorePins`、`beautifyBackground`、`beautifyPadding`、`beautifyRadius`、`beautifyShadow`、`beautifyRatio` | `clipboard`、`toggle`、`close-all` |
| push:42–48 | 通道 | `enabled`、`channel`、`server`、`awayMinutes` | `test` |
| push:54–59 | 事件 | `eventWaiting`、`eventCompleted`、`eventFailed`、`eventQuotaLow`、`eventQuotaReset`、`eventOfficialReset` |  |
| push:60–61 | 内容与过滤 | `titleOnly`、`mutedHosts` |  |
| screenshot:55–72 | 截取和保存 | `afterSelect`、`delaySeconds`、`saveFolder`、`saveFormat`、`fileName` | `region`、`copy`、`text`、`fullscreen`、`last`、`long`、`delayed` |
| screenshot:73–90 | 记录和提示 | `cardSeconds`、`historyDays`、`historyText`、`guides`、`shortcutPanel` |  |
| screenshot:91–112 | 快捷键与标注 | `printScreen`、`color`、`level`、`fill`、`boxed` |  |
| search:28 | 无声明 |  | `open` |
| snippets:47–53 | 偏好 | `notice`、`matching`、`blockedSites`、`onlySites` | `phrases`、`bookmarks` |
| ssh-hosts:45–51 | 偏好 | `localProxy`、`customPort` | `refresh` |
| stock:49–76 | 偏好 | `layout`、`colorScheme`、`refreshSeconds`、`refreshOnOpen`、`showInBar`、`barMode`、`barSeconds`、`barPrice` | `refresh` |
| sync:71–73 | 偏好 | `deviceName`、`showOnBar`、`bannerOnProblem` | `open`、`sync-now` |
| system-indicators:46–47 | 音量与亮度 | `levelPopup`、`hideNativeOsd` |  |
| system-indicators:48–57 | 键盘 | `capsLock`、`mode`、`offAlert`、`badgeClick`、`passwordWarn`、`numLock` |  |
| system-indicators:58 | 设备 | `deviceUseIndicator` |  |
| system-monitor:78–84 | 布局 | `layout`、`backgroundHistory`、`showOnBar` | `open`、`refresh` |
| system-monitor:85–92 | 岛上指标 | `barCpu`、`barMemory`、`barCpuTemperature`、`barGpuTemperature`、`barVram`、`barNetwork`、`barDisk`、`barBattery` |  |
| system-monitor:93 | 采样 | `intervalMs` |  |
| teleprompter:48–55 | 播放 | `speed`、`countdownSec`、`pauseOnHover*`、`loop` | `open`、`pop-out`、`toggle`、`reset` |
| teleprompter:56–79 | 文字和进度 | `fontSize`、`lineHeight`、`visibleLines`、`align`、`showGuide`、`showProgress` |  |
| teleprompter:80–81 | 岛上显示 | `showInBar`、`barStyle` |  |
| terminals:27 | 无声明 |  |  |
| text-actions:42 | 偏好 | `defaultAction` | `open`、`explain` |
| timer:43 | 偏好 | `sound` | `open` |
| todos:50–73 | 新建与完成 | `carryOverIncompleteTodos`、`inlineSyntax`、`insertPosition`、`dayStartHour`、`enableTodoReorder`、`defaultProject`、`defaultPriority`、`autoCompleteFromSubtasks`、`recurrenceHolidayAware` | `add`、`digest` |
| todos:74–82 | 记录与显示 | `archiveRetentionDays`、`showElapsed`、`showCarriedDays`、`showWeekSummary` |  |
| todos:83–94 | 收起的岛 | `showIdleTodoCount`、`barStyle`、`ringScope`、`rotateTodos`、`todoRotationSeconds` |  |
| todos:95–96 | 专注 | `focusTimerEnabled`、`focusTimerMinutes` |  |
| todos:97–122 | 定时提醒 | `timedReminderEnabled`、`timedApproachingMinutes`、`timedOverdueMinutes`、`approachingAlertLevel`、`dueAlertLevel`、`overdueAlertLevel` |  |
| todos:127–147 | 截止与收尾 | `deadlineReminderEnabled`、`deadlineApproachingDays`、`deadlineOverdueDays`、`dueReminderScope`、`wrapUpReminderEnabled`、`wrapUpReminderTime` |  |
| todos:148–153 | 存档与导出 | `saveDirectory`、`markdownPriority`、`markdownProject`、`markdownSubtasks`、`markdownNote`、`markdownElapsed` |  |
| todos:154–167 | 摘要 | `digestAuto`、`digestTime`、`digestScope`、`digestFormat`、`digestReplace`、`digestWhenDone`、`digestNotify` |  |
| translation:53–59 | 偏好 | `openIn`、`pasteClipboardOnOpen`、`autoTranslate`、`keepOpenWithContent` | `open`、`selection`、`region` |
| weather:50–74 | 来源与单位 | `weatherSource`、`autoFallback`、`units`、`windUnit`、`timeFormat`、`refreshMinutes` | `refresh` |
| weather:81–92 | 预报 | `showFeels`、`showPop`、`showHumidity`、`showWind`、`showSunUv`、`showAqi`、`hours`、`forecastDays` |  |
| weather:96–97 | 岛上显示 | `showOnBar`、`barStyle` |  |
| weather:102–111 | 天气提醒 | `rainAlert`、`rainLeadMinutes`、`extremeAlert`、`quietHours`、`quietStart`、`quietEnd` |  |
| window-snap:26 | 无声明 |  | `left-half`、`right-half`、`top-half`、`bottom-half`、`top-left`、`top-right`、`bottom-left`、`bottom-right`、`maximize`、`center`、`next-display`、`previous-display` |
| world-clock:44–63 | 时间与日期 | `showPage`、`timeFormat`、`showSeconds`、`dateMode`、`diffMode`、`showDayNight`、`showTimeZone`、`showLocal` | `open` |
| world-clock:64–70 | 世界时钟 | `showInBar`、`barStyle`、`showHover` |  |
| world-clock:71–88 | 本地时钟 | `clockShowInBar`、`clockFormat`、`clockShowSeconds`、`clockDateMode`、`clockClickAction`、`clockPeriodSize` |  |

## 附表三 · 自绘设置和组件

A/surface.rs:35 定义 settings.page/v2，src/fuyu/app/kernel/src/board.rs:40 给每个插件最多 4 个设置接入点。下表按 `src/fuyu/plugins/<目录>/Cargo.toml` 列出声明位置。被 settings_blocks 引用的接入点只在块里显示。其余每个设置接入点在对应详情里加一个同名组，放在声明字段后，允许按 id 定位。自绘组不能再套页面导航，长流程用原地步骤。widget/v2 标了 settings 的，放到「桌面组件」对应实例的行内编辑器，按实例保存，不改插件全局值。

S/pages.rs:324–334 和 S/spec.rs:51–67 只看到了代答组和清单表单，没查到这里渲染 Point::Settings 的代码。以下是插件声明，不表示窗口能打开。第 4 份复用界面树渲染，第 5 份从 Source 提供对应的接入点和事件。插件停用时保留组名和原因。

| 目录与行号 | 放在哪 | 接入点 id | 内容 |
|---|---|---|---|
| about:38 | 插件详情 | community | 交流群 |
| about:39 | 插件详情 | contributors | 贡献者 |
| agent-notices:41 | 插件详情 | preview | 提醒预览与试一下 |
| agent-notices:42 | 插件详情 | sounds | 音效试听与音效包 |
| ai-services:36 | 插件详情 | services | AI 服务 |
| backup:37 | 插件详情 | main | 备份和配置包 |
| center-pattern:41 | 插件详情 | manage | 中心图案和宠物 |
| countdown:38 | 桌面组件 | card | 倒数日 |
| countdown:39 | 插件详情 | manage | 管理日期 |
| file-search:39 | 插件详情 | tools | 搜索引擎 |
| file-shelf:54 | 桌面组件 | shelf | 文件中转 |
| github-issues:39 | 插件详情 | repos | 仓库 |
| health-reminders:39 | 桌面组件 | summary | 健康提醒 |
| health-reminders:40 | 插件详情 | breaks | 自定义休息提醒 |
| image-host:38 | 插件详情 | settings | 截图图床 |
| keep-awake:37 | 插件详情 | timer | 手动限时防休眠 |
| launcher:39 | 插件详情 | manage | 启动台的文件夹和排除名单 |
| local-api:63 | 插件详情 | manage | 连接、MCP 与来源管理 |
| mail:46 | 插件详情 | accounts | 邮箱账号 |
| mobile-bridge:46 | 插件详情 | phone | 手机远控 |
| push:34 | 插件详情 | push | 手机推送 |
| ssh-hosts:39 | 插件详情 | manage | SSH 主机与代理隧道 |
| stock:40 | 桌面组件 | main | 自选股 |
| stock:41 | 插件详情 | watchlist | 自选股 |
| sync:61 | 插件详情 | settings | 跨设备同步 |
| system-monitor:70 | 桌面组件 | system-status | 系统状态 |
| system-monitor:71 | 桌面组件 | network | 实时网速 |
| teleprompter:39 | 插件详情 | scripts | 讲稿管理 |
| todos:43 | 桌面组件 | today | 待办 |
| translation:44 | 桌面组件 | translate | 翻译 |
| weather:41 | 桌面组件 | card | 天气 |
| weather:42 | 插件详情 | cities | 城市 |
| world-clock:36 | 桌面组件 | world-clock | 世界时钟 |
| world-clock:38 | 插件详情 | manage | 城市管理 |
