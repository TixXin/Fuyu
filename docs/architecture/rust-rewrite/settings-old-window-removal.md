# 旧设置窗移除：差距清单

按 `65099791a` 的代码逐项看过。只读代码，没编译、没打开窗口。没验证的地方写明「没验证」。

用户 2026-12-28 定：移除旧设置窗，只留新的。顺序：补齐新窗缺的 → 入口换到新窗给用户看 → 删旧窗。新窗长相不改。

## 结论

新窗的页面内容基本齐了，缺 6 件，都是「跳得到、存得稳」这类：

1. 入口、单卡设置、Mac 菜单都还只认旧窗。
2. 直接跳转不完整，也还没人调用。
3. 快捷键保存不比对原值。
4. 插件页的「去快捷键」按钮点了没反应。
5. 桌面组件增删不核对组件来源。
6. 输到一半的数字，关窗或换页可能丢（后果没验证）。

下面路径里的 `S/` 指 `src/fuyu/app/shell/settings/src/`，`H/` 指 `src/fuyu/app/fuyu/src/`。

## 一、旧页面逐项对照

旧页表在 `S/pages.rs:80-134`，自绘块分派在 `S/window/frame.rs:140-160`。新窗的大部分行直接用旧页表的声明（`S/fresh/topics.rs:94`），所以声明里的键不会漏。单独重写的是外观、通用、通知三页和几个自绘页。

| 旧页（键） | 结论 | 新窗位置或理由 |
|---|---|---|
| 概览（四张卡） | 不用搬 | 异常数在侧栏角标 `S/fresh/marks.rs:19` 和插件筛选 `S/fresh/plugins.rs:166`；改过的数有侧栏「改过的」面板 `S/fresh/panels.rs`；外观在首页 `S/fresh/home.rs:300` |
| 岛预览（旧 `window/preview.rs`） | 不用搬 | 首页桌面里画真岛 `S/fresh/home.rs:300` |
| 我改过的 | 有了 | `S/fresh/panels.rs:262`，恢复在 `S/fresh/panels/plugin_restore.rs` |
| 外观 `look/*` 12 项 | 有了 | `S/fresh/appearance/rows.rs`，保存撤销 `S/fresh/appearance.rs` |
| 外观里的圆角 `corner_radius` | 有了 | 挪到「展开」页 `S/fresh/pages.rs:95` |
| 收起的岛：条上项目 `bar_items.*` | 有了 | 首页 `S/fresh/home/save.rs`、`home/edit.rs` |
| 收起的岛：其余键、手势 `gestures.*` | 有了 | 「尺寸」页；`shows_*`、`text_align` 在首页，手势和 `screen` 在「行为」`S/fresh/pages.rs:93-101` |
| 展开面板 `layout.pages` | 有了 | 首页 `S/fresh/home/tabs.rs` |
| 展开面板其余键 | 有了 | `S/fresh/topics.rs:94`（源页 `panel`） |
| 展开与收起（含按页收起） | 有了 | 「行为」和「收起」两页 `S/fresh/topics.rs:94` |
| 动画、贴边隐藏、全屏与软件 | 有了 | 同上；软件清单另有 `S/fresh/open_apps.rs` |
| Mac 专有 `mac/*` | 有了 | 随 `opening`、`motion` 两个源页带进来 `S/mac.rs` `sections` |
| 侧边翼 `wings/*` | 有了 | `S/fresh/topics/docks.rs:106,123` |
| 桌面组件 `desktop/*` | 有了（保护见缺 5） | `S/fresh/kept.rs:53-62` |
| 界面布局（五个跳转链接） | 有了 | 新窗是真的摆放页 `S/fresh/places.rs:243` |
| 已装插件：开关、状态、原因、重试 | 有了 | `S/fresh/plugins.rs`、`S/fresh/plugins/row.rs` `plugin_head` |
| 插件设置项（含表格、路径、密钥、动态选项、自绘块） | 有了 | `S/fresh/changes.rs`、`S/fresh/plugin_edit/`；自绘挂载 `H/settings/view_mount.rs` |
| 插件的摆放、快捷键 | 有了 | `S/fresh/plugin_beside.rs:81` |
| 发现与更新：安装、更新、自动更新、测试版、检查 | 有了 | `S/fresh/market.rs:152-312`，另加了搜索和分类 |
| 默认处理者、手机审批、没人时去市场 | 有了 | `S/fresh/topics.rs:94,400`，空态同文件 `topic_empty` |
| 快捷键 | 有了（保护见缺 3） | `S/fresh/topics.rs:406`，说明卡 `S/fresh/keys.rs:46` |
| 开机启动、语言 | 有了 | `S/fresh/general.rs:109`、`general/login.rs`、`general/save.rs` |
| 提醒（旧页是空的） | 有了 | `S/fresh/notices.rs:143,322` |
| 托盘、网络代理（含密码、保存） | 有了 | `S/fresh/topics.rs:251`、`S/fresh/kept.rs:64-75,119-135` |
| 系统权限 | 有了 | `S/fresh/topics.rs:431`，回来自动刷新 `watch_topic` |
| 关于与更新 | 有了 | 页头 `S/fresh/about.rs:39`，通道和失败原因是表单行 |
| 故障排查（重开、二分查找、报告） | 有了 | `S/fresh/trouble.rs:164,211,277,338` |
| 开发者（旧页只有空态和一个链接） | 不用搬 | 新窗归到故障排查 `S/fresh/pages.rs:53` |

