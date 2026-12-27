---
status: active
last_reviewed: 2026-12-25
---

# 岛的行为：新旧对照表

- 范围：岛开合、窗口和层级、大小、页面、收起条、贴边和全屏、多屏和位置、动效、无障碍、多语言。对应 [shell.md](../shell.md) 的 1、1b、2、4、9、10、11、12 节。外观主题、托盘、设置窗口、引导不在这里，侧边翼见 [side-wing.md](side-wing.md)。
- 新版先对着 `45ab304c6` 的代码写，后来补上的对着 `20c716fe8`。没上真机的写明了。
- **「没接上」**：规则在 `shell/core` 或 `shell/native` 里写好了，多数还有测试，但界面或主程序没用到，用户现在用不上。[core/CHECKLIST.md](/src/fuyu/app/shell/core/CHECKLIST.md) 里的「搬了」只说明规则搬了。
- 「故意不一样」都写了哪份文档定的。没找到依据的放「拿不准」或「漏了」。
- 托盘卡和贴图窗不在这几节里，表里没有它们的行。
- 旧版依据的写法：「§1」是 shell.md 第 1 节，后面跟小标题、设置名或提交号，原文不重抄。「岛.md」「收起条.md」「动效.md」「面板.md」是旧版仓库 `docs/design/` 里的 island、collapsed-bar、motion、panel-layout 四份。
- 路径缩写：`core/` 是 `src/fuyu/app/shell/core/src/`，`ui/` 是 `src/fuyu/app/shell/ui/src/`，`native/` 是 `src/fuyu/app/shell/native/src/`，`main/` 是 `src/fuyu/app/fuyu/src/`。`core/CHECKLIST.md` 在 `src/fuyu/app/shell/core/` 下。`shell-framework.md`、`features.md`、`prd.md`、`mac-queue.md` 在上一层目录。
- 一行里几件事归类不同的已经拆开；补好一条就改它的归类，并从最后那张表里划掉。

## 数一数

| 节 | 已一样 | 故意不一样 | 没接上 | 漏了 | 不归岛 | 拿不准 | 在做 | 合计 |
|---|---|---|---|---|---|---|---|---|
| 1. 窗口、层级、入口 | 8 | 2 | 2 | 6 | 3 | 3 | 0 | 24 |
| 2. 悬停、展开、收起 | 19 | 2 | 1 | 2 | 0 | 3 | 0 | 27 |
| 3. 键盘焦点 | 7 | 0 | 0 | 0 | 0 | 1 | 0 | 8 |
| 4. 谁能占岛 | 6 | 2 | 3 | 2 | 0 | 0 | 0 | 13 |
| 5. 页面 | 17 | 1 | 3 | 0 | 0 | 3 | 0 | 24 |
| 6. 大小 | 5 | 1 | 3 | 2 | 0 | 1 | 0 | 12 |
| 7. 收起条 | 7 | 1 | 4 | 1 | 1 | 3 | 0 | 17 |
| 8. 贴边和全屏 | 18 | 0 | 4 | 2 | 1 | 1 | 0 | 26 |
| 9. 多屏和位置 | 9 | 1 | 4 | 3 | 0 | 0 | 0 | 17 |
| 10. 动效 | 7 | 1 | 1 | 1 | 1 | 1 | 0 | 12 |
| 11. 无障碍和语言 | 6 | 1 | 0 | 1 | 2 | 2 | 0 | 12 |
| **合计** | **109** | **12** | **25** | **20** | **8** | **18** | **0** | **192** |

## 1. 窗口、层级、入口

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| A1 | 收起条置顶、不进任务栏；岛以外的地方点得到下面的窗口。§1 平常 | 已一样 | `ui/window.rs` 的 `options`、`ui/island/mod.rs` 的 `cut_window`。测试 `the_window_is_cut_to_what_is_drawn`、`the_window_is_cut_to_the_outline_and_the_gaps_let_clicks_through` |
| A2 | 启动、显示、弹消息不抢焦点。§1 点击和焦点 | 已一样 | `ui/window.rs` 的 `options` 写 `focus: false`，`native/win/panel.rs` 不激活。测试 `an_adopted_window_never_takes_the_front_by_a_click` |
| A3 | 置顶丢了自己补，60 秒最多 5 次。§1 层级 | 已一样 | `native/rules/topmost.rs`。测试 `a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone` |
| A4 | 开始菜单、输入法、右键菜单盖上来时不去抢。岛.md「别的置顶窗口盖住岛时拉回最前」 | 已一样 | `native/rules/topmost.rs`。测试 `system_shell_surfaces_are_never_pushed_under_the_island`、`windows_nobody_sees_our_own_and_those_that_let_clicks_through_do_not_count` |
| A5 | 有第三方顶栏时，岛能贴最顶并保持在它上面。§1 层级 | 没接上 | 规则和测试在 `native/rules/topmost.rs`（`popup_filter_only_allows_opaque_top_bars_when_island_sits_over_top_bar`）；`ui/window.rs` 的 `hold_top` 这个参数写死 `false`，也没有「压在顶部栏上」的设置 |
| A6 | 层级快捷键：退到窗口后面前先说一声，再按回来，托盘也能叫回。§1 层级 | 没接上 | `native/win/panel.rs` 的 `topmost` 没人调；没有快捷键、提示和「在后面」这个状态 |
| A7 | 全局快捷键展开和收起岛。§1 设置项 `islandExpandShortcut` | 漏了 | `ui/island/events.rs` 的 `toggle` 只有收起条手势在用，主程序没登记快捷键 |
| A8 | 岛能整个关掉，后台照跑；关着时能临时叫出来，用完自己关。§1 看得到的行为、入口 | 漏了 | 没有总开关、临时叫出和 `FUYU_START_WITHOUT_ISLAND` |
| A9 | 岛开着时再次打开浮屿，岛出来。§1 数据和接口 | 已一样 | `main/app.rs` 的 `hear` 收到 `Event::Handed` 就展开岛。旧版是「显示」，新版直接展开 |
| A10 | `fuyu://` 链接能打开对应的页。§1 数据和接口 | 漏了 | `main/app.rs` 的 `wanted` 只写一行日志 |
| A11 | 岛看不见的原因写进 `island-visibility.log`。§1 入口 | 漏了 | 没有这份日志，抢置顶的记录在总日志里 |
| A12 | Windows 上关岛窗口（Alt+F4）就退出整个程序。§2 Windows 和 Mac 不一样 | 已一样 | `main/goodbye.rs` 的 `ending`。测试 `closing_the_window_quits` |
| A13 | 隐藏时也能先摆好。`shell-framework.md`「九」从 `d4b918041` 改写来的 | 已一样 | `ui/window.rs` 的 `open` 先 `sit` 再 `show` |
| A14 | 网页崩了重载、白屏恢复、兼容渲染、WebView2 主进程没了。§2 看得到的行为 | 故意不一样 | 没有网页了，`shell-framework.md`「九」写明划掉 |
| A15 | 窗口 label 和 `?window=` 是对外契约。§2 数据和接口 | 故意不一样 | 同上，「九」写明划掉 |
| A16 | 普通文字不能选中，第一下点击就有效。§2 | 已一样 | 文字默认不能选，要 `selectable` 才行；点击不激活窗口也收得到。测试 `an_adopted_window_never_takes_the_front_by_a_click` |
| A17 | 显示中断、换显卡驱动后岛要重新画出来（「九」换上来的一条） | 拿不准 | 代码里没有专门处理，靠 GPUI。要在真机上换驱动、远程桌面、锁屏各试一次 |
| A18 | 不跟 Windows 的「文本大小」放大。§2 | 拿不准 | 没找到读这个系统值的代码，应该不跟。要真机把文本大小调到 150% 看一眼 |
| A19 | 启动中就来的打开请求先排着，不丢。§1 页面还没准备好 | 拿不准 | 同一个进程，事件进 `main/app.rs` 的队列，岛开好才开始取；插件的页还没到时跳页会不会落空，要在启动时连着点试 |
| A20 | Mac 的应用菜单和误按 ⌘Q。`shell-framework.md`「二、岛的框架拆成 13 块」 | 漏了 | `native/mac/` 里没有菜单和 ⌘Q 拦截；同一份文件「七、先后」写的是 M1 |
| A21 | 普通、智能、省电三档。§1 设置项 `powerMode` | 漏了 | 没有这个设置，岛的动画和检测都不看它 |
| A22 | 开机自启、长路径、重装保留自启、公共控件库。§2 必须保住的规则 | 不归岛 | 归 `src/fuyu/app/system/integration/` 和 `src/fuyu/app/packaging/` |
| A23 | 钥匙串不卡主线程、锁里不等主线程、缓存有上限、图标不泄漏。§2 必须保住的规则 | 不归岛 | 归 `src/fuyu/app/system/` 各包 |
| A24 | 剪贴板、翻译窗口多久销毁，Mac 上盖全屏。§2 | 不归岛 | 归弹窗底座 `ui/popup/` 和 `main/plugins/popups.rs`，规则在各插件的清单 |