新窗多出来的：备份页 `S/fresh/backup.rs:145`、主题、关闭岛开关。

## 二、旧窗独有的保护和操作

| 项 | 结论 | 说明 |
|---|---|---|
| 插件卸载（两种）和二次确认 | 有了 | `S/fresh/plugin_about.rs:51,161` |
| 换仓库或换签名时确认更新 | 有了 | `S/fresh/market.rs:236` |
| 插件流水 | 有了 | `S/fresh/plugin_about.rs:135` |
| 插件依赖的服务 | 有了 | `S/fresh/plugin_about.rs:95`。只列没就绪的；旧窗展开后还列已就绪的 |
| 插件重启、回退 | 不用搬 | 旧窗也没有。动作只有开、关、卸载、装（`S/source.rs:119-124`） |
| 下拉联想、动态选项 | 有了 | `S/fresh/changes.rs` `PluginForm` 接内核 |
| 代理保存 | 有了 | 手动代理要点保存，其他方式立即存 |
| 默认处理者、停用后确认 | 有了 | `S/fresh/topics.rs:250,400` |
| 搜到的项要先开别的开关时指过去 | 有了 | `S/fresh/pages/index.rs` `redirects` |
| Ctrl/⌘+F、Esc、返回 | 有了 | `S/fresh/mod.rs` `back_key` |
| 搜索结果里直接拨开关 | 不用搬 | 新窗搜索是侧栏列表，长相用户定的 |
| 快捷键按原值比对保存 | **缺 3** | 旧窗用 `set_command_key`（`S/window/command_keys.rs`），插件换了、别处改过、正忙都会拦住并说原因。新窗直接 `set_key`（`S/fresh/topics.rs:406-415`） |
| 插件页「去快捷键」 | **缺 4** | 按钮由 `S/spec.rs:256` 生成。新窗 `S/fresh/changes.rs:85-95` 只处理重试和动作块 |
| 桌面组件来源核对 | **缺 5** | 旧窗 `S/window/desktop_write.rs` 走 `set_desktop_widget_from`；新窗只 `set_desktop_from`（`S/fresh/kept.rs:58`） |
| 输到一半的值在换页、关窗时补存 | **缺 6** | 旧窗 `S/window/writes.rs` `note_typed`/`rest`；新窗 `S/fresh/changes.rs` `note_typed` 只管闲置秒数和插件页 |
| 单卡设置（`Destination::Classic`） | **缺 1** | 现在两个窗都没订阅这个通道，实际效果是：组件有自己的设置页就开它，否则开**旧窗**的插件页（`H/plugins/widget_target/host.rs:32-55`） |
| 旧岛底层存盘失败提示（`island_failures`） | 不用搬 | 只有旧窗的 `edit_island` 写它；新窗每次写盘失败自己报 |
| `Target::take_focus`（10 秒内的定位请求） | 不用搬 | 程序里没人调用，只有测试用，随旧窗删 |
| 旧窗记窗口位置 | 不用搬 | 新窗有自己的尺寸预设和记忆 `S/fresh/size.rs` |