## 2. 悬停、展开、收起

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| B1 | 新装是悬停展开、移开收起，两个等待都是 0。§1 设置项 | 已一样 | `core/settings.rs` 的 `Default`。测试 `a_new_install_opens_on_hover_and_closes_on_leave`、`hovering_opens_the_island_and_leaving_closes_it` |
| B2 | 停满时间才展开，提前移开就取消。§1 悬停 | 已一样 | `core/open/session.rs`。测试 `a_delay_is_waited_out_and_leaving_early_cancels_it` |
| B3 | 悬停刚展开 0.5 秒内的那一下点击不收起，只护一次。§1 点击和焦点 | 已一样 | `core/open/blank.rs`。测试 `the_click_right_after_a_hover_open_keeps_it_open`、`only_the_first_click_after_a_hover_open_is_kept_from_collapsing` |
| B4 | 快速连点，每一下都切换。§1 | 已一样 | `core/open/session.rs`。测试 `every_quick_click_toggles_and_drops_what_was_pending` |
| B5 | 三种收起方式，每页能单独选。§1 设置项 | 已一样 | `core/open/collapse.rs`。测试 `closing_by_hand_only_shows_a_button_and_ignores_the_rest`、`a_page_can_have_its_own_way_to_close` |
| B6 | 选「点岛外才收」时，悬停打开的移开照样收。§1 悬停和收起 | 已一样 | `core/open/collapse.rs` 的 `on_leave`。测试 `leaving_the_panel_closes_it_by_mode_and_by_how_it_was_opened` |
| B7 | 面板变窄、鼠标没动，不算移出。§1 | 已一样 | `core/open/linger.rs`。测试 `a_page_that_is_smaller_does_not_push_the_pointer_out` |
| B8 | 读不到鼠标按「不在岛上」；藏起来补一次离开。§1 | 已一样 | `ui/window.rs` 的 `show`、`ui/island/look.rs` 的 `watch_window_edge`。测试 `hiding_the_window_counts_as_leaving` |
| B9 | 开合滑动中一直算悬停。§1 `acce903a8` | 已一样 | 新版窗口不动，只动形状，按画出来的形状判断。测试 `a_key_press_does_not_look_like_the_pointer_leaving`、`collapsing_or_leaving_the_window_drops_the_hold` |
| B10 | 页头空白处点一下收起，点插件页里不收。§1 | 已一样 | `ui/panel.rs` 的 `header`、`ui/island/events.rs` 的 `header_clicked` |
| B11 | 延时是 0 也先看鼠标是不是停在按钮上。§1 `1d5367a3e` | 已一样 | `ui/island/aiming.rs`。只有点了不开页的项目、铃铛和「+N」会拦，而且要压在它那一竖条上才拦，移开马上展开。旧版「朝按钮去先等 220 毫秒」只管消息上的操作按钮和小贴士，新版条上没有这两样，所以不接（接过一次，那时铃铛默认显示，整条岛都变慢）。测试 `the_bell_only_holds_the_island_back_while_the_pointer_is_on_it`、`a_button_on_the_bar_can_be_reached_and_the_rest_of_the_bar_still_opens` |
| B12 | 有消息横幅时悬停不展开。§1 `802a4f154` | 已一样 | `ui/island/events.rs` 的 `pointer`。测试 `the_pointer_keeps_a_banner_and_does_not_open_the_island` |
| B13 | 上一条里，插件消息自己带按钮的除外（照样能悬停展开）。§1 | 拿不准 | 新版一律不展开。横幅现在长在岛自己身上，除外可能没意义了，要定一下 |
| B14 | 悬停预览层，每 4 秒轮换。§1 悬停；岛.md「悬停预览层与页头滚轮切页」 | 已一样 | `core/bar/peek.rs`、`ui/peek.rs`、`ui/island/peek.rs`、`settings/src/island/peek.rs`、`main/plugins/hovers.rs`。单双卡、4 秒轮换（停在卡面上暂停）、指着收起条项目跟卡片、加急限时、空态概览/时钟/隐藏和继续停留自动展开都已接通；按插件隐藏和排先后等设置页传入 `Point::Hover` 清单后再补控件。测试 `ui::tests::peek`、`app-fuyu` 的 `hovered::` |
| B15 | 页里正在编辑、翻译有内容时不收。§1 `a9031940d` | 已一样 | 插件说「正在用」时，`main/plugins/asked.rs` 调 `hold_page`；首页在编辑时 `main/plugins/pages.rs` 也调。测试 `a_page_can_ask_to_stay_open` |
| B16 | 自动弹出的卡，鼠标停着最多再留 30 秒。§1 | 已一样 | `core/arbiter/banner.rs`。测试 `the_pointer_holds_a_banner_for_a_limited_time` |
| B17 | 点自动弹出的卡片旁边，卡片收回。§1 `a3a2f0490` | 已一样 | `ui/island/events.rs` 的 `pressed_outside`。等你处理的横幅不收。测试 `a_press_beside_a_card_puts_it_away_without_counting_against_the_plugin` |
| B18 | 开着菜单时点空白、按 Esc 先只关菜单；岛收起时弹层一起关。§1、§11 | 拿不准 | `app_kit` 的弹层自己收 Esc；`ui/island/input.rs` 和 `ui/island/events.rs` 的 `header_clicked` 都当作「没有弹层」。要在插件页里开个下拉，点页头、按 Esc、移开各试一次 |
| B19 | 收起后把整个岛窗口重画一遍，擦掉旧像素。§1 C343 | 拿不准 | 那是网页窗口的毛病。GPUI 有没有，要在 150% 缩放的真机上连着开合看右边和下边 |
| B20 | 小贴士，共 7 条。§1 | 漏了 | 没有 |
| B21 | 闲置变淡，变淡后点得穿，靠近恢复。§1 | 故意不一样 | 变淡、有事就恢复都一样：`core/open/dim.rs`、`ui/island/dim.rs`，设置在外观页。不做点穿（总管 2026-12-25 定）：鼠标一移上去就恢复，岛的窗口照常接鼠标，不用一直查鼠标在哪。鼠标本来就停在岛上没动时，点下去会点到岛。测试 `ui/tests/dim.rs` |
| B22 | 鼠标进岛时触控板轻震（Mac）。§1 | 没接上 | 规则在 `core/open/haptic.rs`；没有设置，`native/` 也没有震的那一下 |
| B23 | 没装插件时，空岛打招呼并带进引导。§1 没内容 | 漏了 | `ui/panel.rs` 的 `body` 只写「还没有插件」，没有按钮 |
| B24 | 插件宿主出错时显示宿主错误。§1 没内容 | 故意不一样 | `shell-framework.md`「九」改写成哪个插件坏了写在哪一块。测试 `a_page_whose_plugin_is_not_there_says_so_and_can_be_retried` |
| B25 | 坏掉的页点「再试一次」要有用（「九」改写后的那条） | 已一样 | `ui/panel.rs` 发 `Deed::Retry`，`main/plugins/bridge.rs` 的 `told` 会把插件重新开起来 |
| B26 | 文件拖到岛上，放下或移开后提示都消失。§1 `6a52ee730` | 已一样 | `ui/island/files.rs`。测试 `files_do_nothing_while_nobody_takes_them` |
| B27 | 文件放到岛上能交给插件。岛.md 没写，规则在 `core/CHECKLIST.md`「拖文件进岛」 | 已一样 | 清单里 `island.page/v2` 那条写 `takes_files = true` 的页接文件。收起时拖上来翻到那一页，松在哪都交给那一页收文件的列表；开着的页里有收文件的列表或收图的多行框就留在那一页。「拖入文件时自动展开」能关。接线在 `main/plugins/takes.rs`。测试 `ui::tests::files`、`app-fuyu` 的 `files::` 四条 |