## 三、还在开旧窗的入口（缺 1）

「新窗去哪」按 `S/fresh/place.rs:57` 的 `visit` 现有映射。

| 入口 | 位置 | 现在的目标 | 新窗去哪 |
|---|---|---|---|
| 又打开一次程序 | `H/app.rs:351` | Overview 或 TRAY | 首页或托盘页 |
| 选侧边翼 | `H/app.rs:400` | WINGS | 侧边翼 |
| 岛显隐存盘失败 | `H/app.rs:451` | TROUBLE | 故障排查 |
| 插件要开自己的设置 | `H/app.rs:474`（来自 `H/engine.rs:261`） | 插件 | 插件页 |
| 岛头设置按钮 | `H/app.rs:476`（`H/ring.rs:382`） | Overview | 首页 |
| 岛上调页顺序 | `H/app.rs:478` | `panel` 的 `layout.pages` | 首页的展开标签 |
| 故障事件 | `H/app.rs:491` | TROUBLE | 故障排查 |
| 引导卡：排查、插件、市场 | `H/app/first.rs:515-519` | 三个页 | 故障排查、核心插件、市场 |
| 岛窗丢失等 | `H/app/island.rs:34` | TROUBLE | 故障排查 |
| 托盘：设置、插件设置、去开功能 | `H/app/tray.rs:169,170,186` | Overview、插件、某插件 | 首页、核心插件、插件页 |
| 单卡设置 | `H/plugins/widget_target/host.rs:32,48` | 插件 | 插件页 |
| Mac ⌘, 和程序坞 | `H/menu/mac/mod.rs:126` → `H/settings.rs:244` | Overview | 首页 |
| 恢复菜单 | `H/app/rescue.rs:64-112` | TROUBLE、首页、插件 | 见下 |

接线要一起改的（都在 `H/settings.rs`）：

- `show_fresh` 不收目标（148 行）。要能带 `Target`，开窗途中再来请求要记住最后一个。现在直接忽略。
- `is_open`、`bring`（244-253 行）只看旧窗。影响 Mac 的 ⌘H 和悬停震动（`H/app/mac.rs:13`）。
- 插件内核没起来时要插件页：旧窗有「等一下」逻辑（76、109-118 行），新窗靠 `connect_plugins` 后重读，没验证效果。

现在开新窗的只有岛头另一个按钮和调试用的恢复（`H/app.rs:477`）。

### 安全模式和内核没起来

- `rescue.rs` 是岛窗打不开时的托盘菜单。新窗只要 `Desk` 和偏好文件，可以不带岛打开（`island: None`），代码上能开。
- `rescue.rs` 现在只会调 `show`，要换成带目标的 `show_fresh`。内核后到时 `reload` 会把内核接给新窗（`H/settings.rs:228`）。
- 没有岛时首页只剩一张空桌面图和下面的项目编辑，好不好用**没验证**。
- 内核没起来时插件列表有「插件没在跑」和去排查的按钮（`S/fresh/plugins.rs` `plugin_list`）。直接跳某个插件页可能显示「没有可调的设置」，**没验证**。
- `first.rs` 只是引导卡的三个按钮，换目标即可。

### 直接跳转（缺 2）

`visit` 已经写好，还没有调用方。另一个会话在做跳转，派之前先对一下。和旧窗 `S/window/route.rs` 比还差：

- 插件已卸载时：旧窗转市场并说一声；新窗只退回上一层。
- 默认处理者的键当插件名传时：旧窗转默认处理者页。
- 目标项看不见时：旧窗提示或指到前置开关；新窗没反应。

## 四、借用旧窗的代码搬到哪

删 `S/window/` 前先纯搬迁，零行为变化。