## 3. 键盘焦点

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| C1 | 点开面板才拿焦点，收起还回去。岛.md「点击不抢焦点」 | 已一样 | `ui/island/events.rs` 的 `open_at`、`closed` |
| C2 | 只是悬停，默认不拿键盘焦点（`hoverTakesKeyboard` 默认关）。§1 设置项；岛.md「顶边贴合」 | 已一样 | `core/settings.rs` 的 `hover_takes_keyboard`，默认关；点一下面板里面才拿 |
| C3 | 借焦点时不合成 Alt 键，鼠标按着时不换。§1 | 已一样 | `native/win/panel.rs` 的 `take_keyboard` |
| C4 | 还焦点时跳过最小化的窗口。§1 | 已一样 | `native/rules/focus.rs`。测试 `foreground_goes_back_only_to_a_visible_window_that_is_not_minimized` |
| C5 | 快捷键打开拿到的焦点，不被悬停逻辑还掉。§1 | 已一样 | `native/rules/focus.rs`。测试 `asking_for_the_keyboard_outlives_the_hover_that_came_first` |
| C6 | 拿不到焦点隔一会儿再试。岛.md「点击不抢焦点」 | 已一样 | `core/open/focus.rs` 的 `Retry`。测试 `the_keyboard_is_asked_for_again_until_it_comes_or_the_tries_run_out` |
| C7 | 收起的岛有焦点时，按 ↓ 或回车展开。岛.md「翻页箭头和方向键」 | 已一样 | `ui/island/input.rs` 的 `key_down`。测试 `the_closed_island_can_be_opened_with_the_keyboard` |
| C8 | Mac 上打中文前临时激活浮屿。`shell-framework.md`「二、岛的框架拆成 13 块」 | 拿不准 | `native/mac/panel.rs` 只让面板变成键盘窗口，没有临时激活。要真机打字，见 `mac-queue.md` |

## 4. 谁能占岛

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| D1 | 横幅停几秒、一个插件能打断几次。§1 设置项 `messageNotice` | 故意不一样 | `shell-framework.md`「三、谁能占岛：一套仲裁」：默认 5 秒、最长 15 秒，10 分钟 3 次。`core/arbiter/`。测试 `a_banner_stays_at_most_fifteen_seconds` |
| D2 | 消息能选一行预览、横幅、展开面板三种。§1 `messageNotice`、`messagePanelSeconds`；收起条.md「新消息展开面板（C11，2026-11-09）」 | 漏了 | 只有横幅一种，没有设置 |
| D3 | 有待办、AI 会话、消息、音乐时不贴边，四个开关。§4 `autoTuckHold*` | 故意不一样 | `shell-framework.md`「二、岛的框架拆成 13 块」改成插件自己说「别收」，设置里留一个总开关「插件有事时先不收」。测试 `it_goes_away_when_left_alone_unless_a_plugin_has_something_going_on`、`the_busy_wait_switch_appears_only_for_idle_tucking` |
| D4 | 插件说了「有事，别收」真的不收（上一条改写后的） | 已一样 | `core/arbiter/desk.rs` 记有事的插件（不限时、勿扰照记），`core/settings/tuck.rs` 的 `TuckSettings.waits`（默认开，设置页在「闲置多久后隐藏」下），`main/plugins/pages.rs` 把 `News::Stay` 转给 `Island::set_busy`。测试 `busy_plugins_are_remembered_without_a_time_limit_through_quiet_and_until_they_stop`、`it_waits_for_busy_plugins_by_default_and_reads_an_older_file_the_same_way`、`a_busy_plugin_holds_off_idle_tucking_until_it_finishes_stops_or_waiting_is_switched_off`、`stay_keeps_the_island_from_tucking_while_a_plugin_is_busy` |
| D5 | 插件叫岛开页，要过次数和勿扰这一关。`shell-framework.md`「三、谁能占岛：一套仲裁」 | 已一样 | `main/plugins/asked.rs` 走 `ui/island/events.rs` 的 `jump`，次数和勿扰都管得到 |
| D6 | 用户排先后、按插件关提醒、恢复被降级的插件。同上 | 没接上 | `ui/island/events.rs` 的 `set_wishes`、`restore_plugin` 主程序没人调 |
| D7 | 手动暂停提醒；收起条上的勿扰按钮（`collapsedShowQuietButton` 默认开）。§1b 设置项 | 没接上 | `ui/island/events.rs` 的 `set_quiet` 主程序没人调；按钮没有 |
| D8 | 审批卡能用快捷键答。`features.md` 里「审批和提问」那行，排在第 2 批 | 已一样 | `main/card_keys.rs` 只在卡露着时占用快捷键，换卡就换，卡没了全部交还 |
| D9 | 长卡片翻到底才能点的按钮，翻到底就能点。新版自己的规矩，见 `core/open/reading.rs` | 已一样 | `ui/island/reading.rs` 报，`main/ring.rs` 转 `banner_read` |
| D10 | 条中间那行字、呼吸灯、整岛染色、两侧短提示谁先谁后。收起条.md「文字的先后（C139.4，2026-11-22，#1053）」 | 没接上 | `core/arbiter/slot.rs`、`core/arbiter/gate.rs` 没人用；界面也没有这几样 |
| D11 | 刘海下滑出的那一行，停 4 秒。§1b 收起条 | 已一样 | `ui/island/lines.rs`，`main/plugins/placed.rs` 调 `set_lines`。没在带刘海的 Mac 上看过 |
| D12 | 新消息到时岛边双闪一下（`noticePulse` 默认开）。§10 | 漏了 | 没有 |
| D13 | 点横幅本身打开对应内容或插件第一页，系统通知点正文走同一规则；审批和提问只打开不收走。新版 `fuyu_view::Banner.on` 与系统通知 | 已一样 | `ui/banner.rs`、`ui/island/banners.rs` 的 `open_banner` 与 `toast_pressed`，`main/plugins/bridge.rs` 接 `ToastOpened`，`main/ring.rs` 处理主程序自己的横幅。测试 `pressing_a_banner_runs_its_action_or_opens_its_page_and_closes_it`、`buttons_controls_and_dragging_do_not_open_the_banner`、`a_banner_that_waits_for_an_answer_opens_without_closing`、`a_banner_with_nowhere_to_go_is_not_a_button`、`the_keyboard_opens_a_focused_banner`、`a_toast_and_a_banner_deliver_the_same_action_even_after_leaving_the_queue`、`a_banner_with_its_own_action_keeps_it_and_otherwise_remembers_the_first_page`、`pressing_a_plugin_banner_or_its_toast_acts_or_opens_its_page` |

## 5. 页面

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| E1 | 一次一页；能从上次那页、首页、指定页开始。§1 展开 | 已一样 | `core/pages/start.rs`。测试 `it_opens_where_it_was_left_and_forgets_a_page_that_is_gone` |
| E2 | 重开浮屿后还记得上次那页（`fuyu-last-page`）。§1b | 已一样 | `main/ring.rs` 收到 `Deed::LastPage` 就存，`main/app.rs` 开窗时调 `remember_last_page` |
| E3 | 「当前活动」开头：按收起条正在显示的东西选页。§1b `expandStartPage` | 已一样 | `ui/island/events.rs` 的 `live_page`。测试 `what_is_going_on_decides_the_page_when_asked_to` |
| E4 | 新装第一次展开落在首页。§1b 页面 | 已一样 | `core/pages/start.rs`。测试 `the_start_page_follows_the_setting_and_an_urgent_page_wins` |
| E5 | 页签、快捷键、数字键的次序一致。§1b 页面 | 已一样 | `core/pages/book.rs`。测试 `tabs_arrows_and_shortcuts_turn_the_page`、`the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages` |
| E6 | 页能排序、隐藏、改名、换图标、放到左右侧。§1b `fuyu-island-pages` | 没接上 | 规则在 `core/pages/layout.rs`；次序和隐藏岛会照着读，改名、图标、左右侧没用上；设置窗口没有这一页 |
| E7 | 两侧翻页箭头，只有一页时没有。岛.md「翻页箭头和方向键」 | 已一样 | `ui/panel.rs` 的 `arrow`。测试 `one_page_alone_has_nothing_beside_it` |
| E8 | ← → 翻页，↑ 先回顶部再收起；有字的输入框不抢。同上 | 已一样 | `ui/island/input.rs`。测试 `arrows_stay_in_a_filled_text_box_and_leave_an_empty_one`、`the_up_key_first_goes_back_to_the_top_of_the_page` |
| E9 | 按 ↑ 回顶部是滚过去的。同上 | 拿不准 | 新版一下子到，只写在 `core/CHECKLIST.md`「开合和分页：和旧版逐条对过」，没写为什么。要定是补还是就这样 |
| E10 | Tab 也能换页。同上 | 故意不一样 | `core/CHECKLIST.md`「第二遍补上的」：Tab 用来走到下一个控件，换页用方向键、Alt 加数字、Ctrl+Tab |
| E11 | 触控板横滑翻页，惯性过后还能再滑。§1b 页面 | 已一样 | `core/pages/swipe.rs`。测试 `a_second_swipe_turns_again_while_the_first_ones_momentum_dies_out` |
| E12 | 悬停页签切页，要停 120 毫秒、不来回跳。§1b 页面 | 没接上 | `core/pages/hover.rs` 的 `HoverGate` 没人用；默认关，设置里也不给选 |
| E13 | 在页头滚滚轮切页。§1b `wheelSwitchPage` | 没接上 | `core/pages/wheel.rs` 没人用；默认关，设置里也不给选 |
| E14 | 页签放不下时收进「更多」。§1b 测试 `header-tab-fit` | 已一样 | `ui/tabs.rs` 接了 `core/pages/header.rs`。测试在 `ui/tests/header.rs` |
| E15 | 页头上插件自己的按钮。`shell-framework.md`「四、接入点」 | 已一样 | `ui/island/headers.rs`、`main/plugins/headers.rs`，`main/ring.rs` 两头转 |
| E16 | 页头的设置按钮能打开设置。岛.md「灵动岛视觉规范（2026-11-06）」 | 已一样 | `ui/panel.rs` 叫 `settings_wanted`，`main/ring.rs` 打开设置窗口 |
| E17 | 页签高亮滑到新页。§10 `pageSwitchIndicator` 默认 `slide` | 已一样 | `ui/tabs.rs`。旧版另有「拉伸」「直接跳」两种，并进下面「换页效果」那条 |
| E18 | 换页默认只淡入。§10 | 已一样 | `ui/panel.rs` 的 `body` |
| E19 | 换页效果 7 种、快慢、指示条样式。§10 | 拿不准 | `prd.md`「变差或没有的」写「M0 试完，告诉你留得下哪几种」，没找到结论。要先有结论 |
| E20 | 图标按钮停 0.4 秒出名字。岛.md「图标按钮的悬停名称（2026-11-13）」 | 拿不准 | 新版 `src/fuyu/app/kit/src/theme/motion.rs` 的 `tooltip` 是 0.5 秒，没找到为什么 |
| E21 | 插件还没起来时，先显示加载中。§1b 收起条 | 已一样 | `ui/panel.rs` 的 `body`（`Standing::Starting`）。只说页；收起条上的项目见下面 |
| E22 | 面板里看不到滚动条，内容在页里滚。面板.md「视觉约束：零原生滚动条」 | 已一样 | `ui/panel.rs` 的 `body` 只滚不画条 |
| E23 | 面板宽度对首页也生效，组件整体缩放。§1b `d8682ac45` | 已一样 | `ui/board/` 按面板宽度算格子，组件整体缩放；面板太矮时格子不缩到 0.85 以下，列数铺满宽度，滚轮先上下滚、到底再翻页（同旧版 `3acfaf543`），测试 `a_low_board_scrolls_down_before_it_turns_the_page`；`main/plugins/home.rs` 把它放进首页 |
| E24 | 首页组件的编辑、拖动、出场动效。岛.md「Fuyu 面板的调整布局（2026-11-20）」 | 已一样 | `ui/board/`。出场只有淡入，其余照「有字只淡入淡出」去掉。右键菜单只在岛里展开，放不下就滚动，测试 `a_menu_stays_inside_the_island` |