| 现在 | 谁在用 | 搬到 |
|---|---|---|
| `window::writes` 的 `Write`、`Writes` | `S/fresh/` 的 `mod`、`changes`、`kept`、`before`、`appearance`、`size/persist`、`plugin_edit/secrets`，`S/desk/save_issues/tests*` | `S/writes.rs`。只搬这两个类型和 `push/next/rest`，`Work`、`WindowWrites` 和 `SettingsWindow` 部分删 |
| `window::hits`（`Query`、`candidates`、`Hit`、`Hidden`、`MOST`、`searchable`、`sound`、`sounds_like`） | `fresh/mod`、`plugins`、`market`、`places`、`places/rows`、`pages/index` | `S/search/hits.rs` |
| `window/conditions.rs` | `hits` 依赖 | `S/search/conditions.rs` |
| `window::plugins::{state, did}` | `fresh/plugins`、`plugins/row`、`plugin_about` | `S/card_state.rs` |
| `window/route.rs` 的 `Target` | `fresh/place`、`widget_target`、主程序 | `S/target.rs`（只留枚举） |
| `window/open.rs` 旁的 `CloseWindow` 等三个动作 | `fresh/mod`、主程序菜单 | `S/actions.rs` |

`desk/` 正式代码没有借用旧窗。`Source::place`、`set_place` 只有旧窗用，可一起删。

## 五、只服务旧窗的东西

- 代码：`S/window/` 全部约 1.2 万行（正式约 7100，测试约 4850）。`S/pages.rs` 的页表新窗还在用，不能删，只能删没用到的字段。
- 主程序：`H/settings.rs` 的 `Shown`、`connect_pages`、`show`；`H/plugins/settings_view.rs` 的 `connect_settings`（密钥和选项接线，新窗已另有一套）。
- 测试：见第七节。
- 示例：`S/../examples/settings/`（旧窗拍图）、`examples/issues.rs:97` 的 `old`。
- 词条（`S/words.rs`，删完再搜一遍）：`BackToList`、`BackToSearch`、`DeveloperHint`、`LayoutHint`、`LayoutTitle`、`Maximize`、`Minimize`、`NoDeveloper`、`NoLayout`、`NoLongerInstalled`、`NoNotices`、`NotRead`、`NotVisible`、`OverviewChanged`、`OverviewIsland`、`OverviewPlugins`、`OverviewTroubled`、`PluginNames`、`PluginOpen`、`PreviewCorner`、`PreviewDisplay`、`PreviewFont`、`Restore`。缺 2 要用到的提示先别删。
- 文档：`docs/architecture/rust-rewrite/settings-menu.md`、`shell-framework.md` 等提到旧窗的段落。

## 六、要补的任务（按影响排，路径互不重叠）

「动长相」写「要」的，先把样子给用户定，再动手。新窗长相是用户一步步定的。

| 编号 | 做什么 | 路径 | 算完的标准 | 动长相 |
|---|---|---|---|---|
| A | 直接跳转补齐（缺 2，先和在做的会话对） | `S/fresh/place.rs`、`S/fresh/trail.rs` | 已卸载转市场并提示；默认处理者转对页；看不见的项有提示 | **要**：两种提示长什么样 |
| B | 快捷键按原值保存（缺 3） | `S/fresh/topics.rs`、`S/fresh/known.rs`、新文件 `S/fresh/command_keys.rs` | 插件换了、别处改过、正忙时不覆盖，并说原因 | **要**：提示和不可改的行怎么显示 |
| C | 「去快捷键」和半填值（缺 4、6） | `S/fresh/changes.rs` | 按钮能指到那条命令；先实测哪些页会丢值，会丢的补存 | **要**：指到命令时怎么点亮；补存不用 |
| D | 桌面组件来源核对（缺 5） | `S/fresh/kept.rs` | 加卡、删卡时插件变了会报冲突 | 不（用现有存盘失败提示） |
| E | 入口换新窗（缺 1，A 之后） | `H/settings.rs`、`H/app.rs`、`H/app/`、`H/plugins/widget_target/`、`H/menu/mac/` | 第三节每个入口开新窗并落到对应页；开窗途中的请求不丢。换完给用户看 | 不 |
| F | 不带岛、没内核时拍图检查（E 之后） | `S/../examples/fresh/`，有问题才改 `S/fresh/home/` | 首页、插件页、故障排查三张图看过 | 拍图不动；要改首页样子则**要** |
| G | 搬迁第四节的代码（A–D 合入后） | `S/` 内纯搬迁 | 新窗和 `desk/` 里没有 `crate::window::` | 不 |
| H | 搬测试（G 之后，删窗之前） | `S/tests/` | 第七节三类处理完 | 不 |
| I | 删旧窗（用户看过、H 之后） | `S/window/`、第五节各项 | 编译和 clippy 无错，没有 `SettingsWindow` | 不 |