## 6. 大小

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| F1 | 面板默认 800×320。§1b 设置项 | 已一样 | `core/settings.rs` 的 `Default` |
| F2 | 待办、日历等 7 页各有默认高。§1b 看得到的行为 | 故意不一样 | `shell-framework.md`「二、岛的框架拆成 13 块」：由插件声明。测试 `the_panel_follows_the_height_a_page_asks_for_and_stays_on_the_screen` |
| F3 | 每页记自己的宽高。§1b `pageSizes` | 没接上 | `ui/island/mod.rs` 的 `panel_size` 会读，没有地方写。设置里的「所有页一样大」因此也看不出区别 |
| F4 | 拖边、拉环、右键「调整大小」。§1b；岛.md「四合一改尺寸」 | 没接上 | 规则在 `core/place/resize.rs`，`ui` 没做 |
| F5 | 面板能拉到屏幕那么大（宽 7680、高 4320 封顶）。§1b `panelWidth` | 已一样 | `ui/window.rs` 的 `needed`：窗口跟着设置里最大的面板开，屏幕封顶。还没在真机上看 |
| F6 | 收起条按屏宽占比，最多铺满。§1b `collapsedStripPercent` | 已一样 | 同上，选「占屏幕宽度」时窗口开到屏幕那么宽。还没在真机上看 |
| F7 | 收起、展开两个缩放。§1b `collapsedScale`、`expandedScale` | 漏了 | 没有设置，`panel_size` 写死 1.0 |
| F8 | 收起条宽度三种方式、微调、厚薄。§1b | 已一样 | `core/bar/width.rs`、`core/bar/plan.rs`。测试 `a_fixed_width_does_not_follow_the_content`、`the_width_setting_moves_the_whole_range_and_alignment_stays_inside_it` |
| F9 | 最宽的面板给顶部倒角留位置。§9 `3f087d153` | 已一样 | `ui/window.rs` 的 `room`、`ui/outline.rs`。测试 `the_outline_is_centred_and_its_corners_never_cross` |
| F10 | 收起条的圆角是面板的 22/30。岛.md「顶边贴合」 | 拿不准 | 新版 `ui/island/mod.rs` 的 `aim` 直接用面板圆角，封顶半个条高：默认 19，旧版 17.6。没找到为什么 |
| F11 | 贴边圆角能调，默认 8。岛.md「顶边贴合」 | 漏了 | `ui/outline.rs` 的 `SHOULDER` 写死 12，没有设置 |
| F12 | 方圆角（默认）和普通圆角。同上 | 没接上 | 判断点击的规则在 `core/place/hit.rs`；`ui/outline.rs` 只画普通圆角 |

## 7. 收起条

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| G1 | 左中右三区，放不下的按次序收进「+N」。§1b | 已一样 | `core/bar/plan.rs`、`ui/bar.rs` 的 `measured_plan`。测试 `what_does_not_fit_on_the_bar_is_counted` |
| G2 | 先画、再量、再改，两头对账。§1b `9cbe21cbb` | 故意不一样 | `shell-framework.md`「二、岛的框架拆成 13 块」：收起条一趟算完 |
| G3 | 停在或点「+N」，列出收起来的项目，点一项打开它的页。收起条.md「刘海两翼放不下：收进「+N」（C139.2，2026-11-19）」 | 已一样 | `ui/island/more.rs`：点开是一张小卡；只认点，不认悬停。测试 `what_did_not_fit_is_listed_and_a_line_of_it_opens_its_page` |
| G4 | 点条上的项目打开它的页。§1b | 已一样 | `ui/island/events.rs` 的 `trail_pressed`。测试 `an_item_on_the_bar_opens_the_page_it_belongs_to` |
| G5 | 右键收起的岛，勾选显示哪些项目。收起条.md「右键收起的岛：勾选清单（C139.1，2026-11-19）」 | 没接上 | `core/bar/menu.rs` 的 `menu_rows` 没人用；`ui/island/look.rs` 没接右键 |
| G6 | 双击、中键、滚轮能设动作，滚轮 220 毫秒只算一次。§1b | 已一样 | `ui/island/gestures.rs`。测试 `a_double_click_does_what_was_chosen_and_does_not_open_the_island`、`the_wheel_ignores_a_tremble_and_does_not_repeat_at_once` |
| G7 | 手势能选播放、切歌、音量、截图、搜索、插件命令。§1b | 没接上 | `main/ring.rs` 收到「插件命令」会执行，其余几种（播放、切歌、音量、截图、搜索）只写一行日志；设置里也只给「什么都不做」和「展开或收起」 |
| G8 | 有字时，居中项目让开还是并存。§1b `collapsedCenterConflict` | 没接上 | `core/bar/center.rs` 没人用；条中间还没有字，先不急 |
| G9 | 岛屿名称、折叠文字两个开关，文字靠左还是居中。§1b `showTitle`、`showCollapsedText`、`collapsedTextAlign` | 已一样 | `IslandSettings` 的 `shows_name`、`shows_text`、`text_align`，`ui/bar.rs` 照着画。会显示文字的项目紧跟在左侧项目后面，只有图标、进度、时间的留在各自那侧；选居中时，这些文字放到两侧项目之间。用户自己摆过位置的、插件写了 `center` 的不动。刘海屏不画名字，文字也不挪。测试 `ui/tests/bar.rs` |
| G10 | 收起的岛本身不弹名称。§1b `95584e6ef` | 已一样 | `ui/bar.rs` 不挂提示 |
| G11 | 条上没内容时剩一个状态灯。§1b | 拿不准 | `ui/bar.rs` 画一个灰点。旧版的水母灯归哪个插件，要先定 |
| G12 | 条上换内容时淡入，同一条不重放。§1b `c85283af8`；收起条.md「收起态消息与主行交接（D60，2026-11-15）」 | 拿不准 | 新版条上换内容没有过渡。等那行字做出来再定 |
| G13 | 插件休眠时，条上的项目显示加载中。§1b `e3b776202` | 拿不准 | `ui/bar.rs` 只画已经交上来的内容。要看插件休眠时主程序把旧内容留着还是撤掉 |
| G14 | 刘海屏分两翼，放不下借另一边。§1b；§9 `islandForm` | 没接上 | `core/bar/lanes.rs`、`core/place/notch.rs` 没人用 |
| G15 | 新装插件放到项目少的那一侧。收起条.md「刘海两翼放不下：收进「+N」（C139.2，2026-11-19）」 | 漏了 | 一律按插件报的位置和次序放 |
| G16 | 中心图案、歌词、用量环、会话环、未读数各自的样子。收起条.md | 不归岛 | 归各插件，收起条只给位置 |
| G17 | 条上的一句歌词按进度逐字亮，放不下就滚到句尾；暂停、唱完、贴边、展开后不再重画；减少动画时一个词一个词亮、不滚。旧版 `KaraokeText.tsx` | 已一样 | `src/fuyu/app/kit/src/timed_text/sung.rs`、`ui/bar.rs`，插件用 `Trail.sung`。测试 `sung_trail_stops_redrawing_when_tucked_expanded_paused_or_finished`、`sung_trail_keeps_island_width_unchanged_while_playing`、`sung_short_line_does_not_scroll_and_long_line_starts_at_margin_and_ends_at_tail`、`sung_trail_respects_reduce_motion`。歌词插件还没用 |

## 8. 贴边和全屏

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| H1 | 三种方式：从不、只在这些时候、闲着就收。§4 | 已一样 | `core/open/scenes.rs`。测试 `each_way_can_be_picked_from_any_settings_and_leaves_the_list_alone`、`coming_back_from_never_brings_back_the_scenes_chosen_before` |
| H2 | 三档露边 10 / 4 / 0，隐身留 2 像素唤醒，高宽能调。§4 | 已一样 | `core/settings/tuck.rs`、`ui/island/away.rs` 的 `strip_height`、`wakes_at` |
| H3 | 鼠标停够 150 毫秒滑出，移开收回；擦过不弹。§4 | 已一样 | `core/open/tuck.rs`。测试 `the_button_puts_it_away_and_a_touch_brings_it_out_until_the_pointer_leaves`、`brushing_past_the_strip_does_not_bring_it_out` |
| H4 | 碰边能选「直接展开」，滑出完再展开。§4 `807cc4a00` | 已一样 | `core/open/tuck.rs` 的 `OUT_BEFORE_OPEN_MS`。测试 `touching_the_strip_opens_the_panel_when_the_user_asked_for_that`、`when_touching_it_opens_the_panel_it_slides_out_first` |
| H5 | 碰边只叫出岛，再点一下才展开。§4 C352 | 已一样 | `ui/island/events.rs` 的 `pointer`。测试 `a_click_on_what_slid_out_opens_it_and_closing_leaves_the_bar` |
| H6 | 自动贴边的探出后，移开约 0.6 秒收回。§4 `fb54bc499` | 已一样 | `core/open/tuck.rs` 的 `RULE_RETRACT_MS` |
| H7 | 收回后鼠标没动过，不再滑出来。§4 C352 | 已一样 | 测试 `a_pointer_that_never_moved_after_it_went_back_does_not_bring_it_out_until_it_moves` |
| H8 | 岛离屏幕边有缝时，缝里也算在岛上。§4 C352 | 没接上 | 新版岛只贴顶，没有缝；`core/CHECKLIST.md`「仍不搬」写明做不贴边的岛时照旧版补。跟「不贴边」一起做 |
| H9 | 只为岛所在那块屏的全屏贴边，收成隐身并点穿，退出自己回来。§4 | 已一样 | `ui/island/away.rs` 的 `look_around`、`lets_through`。测试 `full_screen_on_its_screen_takes_it_away_whole_and_brings_it_back`、`full_screen_elsewhere_only_keeps_it_from_opening_by_itself` |
| H10 | 全屏里叫出再收起，马上再贴边；用户自己收的保持收着。§4 | 已一样 | 测试 `an_island_opened_and_closed_in_full_screen_goes_away_again_and_returns_at_the_end`、`an_island_the_user_tucked_stays_tucked_unless_they_used_it_in_full_screen` |
| H11 | 没铺满屏的全屏游戏也认。§4 全屏怎么认 | 已一样 | `native/rules/fullscreen/windows.rs`。测试 `a_game_smaller_than_the_screen_still_hides_the_island` |
| H12 | 无标题栏窗口最大化不算全屏；开始菜单、自家截图不算。§4 | 已一样 | 测试 `a_maximized_window_without_a_title_bar_is_not_full_screen`、`a_full_screen_window_is_told_from_the_ones_that_only_look_like_it` |
| H13 | 画中画不挡判断。§4 | 已一样 | 测试 `a_small_window_kept_on_top_does_not_hide_the_full_screen_one` |
| H14 | 「不当全屏」名单和按应用名单，粘完整路径也认。§4 | 已一样 | `core/open/apps.rs`。测试 `a_program_on_the_list_counts_as_maximized`、`a_pasted_path_is_saved_as_the_name_of_the_program_also_when_it_was_saved_whole_before` |
| H15 | 全屏每 0.8 秒看一次。§4；岛.md「别的置顶窗口盖住岛时拉回最前」 | 已一样 | `main/app.rs` 的 `LOOK_AROUND` 是 0.8 秒 |
| H16 | 来消息滑出来，看完收回；关掉就只出要答复的。§4 来消息 | 已一样 | 测试 `a_banner_comes_out_of_the_strip_and_goes_back`、`with_messages_off_only_what_needs_an_answer_comes_out` |
| H17 | 闲置够久自己收；手动收起的页开着时不收。§4；岛.md「闲着就收」 | 已一样 | `ui/island/away.rs` 的 `watch_idle`。测试 `idle_tucking_is_opt_in_and_doing_anything_starts_the_wait_again` |
| H18 | 托盘「显示」能把贴边的岛叫出来。§4 `c419a8416` | 已一样 | `main/app.rs` 的 `unfold` 到 `ui/island/events.rs` 的 `open_at` 先叫出来 |
| H19 | 露出的那条不带内容，保持圆角。§4 | 已一样 | `ui/island/mod.rs` 的 `aim`（`Face::Strip`） |
| H20 | 隐身时留个小点或光晕提示。§4 `tuckHintStyle` 默认 `dot` | 漏了 | 没有设置，也没有画。选「贴边隐身」后看不出岛在哪 |
| H21 | 收起按钮能选「收进托盘」。§4 `minimizeAction` | 漏了 | 一律贴边 |
| H22 | 贴左右侧缩成 12×72 的把手，展开前是 44 宽的竖条。§4；岛.md「侧边吸附（C54.1，2026-11-13；竖向岛 2026-11-15）」 | 没接上 | `core/bar/column.rs`、`core/place/side.rs` 没人用 |
| H23 | 上下叠着的两块屏原地裁剪；上面那块的底边也能停。§4 `3cdd0da60` | 没接上 | `core/place/edges.rs` 没人用。新版窗口不动只裁形状，顶边不会伸进别的屏，缺的是底边 |
| H24 | 刘海岛贴边：真刘海缩进去，模拟的露 6 像素。§4 | 没接上 | `core/place/notch.rs` 没人用 |
| H25 | Mac 全屏时，贴边的岛不反复弹。§4 `beb6efa8a` | 拿不准 | 判断在 `native/rules/fullscreen/mac.rs`，有测试；反不反复要真机看，见 `mac-queue.md` |
| H26 | 未读只算新到的邮件。§4 `b95371005` | 不归岛 | 归消息、邮件插件 |