下面两个问题答「要做」的话，也**要**先定样子。

## 七、旧窗测试分三类

分法：「改测新窗」要开窗才能测；「不开窗测」直接测读写或搜索逻辑；「删」只查旧界面。没列到的测试本来就不开窗，不用改。新窗已能用 `Told` 假数据开起来测（`S/fresh/general/tests.rs:24-36`）。

先做一件：`has`、`press`、`nodes`、`wait` 这几个公共帮手现在写在 `S/tests/window.rs` 里，十几个文件在用。删它之前挪到 `S/tests/screen.rs`。

| 文件（`S/tests/`） | 改测新窗 | 不开窗测 | 删 |
|---|---|---|---|
| `live.rs` | 插件设置存回插件；关窗前最后一改、打到一半的字都存上（对应缺 6）；开关带出和收起子项 | 搜索不收录设置的值 | 搜索结果里拨开关 |
| `shop.rs` | 装和更新、市场开关和按钮、换签名按两次、进度和失败、已装页更新、没市场时的说明 | `a_picture_that_is_not_one_is_left_out` 原样留 | 无 |
| `navigation.rs` | 搬过家的键落到对的页、已卸载插件不开别人的页（两条都要缺 2 做完） | `seven_landings…` 只留旧名别名那半 | `old_requests_are_taken_once…`、`compact_navigation…`；`GROUPS` 那几行 |
| `window.rs` | 不认识的页名回首页、开关立即生效并进「改过的」、旧文件备份提示、存不上的提示、只显示选中插件的项、窄窗回插件列表、搜索开到插件、没可调项的插件、插件页空态、开关插件、卸载要确认、方向键选结果、Esc 先退搜索再关窗、外观和岛分开存、搜到的插件不重排 | 中英文都搜得到 | 从概览开始、概览点名坏插件、记窗口位置、窄窗每页够得着 |
| `desktop.rs` | 两条拖动保留、一条「认不出插件来源就不覆盖」（对应缺 5） | 无 | 无 |
| `deputy.rs` | 失效提示、选和关、拒绝后读回、按代理分别选、手机放行 | 无 | 无 |
| `trouble.rs` | 其余 11 条开窗测试（含最窄窗版面） | 中英文搜得到排查各部分 | 无 |
| `permissions.rs` | 开窗的 6 条 | 无 | 无 |
| `startup.rs` | 开窗的 4 条 | 无 | 无 |
| `proxy.rs` | 保存后才生效、换页丢掉没保存的 | 无 | 无 |
| `mac.rs` | 打开悬停震动后出强度、动画页有切桌面开关 | 无 | 无 |
| `language.rs` | 选语言和改回、开着窗换语言 | 无 | 无 |
| `tray.rs` | 托盘设置搜得到、改得了 | 无 | 无 |
| `keys.rs` | 快捷键空出来后提示消失 | 无 | 无 |
| `island.rs` | 清掉翻页键后显示实际在用的键 | 无 | 无 |
| `menu.rs` | 窗口菜单动作、页面上方的短提示（新窗只有卸载用到，没有同类就删） | 无 | 标题避开窗口按钮 |
| `place.rs` | 无 | 无 | 整个文件，连同 `Source::place` |

`S/window/*/tests` 这次没逐个看。里面有查读写的（`command_keys`、`desktop_write`、`plugin_patch`、`island_write`、`language_write`、`login_write`），删之前要对一遍 `S/desk/` 有没有同样的测试；前两组跟着 B、D 走。

## 要用户拿主意的

1. 插件页要不要像旧窗那样，连「已就绪」的依赖服务也列出来。现在只列有问题的。
2. 搜索结果里直接拨开关，新窗没有。按不做写的，要的话另开任务。