## 9. 多屏和位置

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| I1 | 「显示在」三选一；跟随时 0.3 秒看一次，连着两次才移，展开时不移。§9 | 已一样 | `ui/follow.rs`、`core/place/follow.rs`。测试 `it_moves_to_the_screen_in_use_once_that_settles_and_not_while_open` |
| I2 | 屏幕布局刚变 2 秒内不跟。§9 | 已一样 | `core/place/follow.rs` 的 `LAYOUT_COOLDOWN`。测试 `following_waits_two_seconds_after_the_layout_changes` |
| I3 | 跟着的屏拔了，回主屏。§9 | 已一样 | 测试 `it_goes_home_to_the_main_screen_when_the_followed_one_is_unplugged_or_following_is_off` |
| I4 | 屏幕变化后 0.4 秒和 2 秒各摆一次。§9 | 已一样 | `main/app.rs` 的 `SIT_AGAIN`：0.4 秒和 2 秒各再摆一次 |
| I5 | 拖动岛，边上 16 像素吸附、12 像素吸中线。§9 拖动 | 已一样 | `ui/drag.rs` 接 `core/place/drag.rs`、`core/place/grab.rs`。测试在 `ui/tests/drag.rs`。没在真机上拖过，两块缩放不同的屏要专门试 |
| I5a | 拖动时画两条中线。§9 拖动 | 漏了 | 要另开两个点得穿的小窗，`ui/drag.rs` 只有吸附 |
| I6 | 记住拖到哪；重置后不被拉回去；读坏了回顶部正中。§9 `fuyu-position` | 已一样 | `ui/drag.rs`、`core/place/saved.rs`，读写的格式和旧版一样；`main/ring.rs` 存进 settings.json 的 `position`，拖回正中就清掉。还没有「重置位置」的按钮，`send_home` 等着接 |
| I7 | 记住的屏不在，先放主屏，回来再放回去；两块同型号的屏分得清。§9 | 已一样 | `ui/follow.rs`、`core/place/screens.rs`，屏幕变了 `main/app.rs` 会重摆。没拔过真屏幕 |
| I8 | 贴底、贴左、贴右；靠边展开时面板都在工作区里。§9；岛.md「底边吸附（C54.3，2026-11-15）」 | 没接上 | `core/place/edges.rs`、`core/place/fit.rs` 没人用；`ui/window.rs` 的 `stage_area` 只会顶部正中 |
| I9 | 贴顶、悬空药丸、刘海、自动四种形态。§9 `islandForm`；岛.md「岛的形态（C65，2026-11-15）」 | 没接上 | `core/place/notch.rs` 等有规则；没有设置，`ui/outline.rs` 只画贴顶。带刘海的 Mac 上，收起条中间会被挡住 |
| I10 | 顶部距离；Mac 上压在菜单栏上还是放下面。§9 `marginY`、`menuBarPlacement` | 漏了 | 没有设置，一律贴屏幕最顶 |
| I11 | Windows 任务栏在顶部时，岛放在任务栏下面。§9 `1c9f1433d` | 已一样 | `ui/window.rs` 的 `top` 用工作区的顶。还没在真机上看 |
| I12 | 展开、切页时岛不左右抖。§9 | 已一样 | 一直按窗口正中画，窗口不动。测试 `the_outline_is_centred_and_its_corners_never_cross` |
| I13 | 岛和保存的设置对不上时自己补。§9 C353 | 故意不一样 | `shell-framework.md`「二、岛的框架拆成 13 块」：界面和窗口合成一份状态，不用对账 |
| I14 | 任务栏停靠位：排队占位、撤掉不留空。§9 `4162762ea` | 没接上 | `core/taskbar/`、`ui/taskbar/`、`shell/native` 的 `taskbars()` 都有了，真任务栏上看过；还没有插件用它，歌词要接 |
| I15 | 岛自己停在任务栏上。§9；岛.md「任务栏模式（C54.2 定交互 2026-11-13；C154 实现 2026-11-25）」 | 没接上 | `core/place/taskbar.rs` 没人用；`shell-framework.md`「七、先后」排在 M4 |
| I16 | Mac 切换桌面：刘海扫一道光，写「桌面 N」。`shell-framework.md`「二、岛的框架拆成 13 块」 | 漏了 | `native/mac/space.rs` 会报，`main/app.rs` 的 `moment` 不理；排在 M4 |

## 10. 动效

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| J1 | 11 种开合动画的外形和时长，560 毫秒内停稳。§10 | 已一样 | `core/motion/table.rs`。测试 `every_preset_ends_its_height_before_the_native_side_shrinks_the_window`、`every_opening_of_the_theme_ends_before_the_window_shrinks` |
| J2 | 内容从 50% 放大；`grow` 靠它成立。§10 | 故意不一样 | `shell-framework.md`「九」：一律原地淡入，`grow` 读成默认。测试 `an_unknown_or_retired_preset_opens_with_unified_and_a_saved_one_stays` |
| J3 | 弹动幅度三档、速度 0.5–2。§10 | 已一样 | `core/motion/bounce.rs`。测试 `bounce_strength_leaves_the_other_presets_and_reduced_motion_alone`、`motion_speed_scales_durations_and_delays_and_keeps_the_curves` |
| J4 | 半路掉头接着走，卡住了落到终点。§10 | 已一样 | `core/motion/shape.rs`。测试 `turning_back_half_way_carries_on_from_where_it_is` |
| J5 | 开合时字不抖不糊。§10 | 已一样 | 测试 `the_words_stay_where_they_are_while_the_shell_grows_and_shrinks` |
| J6 | 减少动画：不回弹、留一小段淡入。§10 | 已一样 | `ui/island/mod.rs` 的 `aim`，系统和设置都看。测试 `reduce_motion_keeps_a_short_ease_out_without_bounce` |
| J7 | 碰到收起的岛，岛弹一下变大，7 种可选。§10 `islandHover` 默认 `bounce` | 没接上 | `core/motion/hover.rs` 没人用；`core/CHECKLIST.md` 的理由是「默认一悬停就展开，看不到」，选了点击展开或设了延时就看得到 |
| J8 | 通用时长 120 / 160 / 240 / 420。§10；动效.md「时长」 | 已一样 | `src/fuyu/app/kit/src/theme/motion.rs` 的 `STANDARD` |
| J9 | 收起闲着时不跑动画。§10 `72be3de26` | 已一样 | `ui/island/look.rs` 的 `keep_moving` 到点就停，之后只有 `ui/island/mod.rs` 的 `schedule` 定时 |
| J10 | Mac 上跟屏幕刷新率走。§10 | 拿不准 | 交给 GPUI。要在 120Hz 的 Mac 上量 |
| J11 | 刘海外框、摄像头一圈的描边和扫光。岛.md「刘海边框（C166，2026-11-22）」「摄像头刘海一圈（C167，2026-11-22）」 | 漏了 | 没有；`shell-framework.md`「七、先后」排在 M4 |
| J12 | 主题、玻璃、配色、不透明度、渐隐。岛.md「液态玻璃：流动彩色（C87，2026-11-15）」 | 不归岛 | 归外观主题（`shell.md` 第 3 节，不在这份范围）。顺手看到：`main/app.rs` 只在启动时装一次默认主题，设置里的外观选项还没人读 |

## 11. 无障碍和语言

| 编号 | 旧版的行为和依据 | 归类 | 新版在哪，或为什么 |
|---|---|---|---|
| K1 | 鼠标点不显示焦点框，按过 Tab 才显示。§11 | 已一样 | `src/fuyu/app/kit/src/control.rs` 用 `focus_visible` |
| K2 | Tab 能走完。§11 `29c505991` | 已一样 | 页签、插件按钮、翻页箭头、设置、贴边按钮都走得到，PageUp / PageDown 能滚页。测试 `the_tab_key_goes_round_everything_and_enter_turns_the_page`、`page_down_and_page_up_scroll_a_long_page` |
| K3 | 岛没有焦点时方向键不起作用。§11 | 已一样 | `ui/island/input.rs` 只收自己窗口的按键 |
| K4 | 输入法组字时，回车和 Esc 归输入法。§11 `9e7c74bce` | 拿不准 | 规则测试 `keys_a_control_handled_or_the_ime_is_composing_are_left_alone` 有；`ui/island/input.rs` 写死 `composing: false`。Windows 上组字时按键可能到不了这里，要用微软拼音在页里按 Esc 试 |
| K5 | 按住方向键只走一步。§11 | 已一样 | `core/pages/keys.rs`。测试 `a_held_key_turns_only_one_page` |
| K6 | 读屏能念出岛、页签、按钮、横幅。§11（旧版也没核实） | 拿不准 | 名字和角色都写了，测试 `everything_that_can_be_pressed_has_a_name` 查能按的东西个个有名字；念得对不对要人听 |
| K7 | 确认框焦点在「取消」；关掉大图焦点回去；岛上字色按底色取黑白。§11 | 不归岛 | 归 `src/fuyu/app/kit/` 和外观主题 |
| K8 | 界面文字都有中英两份。§12 | 已一样 | `ui/words.rs`、`main/words.rs` 的 `words!` 缺一种编不过 |
| K9 | 系统语言不是中文也不是英文时用中文。§12 | 漏了 | `main/words.rs` 的 `of_this_computer` 不是中文就用英文 |
| K10 | 能选语言，换了不用重启。§12 `fuyu-locale` | 已一样 | 设置「通用」页的语言：跟随系统、中文、英文（`shell/settings/src/language.rs`）。系统通知要重开浮屿才换。旧版选过的语言搬家时带过来，没选过的跟随系统（`app/migrate/src/island.rs`） |
| K11 | 岛只加载两份文案，没加载会崩。§12 | 故意不一样 | `shell-framework.md`「九」写明划掉 |
| K12 | 错误按 `code` 显示中英文案，`code` 不改意思。§12 | 不归岛 | 归 `src/fuyu/sdk/` 和各插件 |

## 12. 要补的，按严重程度排

「漏了」和「没接上」合在一起，同一处能一起改的并成一行。行数是粗估，不算测试。

- **A**：装上就会撞见，或者点了没反应、挡着做事。
- **B**：常用，缺了会觉得不如旧版。
- **C**：少数人用，或者本来就排在后面。

| 序 | 档 | 用户会看到什么 | 改哪里 | 约几行 | 归谁 |
|---|---|---|---|---|---|
| 1 | C | 拖动时不画两条中线；没有「重置位置」 | 中线要另开两个点得穿的小窗；重置在设置窗口加一项，调 `send_home` | 80–150 | shell/ui、shell/settings |
| 3 | B | 系统是日文、法文等时，界面从中文变成英文 | `main/words/win.rs`、`main/words/mac.rs` | 5–15 | 主程序 |
| 4 | B | 右键收起的岛没反应 | `ui/island/look.rs` 接 `core/bar/menu.rs`，用托盘那套系统菜单 | 80–150 | shell/ui、shell/native |
| 5 | B | 没有快捷键展开岛，也不能把岛退到窗口后面 | 主程序登记快捷键，调 `toggle` 和 `topmost`；`core/settings.rs` 加两项 | 120–200 | 主程序、shell/core |
| 7 | C | 不能关掉岛只留后台 | 主程序和 `ui/window.rs` | 200–300 | 主程序、shell/ui |
| 8 | C | 不能拖边改大小、每页一个大小；没有整体缩放 | `ui` 新文件接 `core/place/resize.rs`；缩放要动 `ui/island/mod.rs` 的 `panel_size` | 400–600 | shell/ui |
| 9 | C | 只有贴顶：没有药丸、刘海、顶部距离，不能贴底和左右 | `ui/outline.rs`、`ui/window.rs` 接 `core/place/edges.rs`、`core/place/notch.rs`、`core/bar/lanes.rs`、`core/bar/column.rs` | 1000–1500 | shell/ui |
| 10 | C | 悬停切页、滚轮切页还没有；悬停预览缺按插件隐藏和排先后 | `ui/tabs.rs`、`ui/island/input.rs`；设置窗口给 `Point::Hover` 清单后接 `peek.hidden` / `peek.order` | 150–250 | shell/ui、shell/settings |
| 11 | C | 不能排页序、改名、换图标 | 设置窗口一页；`ui/tabs.rs` 读名字和图标 | 300–500 | shell/settings、shell/ui |
| 12 | C | 不能暂停提醒、排先后、恢复被降级的插件 | 设置窗口的「通知中心」，主程序转 `set_quiet`、`set_wishes`、`restore_plugin` | 250–400 | shell/settings、主程序 |
| 13 | C | 手势只能选展开收起 | `shell/settings` 的手势选项和主程序的动作表 | 80–150 | shell/settings、主程序 |
| 14 | C | `fuyu://` 链接打不开东西 | `main/app.rs` 的 `wanted` | 50–100 | 主程序 |
| 15 | C | 隐身贴边没有小点提示；岛碰一下不会弹；新消息不闪边 | `ui/island/look.rs`，规则接 `core/motion/hover.rs`、`core/place/pointer.rs` | 250–400 | shell/ui、shell/core |
| 16 | C | 没有小贴士、空岛打招呼、触感、省电档、看不见的日志 | 各自单独做 | 400–600 | shell/ui、主程序 |
| 17 | C | Mac：没有应用菜单、⌘Q 不拦 | `shell/native` 的 `mac/` | 150–250 | shell/native |
| 18 | C | M4 才轮到：岛停在任务栏上、刘海描边、切桌面的扫光 | 照 `shell-framework.md`「七、先后」 | — | shell/ui、shell/native |
