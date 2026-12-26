# 旧版「岛」的测试对照

对照的是旧版仓库 `E:/Projects/fuyu`。一共 **966** 条旧用例：网页侧 754 条（110 个文件），Rust 侧 212 条（36 个文件）。

- 搬了 **497** 条，其中 2 条只搬了一部分，28 条是第二遍补上的，82 条是 M2 搬上的，8 条是 M3 的文字主行
- 不搬或还没搬 **464** 条，包括别的里程碑、别的包、有意改掉的和新版不适用的
- 漏了 **5** 条，都归 `shell/native`
- 没写目录的 `*.test.mjs` 都在旧版 `tests/unit/island/`，`*.rs` 都在旧版 `src/desktop/tauri/src/island/`
- 数字由脚本数出来，每条旧用例只算一次；Rust 测试名都核对过存在，有两条在 `app/fuyu`。`shell/core` 和 `shell/ui` 的测试都跑过
- 循环里生成的用例按一条算。一条旧用例拆成几个 Rust 测试时，箭头后面列出全部；几条合成一个时，它们指向同一个名字

用法：补上漏的，就把那条挪到「搬了的」。全部有去向以后删掉这份文件。

## 漏了的

只剩 `shell/native` 的 5 条。

### 置顶和还焦点的判断，缺测试（5 条）→ `shell/native` 的 `rules::topmost`、`rules::focus`

旧用例：

- `tests.rs` 第 24 条：`foreground_goes_back_only_to_a_visible_window_that_is_not_minimized`
- `topmost_guard_tests.rs` 第 1 条：`only_windows_that_share_some_area_with_the_island_count_as_covering_it`
- `topmost_guard_tests.rs` 第 3 条：`system_shell_surfaces_are_never_pushed_under_the_island`
- `topmost_guard_tests.rs` 第 5 条：`popup_filter_only_allows_opaque_top_bars_when_island_sits_over_top_bar`
- `topmost_guard_tests.rs` 第 6 条：`detects_lost_topmost_when_any_window_above_is_not_topmost`

要断言的：

- 实现都在 `win/order.rs` 里，和系统调用写在一起，没有测试；要测得先把判断抽成纯函数
- 挡没挡住：有一点重叠才算，只是边挨着不算（`Pixels::overlap`）
- 任务栏、开始菜单、系统菜单（`#32768`）这类系统窗口不去盖；普通窗口要盖（`SHELL_CLASSES`）
- 弹出类窗口默认不管；只有岛压在顶栏上、它又是不透明的顶栏时才管；不知道屏幕大小时不管
- 上面只要有一个窗口不是置顶的，或岛自己没了置顶，就算丢了置顶；上面没有窗口不算
- 还焦点时只还给看得见、没有最小化的窗口（`give_front_to`）

### 只搬了一部分的

- `island-window.test.mjs` 第 9 条：「Alt 加小键盘数字不换页」没搬。gpui 的按键只给键名，分不出主键盘和小键盘；要做得在 `shell/native` 里读扫描码
- `notch-text.test.mjs` 第 3 条：「选了不显示的那一类哪里都不去」没搬。新版还没有按类选去向的设置

## 第二遍补上的

一共 28 条，已算进「搬了」。下面按规则列，每行先写旧用例，再写 Rust 测试。

- **只有它真正拉出来的，收起才算它一次**：`packages/plugin-base/test/island-surface-ambient-review.test.mjs` 第 2 条；`packages/plugin-base/test/island-surface-followup.test.mjs` 第 1 条；`tests/unit/plugin/island-surface-ambient-review.test.mjs` 第 2 条；`tests/unit/plugin/island-surface-followup.test.mjs` 第 1、2 条；`tests/unit/plugin/island-surface-interrupts-review.test.mjs` 第 1 条；`tests/unit/plugin/island-surface-review-fixes.test.mjs` 第 3 条 → `arbiter::tests::desk`：`folding_what_a_plugin_pulled_out_counts_once_and_three_times_demotes_it`、`a_fold_counts_for_a_while_after_the_pull_and_not_forever`、`a_fold_counts_for_nobody_when_the_user_opened_it_or_the_plugin_is_gone`、`only_a_press_in_what_the_plugin_pulled_out_gives_the_interruption_back`
- **指针正朝按钮去时，先别展开**：`hover-action-zone.test.mjs` 第 1–7 条 → `open::tests::heading`：`a_button_reaches_a_little_past_its_edge_and_over_the_gap_to_the_next`、`sweeping_toward_a_button_counts_until_it_stops_or_turns_away`、`sweeping_down_toward_a_banner_counts_and_up_does_not`、`the_button_the_way_to_it_and_the_rest_are_told_apart`、`a_bar_with_buttons_waits_a_moment_and_one_without_keeps_its_delay`、`it_watches_first_when_there_are_buttons_and_not_when_there_are_none`、`small_quick_steps_add_up_and_turning_or_resting_starts_over`
- **面板变窄、鼠标没动，不算移出**：`hover_linger.rs` 第 1–5 条 → `open::tests::linger`：`a_panel_that_shrinks_away_from_a_still_pointer_keeps_the_hover`、`leaving_the_old_bounds_or_entering_the_new_panel_ends_the_hold`、`moving_out_of_an_unchanged_panel_still_leaves`、`a_shrink_while_the_pointer_was_already_outside_does_not_hold`、`collapsing_or_leaving_the_window_drops_the_hold`
- **点空白一层一层往回退**：`blank-click.test.mjs` 第 6、7 条 → `open::tests::blank`：`the_innermost_layer_steps_back_first_whichever_was_added_first`、`a_layer_with_nothing_to_close_is_passed_over_and_a_removed_one_is_not_asked`
- **「保持展开」按页记**：`island-hover.test.mjs` 第 10 条 → `open::tests::collapse`：`a_page_that_stays_open_does_not_hold_the_others_and_says_when_it_changed`
- **没写次序的页不随加载先后变**：`island-plugin-pages.test.mjs` 第 2 条 → `pages::tests::order`：`pages_without_a_rank_stand_in_the_same_order_however_they_load`
- **插件没有名字时写它的 id**：`collapsed-menu.test.mjs` 第 6 条 → `bar::tests::menu`：`a_plugin_without_a_name_goes_by_its_id`
- **刘海两边自动最多撑到 170**：`notch-wing-width.test.mjs` 第 1 条 → `bar::tests::lanes`：`a_wing_grows_by_itself_to_a_limit_and_a_width_set_by_hand_is_kept`
- **拿不到键盘要再试**：`hover-focus.test.mjs` 第 13 条 → `open::tests::focus`：`the_keyboard_is_asked_for_again_until_it_comes_or_the_tries_run_out`
- **藏起来时算离开**：`hover_report.rs` 第 1、3 条 → `shell/ui::tests::open`：`hovering_opens_the_island_and_leaving_closes_it`、`hiding_the_window_counts_as_leaving`

原来只搬了一部分、现在补齐的：

- `blank-click.test.mjs` 第 3 条 → `open::tests::blank::a_click_from_the_keyboard_is_not_taken_for_the_end_of_an_older_press`
- `stage-align.test.mjs` 第 1 条 → `place::tests::fit::an_island_beside_an_edge_never_crosses_it_at_any_width_on_the_way_open`
- `packages/plugin-base/test/island-surface.test.mjs` 第 3 条 → `arbiter::tests::gate::changes_that_come_close_together_are_told_once`
- `packages/plugin-base/test/island-surface-ambient-review.test.mjs` 第 1 条 → `arbiter::tests::gate::a_plugin_tints_the_island_at_most_once_in_thirty_seconds_even_after_taking_it_back`

规则在这个包里、M1 的界面还没接的：

- 朝按钮去时先观望（`open::heading`）：M1 收起条上没有「提示或通知的按钮」，有横幅时本来就不展开
- 点空白一层一层退（`open::blank::Layers`）：M1 的页没有里层可退
- 悬停换页、滚轮换页、页头放不下时的「更多」、点「+N」看收起的条目：默认关着或要弹出面板，M2 接
- Tab 换页：岛上 Tab 用来走到下一个控件，换页用方向键、`Alt`+数字、`Ctrl+Tab`
- 250 毫秒合并、染色 30 秒一次、按类选文字去哪（收进「+N」、常驻、露 4 秒、不显示）：等用到它们的界面

## 拿不准的

- 插件只能跳到自己的页，由 `Island::jump` 拦（`shell/ui::tests::pages::a_plugin_opens_only_its_own_page_and_loses_that_when_it_is_folded_away`）；别的入口要跳页也得走它
- 不急的「跳到自己的页」旧版不占打断次数，新版一律占。不知道是不是有意改的
- 状态灯「10 秒最多变一次」，新文档没写，Rust 也没有。按有意去掉处理，没算漏
- 换页数字键的修饰键选 Shift 时，键名可能变成「$」而不是「4」，`pressed_digit` 就认不出来。没有在真机上看过
- 「同样的内容再写一次不通知」（`island-contributions` 第 2 条）归 kernel 还是 `shell/ui`
- 「来消息时边缘闪光」里「同一条提示不重复闪」是纯规则（`notice-rim-pulse`），归这个包还是 `shell/ui`
- `page-switch` 里「随机换效果不连着重复」「速度乘到每个时长」是纯规则，归这个包的 `motion` 还是 `shell/ui`
- 小贴士、闲置变淡、空岛的打招呼，文档没写在哪个里程碑，这里都按 M1 不搬算

## 开合和分页：和旧版逐条对过

一样的：
- 外壳的时长和曲线（`motion::tests::preset`）；560 毫秒内停稳；动画走到一半掉头，从当时的样子接着走
- 展开途中换到大小不同的页，外壳从当时的大小接着变，不跳；字的淡入不重来（`motion::tests::shape::a_new_size_on_the_way_carries_on_and_leaves_the_words_alone`）
- 开合途中字不挪位置（`shell/ui::tests::open::the_words_stay_where_they_are_while_the_shell_grows_and_shrinks`）
- 收起条变宽变窄用收起的节奏，不用展开的大回弹
- 换页时新页淡入；刚展开时不叠这一层淡入
- 页签只有图标，名字停一下才出来；高亮从旧页滑到新页
- 翻页箭头在面板两侧的留白里：平时看不见，鼠标进面板是 28%，指着它或刚翻过页全亮，往那边推 4 像素再回来；只有一页时没有
- 输入框里有字时 ← → ↑ 归输入框，空着才翻页（`shell/ui::tests::pages::arrows_stay_in_a_filled_text_box_and_leave_an_empty_one`）
- 按 ↑ 先回到页的顶部，在顶部再按才收起（`shell/ui::tests::pages::the_up_key_first_goes_back_to_the_top_of_the_page`）

不一样的：
- 内容不从 50% 放大，只淡入：GPUI 不能缩放内容，`view-components.md` 已定
- 页签高亮整块滑，不像旧版那样一头先走、一头后到
- 按 ↑ 回顶部是一下子到，旧版是滚过去；只认页自己的滚动，插件里的列表滚到哪岛不知道
- 鼠标靠近收起条时微微长大（`motion::hover` 有规则）没接：默认一悬停就展开，看不到
- 横幅是岛自己长大，不是在岛下面另起一块再连上

## 搬了的

箭头左边是旧用例的序号和标题（长的截短了），右边是 Rust 测试。没写包名的都在 `app/shell/core`。

### 网页侧

#### `blank-click.test.mjs`（7 条：搬 6，不搬 1）

- 2. clicking blank space while an overlay is open dismisses only the overlay, and… → `open::tests::blank::a_blank_click_over_an_open_menu_closes_only_the_menu`
- 3. keyboard or programmatic click without a pointer press never blocks collapse… → `open::tests::blank::a_click_without_a_press_or_with_another_button_never_counts_as_closing_a_menu`
- 4. non-primary pointer presses do not arm the overlay dismiss guard → `open::tests::blank::a_click_without_a_press_or_with_another_button_never_counts_as_closing_a_menu`
- 5. runBlankClick prioritizes open overlays, then registered subview back… → `open::tests::blank::a_blank_click_steps_back_before_it_collapses`、`open::tests::blank::a_blank_click_over_an_open_menu_closes_only_the_menu`

#### `collapsed-bare-width.test.mjs`（7 条：搬 7）

- 1. with nothing written on the bar the island hugs its items instead of the old… → `bar::tests::width::an_empty_bar_hugs_its_items_instead_of_the_old_280px_floor`
- 2. when items overflow behind +N a bare bar stays at the cap instead of… → `bar::tests::width::a_bare_bar_with_items_behind_the_chip_stays_at_the_cap`
- 3. a todo line, a title, a message preview, an alert or a notice keep today's… → `bar::tests::width::a_line_a_title_a_preview_an_alert_or_a_notice_keep_their_width`
- 4. before the bar has been measured the width falls back to the old formula → `bar::tests::width::before_the_bar_has_been_measured_the_text_width_is_used`
- 5. the width setting still widens a bare bar but never cuts into its items, and… → `bar::tests::width::the_width_setting_widens_a_bare_bar_but_never_cuts_into_its_items`
- 6. pixel alignment only nudges a bare bar wider, so items are never clipped → `bar::tests::width::pixel_alignment_only_nudges_a_bare_bar_wider`
- 7. a centred pattern needs the wider side mirrored around it → `bar::tests::width::a_centred_item_needs_the_wider_side_mirrored_around_it`

#### `collapsed-center.test.mjs`（4 条：搬 4）

- 1. resolveCenterUnits keeps center items centered when idle and routes to right… → `bar::tests::center::center_items_stay_centred_when_idle_and_go_right_beside_a_notch`
- 2. resolveCenterUnits applies hide, left, right, and coexist policies on summary… → `bar::tests::center::a_main_line_applies_the_conflict_setting_and_an_interrupt_always_hides`
- 3. fitTriPill shelves wider side wings before dropping centered items → `bar::tests::pill::the_wider_side_is_put_away_before_the_centre`
- 4. resolveCollapsedModeWidth computes fixed and strip target widths clamped by… → `bar::tests::width::fixed_and_strip_widths_are_clamped_by_the_cap`

#### `collapsed-fit.test.mjs`（15 条：搬 15）

- 1. a reading that changes every second settles on one width instead of following… → `bar::tests::fit::a_reading_that_changes_every_second_settles_on_one_width`
- 2. an item grows at once and only shrinks once it is clearly narrower → `bar::tests::fit::an_item_grows_at_once_and_only_shrinks_once_it_is_clearly_narrower`
- 3. a declared width is the floor, so old plugins keep at least what they asked… → `bar::tests::fit::a_declared_width_is_the_floor`
- 4. a plugin's width that is not a finite positive number, or throws, counts as… → `bar::tests::fit::a_declared_width_that_is_not_a_finite_positive_number_counts_as_no_floor`
- 5. the store sums held widths plus one gap per item, tells listeners only when… → `bar::tests::fit::held_widths_sum_with_one_gap_each_and_report_only_real_changes`
- 6. an overflow hold reports width and flips isHeld until dropped → `bar::tests::fit::an_overflow_hold_adds_width_until_dropped`
- 7. without plugin items the collapsed width is what it was before measuring… → `bar::tests::width::without_plugin_items_the_width_stops_at_340`
- 8. plugin items widen the island past the old 340px cap, up to the shared cap → `bar::tests::width::plugin_items_widen_the_island_past_340_up_to_the_shared_cap`
- 9. the shared cap matches the native clamp and never exceeds what the stage… → `bar::tests::width::the_shared_cap_never_exceeds_what_the_stage_window_can_show`
- 10. without widening the bar, plugin items still stop at 520 even on a wide… → `bar::tests::width::without_widening_the_bar_plugin_items_stop_at_520_even_on_a_wide_display`
- 11. a widened bar lets plugin items grow into it, up to what the display fits → `bar::tests::width::a_widened_bar_lets_plugin_items_grow_up_to_what_the_display_fits`
- 12. the cap matches the native clamp: 0.89 on a 1920 display reaches 2128, like… → `bar::tests::width::the_cap_matches_the_window_clamp`
- 13. on the taskbar the bar keeps the old 520 limit whatever the setting says → `bar::tests::width::on_the_taskbar_the_bar_keeps_520_whatever_the_setting_says`
- 14. a wide setting saved on a big display is kept as is; a smaller display only… → `bar::tests::width::a_smaller_display_only_clamps_what_is_drawn`；存下来的值不改那半归 kernel
- 15. notch wing cap grows up to what the display fits and matches native… → `bar::tests::width::the_wing_cap_grows_up_to_what_the_display_fits`；读设置那半归 kernel

#### `collapsed-items.test.mjs`（12 条：搬 11，不搬 1）

- 1. with nothing saved, the layout is the bar as it was → `bar::tests::items::with_nothing_saved_the_layout_follows_the_declared_order`
- 2. a new item goes right after the item that comes before it by default → `bar::tests::items::a_new_item_goes_right_after_the_item_that_comes_before_it_by_default`
- 3. a saved item that is not offered keeps its place and comes back to it → `bar::tests::items::a_saved_item_that_is_not_offered_keeps_its_place`
- 4. moving skips items of the other zone and the ones not listed → `bar::tests::items::moving_skips_items_of_the_other_zone_and_the_ones_not_listed`
- 5. changing sides puts the item last on the other side; hiding keeps its place → `bar::tests::items::changing_sides_puts_the_item_last_there_and_hiding_keeps_its_place`
- 6. switching a built-in plugin or mail source off filters its collapsed item out… → `bar::tests::items::a_saved_item_that_is_not_offered_keeps_its_place`；和第 3 条合一；按功能名过滤的表已取消
- 7. an item kept in the panel leaves its zone, keeps its place in the order, and… → `bar::tests::items::an_item_kept_in_the_panel_leaves_its_zone_and_comes_back_to_it`
- 8. hiding wins over the panel, and showing again keeps the panel choice → `bar::tests::items::hiding_wins_over_the_panel_and_showing_again_keeps_the_panel_choice`
- 9. the peripheral battery item stays off the bar until it is shown, then stays on → `bar::tests::items::an_item_that_is_off_by_default_stays_off_until_it_is_shown`
- 10. items can be placed into the center zone and clock defaults to hidden in… → `bar::tests::items::items_can_be_placed_into_the_centre`
- 11. unread messages stay off the bar until they are put there, next to new mail → `bar::tests::items::an_item_put_on_the_bar_lands_at_its_declared_place`

#### `collapsed-menu.test.mjs`（10 条：搬 7，不搬 3）

- 2. the menu lists every item that can be hidden, plugin items included → `bar::tests::menu::rows_follow_the_arranged_order_and_carry_whether_each_item_is_shown`
- 3. rows follow the arranged order and carry whether each item is shown → `bar::tests::menu::rows_follow_the_arranged_order_and_carry_whether_each_item_is_shown`
- 4. an item saved earlier but no longer on the island is not listed → `bar::tests::menu::rows_follow_the_arranged_order_and_carry_whether_each_item_is_shown`
- 5. names come from the item's label, then the built-in table, then the plugin → `bar::tests::menu::names_come_from_the_label_then_the_plugin`；内置名字表已取消
- 7. toggling hides a shown item and shows a hidden one, keeping the rest → `bar::tests::menu::toggling_hides_a_shown_item_and_shows_it_again`
- 8. toggling an item that is not on the island changes nothing → `bar::tests::menu::toggling_hides_a_shown_item_and_shows_it_again`

#### `collapsed-opens.test.mjs`（7 条：搬 6，不搬 1）

- 2. an item without opens opens nothing and warns about nothing → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`
- 3. an item opens a page its own plugin registered → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`
- 4. an item that points at another plugin's page is ignored with a warning naming… → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`
- 5. an item that points at a built-in page is ignored with a warning → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`
- 6. an item that points at a page nobody registered is ignored with a warning → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`
- 7. an opens that is not a page id is ignored with a warning → `bar::tests::items::an_item_can_only_open_a_page_of_its_own_plugin`；六合一；警告文字改成 `OpensError`

#### `collapsed-overflow.test.mjs`（26 条：搬 26）

- 1. nothing is put away and no chip is drawn while both wings fit → `bar::tests::lanes::nothing_is_put_away_while_both_wings_fit`
- 2. an item that does not fit is skipped and the narrower ones after it still get… → `bar::tests::lanes::an_item_that_does_not_fit_is_skipped_and_narrower_ones_after_it_still_get_a_place`
- 3. a wide item does not take the narrow ones after it behind the chip → `bar::tests::lanes::a_wide_item_does_not_take_the_narrow_ones_after_it_behind_the_chip`
- 4. an item that does not fit its own wing moves into the other wing's free room… → `bar::tests::lanes::an_item_that_does_not_fit_its_wing_moves_into_the_other_wings_free_room`
- 5. an item the user placed stays in its wing and goes behind the chip instead of… → `bar::tests::lanes::an_item_the_user_placed_goes_behind_the_chip_instead_of_moving`
- 6. an item that draws nothing is never counted or put away → `bar::tests::lanes::an_item_that_draws_nothing_is_never_counted_or_put_away`
- 7. the chip goes to the wing with more room left, and to the left on a tie → `bar::tests::lanes::the_chip_goes_to_the_wing_with_more_room_left_and_to_the_left_on_a_tie`
- 8. when neither wing has room for the chip, the roomier wing gives up one more… → `bar::tests::lanes::the_roomier_wing_gives_up_one_more_item_when_neither_has_room_for_the_chip`
- 9. what is drawn never exceeds a wing's room, the chip and borrowed items… → `bar::tests::lanes::what_is_drawn_never_exceeds_a_wings_room`
- 10. a grouped unit counts as many as it holds → `bar::tests::lanes::a_grouped_unit_counts_as_many_as_it_holds`
- 11. with an item the user keeps in the panel, the chip is drawn even when… → `bar::tests::lanes::an_item_kept_in_the_panel_draws_the_chip_even_when_everything_fits`
- 12. a forced chip still makes room for itself by putting one more item away → `bar::tests::lanes::a_forced_chip_still_makes_room_for_itself`
- 13. with putting away switched off nothing is put away, and the chip appears only… → `bar::tests::lanes::with_putting_away_switched_off_the_chip_appears_only_when_forced`
- 14. with a least of two, a wing short of two items takes the items next to the… → `bar::tests::lanes::a_wing_short_of_two_items_takes_those_next_to_the_notch_in_reading_order`
- 15. balancing skips items that draw nothing and leaves wings alone when neither… → `bar::tests::lanes::balancing_skips_empty_items_and_leaves_wings_alone_when_neither_is_short`
- 16. user-placed items are balanced too: one left and three right become two and… → `bar::tests::lanes::user_placed_items_are_balanced_too`
- 17. the least wing fits the first two items of each balanced wing, plus the chip… → `bar::tests::lanes::the_least_wing_fits_two_items_and_the_chip_when_more_are_waiting`
- 18. a forced chip (notch text waiting behind +N) gets room of its own, so the… → `bar::tests::lanes::a_forced_chip_gets_room_of_its_own_beside_the_first_item`
- 19. without a notch everything stays on the bar while it fits, with no chip → `bar::tests::pill::everything_stays_on_the_bar_while_it_fits`
- 20. without a notch the items later in the list go first, and the chip takes room… → `bar::tests::pill::later_items_go_first_and_the_chip_takes_room_of_its_own`
- 21. without a notch a wide item behind the chip does not hold back a narrow one… → `bar::tests::pill::a_wide_item_behind_the_chip_does_not_hold_back_a_narrow_one_after_it`
- 22. without a notch an item that draws nothing is never put away → `bar::tests::pill::an_item_that_draws_nothing_is_never_put_away`
- 23. without a notch a kept chip reserves its room, and switching put-away off… → `bar::tests::pill::a_kept_chip_reserves_its_room_and_switching_put_away_off_keeps_every_item`
- 24. a freshly remounted async item keeps its previous width during hydration… → `bar::tests::fit::a_remounted_item_keeps_its_previous_width_until_it_has_painted`
- 25. widest pill width is the room left up to the bar's cap, in unscaled bar units → `bar::tests::pill::the_widest_inner_width_is_the_room_left_up_to_the_cap`
- 26. a bar widened past 520 counts the widened cap before items go behind +N → `bar::tests::pill::a_bar_widened_past_520_counts_the_widened_cap_before_items_go_away`

#### `header-tab-fit.test.mjs`（6 条：搬 6）

- 1. tabs keep their text while the full row fits → `pages::tests::header::tabs_keep_their_text_while_the_full_row_fits`
- 2. tabs drop their text before any of them is hidden → `pages::tests::header::tabs_drop_their_text_before_any_of_them_is_hidden`
- 3. the title text counts as text and only fits in the full layout → `pages::tests::header::the_title_text_only_fits_in_the_full_layout`
- 4. icon tabs that still overflow leave room for the more button at the end → `pages::tests::header::icon_tabs_that_still_overflow_leave_room_for_the_more_button`
- 5. the row keeps its minimum width even when only the more button is left in it → `pages::tests::header::the_row_keeps_its_minimum_width_when_only_the_more_button_is_left`
- 6. an unmeasured header shows every tab → `pages::tests::header::an_unmeasured_header_shows_every_tab`

#### `hover-focus.test.mjs`（14 条：搬 13，不搬 1）

- 1. the expanded panel under the cursor takes the focus → `open::tests::focus::the_panel_and_the_bar_under_the_pointer_take_the_focus`
- 2. the collapsed island under the cursor takes the focus so the down arrow can… → `open::tests::focus::the_panel_and_the_bar_under_the_pointer_take_the_focus`
- 3. with the setting off or in game mode the collapsed island hands the focus back → `open::tests::focus::a_blocked_island_never_takes_the_focus_but_still_lets_it_go`
- 4. leaving the expanded panel hands the focus back → `open::tests::focus::leaving_hands_the_focus_back`
- 5. a draft keeps the focus while the panel stays open → `open::tests::focus::a_draft_or_a_selection_keeps_the_focus_while_the_panel_stays_open`
- 6. an active text selection keeps the focus while the panel stays open → `open::tests::focus::a_draft_or_a_selection_keeps_the_focus_while_the_panel_stays_open`
- 7. game mode stops the island taking the focus but still lets it go → `open::tests::focus::a_blocked_island_never_takes_the_focus_but_still_lets_it_go`
- 8. only an expansion right after a press on the island counts as a click → `open::tests::focus::only_an_open_right_after_a_press_on_the_island_counts_as_a_click`
- 11. an auto-opened popup stays only while the cursor is on the island → `open::tests::focus::hovering_holds_a_card_that_opened_by_itself_for_a_limited_time`
- 12. hovering holds an auto-opened popup for a limited time → `open::tests::focus::hovering_holds_a_card_that_opened_by_itself_for_a_limited_time`

#### `hover-open-click.test.mjs`（7 条：搬 7）

- 1. a press right after hover opened the island confirms the open instead of… → `open::tests::blank::a_press_right_after_hover_opened_the_island_confirms_the_open`
- 2. a press later than the grace, before the hover open, or without any hover… → `open::tests::blank::a_press_too_late_too_early_or_without_a_hover_open_collapses_as_usual`
- 3. only the first blank click after a hover open is kept from collapsing → `open::tests::blank::only_the_first_click_after_a_hover_open_is_kept_from_collapsing`
- 4. a late click spends the hover open so a quick second click still collapses → `open::tests::blank::only_the_first_click_after_a_hover_open_is_kept_from_collapsing`
- 5. collapsing the island forgets the hover open → `open::tests::blank::collapsing_the_island_forgets_the_hover_open`
- 6. a press on a button right after the hover open spends it, so a blank click… → `open::tests::blank::a_press_on_a_button_spends_the_hover_open`
- 7. a right-click spends nothing and a reset drops a pending confirmation → `open::tests::blank::a_right_click_spends_nothing_and_a_reset_drops_a_pending_confirmation`

#### `island-contributions.test.mjs`（12 条：搬 7，不搬 5）

- 1. a contribution is stored under its owner and id and removed with it → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`；`Slot::put` 和 `Slot::clear`
- 3. contributions of a switched-off owner do not count, and come back when it is… → `arbiter::tests::desk::stopping_a_plugin_clears_its_banners_but_not_its_count`；停掉的插件不算；再启动时由插件自己重发
- 5. lines are ordered by priority, highest first → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`
- 6. line helpers pick what the bar shows, measures, reads out and leads to → `bar::tests::line::book::the_lane_goes_first_then_the_users_order_then_the_newest`、`bar::tests::line::room::a_line_widens_the_bar_by_its_longest_words_and_items_come_on_top`、`shell/ui::tests::line::a_line_is_read_out_with_its_name_and_the_host_hears_which_one_shows`、`shell/ui::tests::line::a_line_that_needs_you_decides_the_page_and_is_over_once_the_island_was_opened`；「让出」「一直在」两种标记取消
- 9. the notch glow is the highest-priority one, whoever wrote it first → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`
- 11. an urgent popup claims default expansion until it clears → `pages::tests::start::the_start_page_follows_the_setting_and_an_urgent_page_wins`
- 12. a notice that says how wide its text is reaches the bar width, and a new text… → `bar::tests::width::a_notice_widens_the_island_past_the_usual_cap_up_to_460px`；只搬了宽度；「换了文字算变化」由 `shell/ui` 每帧重算

#### `island-hover.test.mjs`（11 条：搬 9，不搬 2）

- 1. the hover effect defaults to bouncing on touch, and users who turned the open… → `motion::tests::hover::the_hover_effect_defaults_to_bouncing_on_touch`；「开合动画关掉的老用户悬停也不动」归 `app/migrate`
- 2. swell nearby grows as the pointer approaches; on touch only grows on the… → `motion::tests::hover::swell_nearby_grows_as_the_pointer_approaches_and_on_touch_only_on_the_island`
- 3. bounce on touch grows only on the island, overshoots a little and settles… → `motion::tests::hover::bounce_on_touch_overshoots_a_little_and_settles_within_half_a_second`
- 4. bounce strength changes how far bounce on touch overshoots and leaves the… → `motion::tests::hover::bounce_strength_only_changes_bounce_on_touch`
- 5. the default critically damped hover never overshoots → `motion::tests::hover::the_critically_damped_hover_never_overshoots`
- 7. hover leave does not collapse an open popup notice even when hover-expand is… → `open::tests::collapse::an_open_card_or_a_quiet_island_does_not_close_on_leave`、`open::tests::collapse::leaving_the_panel_closes_it_by_mode_and_by_how_it_was_opened`
- 9. collapseMode, per-page overrides, and holdOpen govern leave, blur, blank… → `open::tests::collapse::a_page_can_have_its_own_way_to_close`、`open::tests::collapse::leaving_the_panel_closes_it_by_mode_and_by_how_it_was_opened`、`open::tests::collapse::losing_the_focus_closes_the_panel_unless_the_page_is_manual_or_held`、`open::tests::collapse::the_close_button_shows_where_nothing_else_closes_the_panel`、`open::tests::collapse::a_blank_click_closes_unless_the_page_is_manual`；一拆五；闲置时不收（`staysOpenWhenIdle`）随贴边到 M2
- 11. switching the expand trigger keeps the collapse behavior each trigger had… → `open::tests::collapse::switching_the_trigger_keeps_the_way_each_trigger_used_to_close`

#### `island-motion.test.mjs`（13 条：搬 13）

- 1. every preset ends its height before the native side shrinks the window (600ms) → `motion::tests::preset::every_preset_ends_its_height_before_the_native_side_shrinks_the_window`
- 2. the spring is the website's top island both ways; smooth and fast close… → `motion::tests::preset::spring_is_the_same_both_ways_while_smooth_and_fast_close_quicker_without_overshoot`
- 3. bouncy springs out, swings back a little and settles; its height bounces back… → `motion::tests::preset::bouncy_springs_out_swings_back_and_its_height_never_passes_its_end`
- 4. reduce motion keeps a short ease-out opening and closing without bounce… → `motion::tests::preset::reduce_motion_keeps_a_short_ease_out_without_bounce`
- 5. the spring opening is what the island did before the setting → `motion::tests::preset::the_spring_opening_keeps_its_numbers`
- 6. saved settings without the field, or with an unknown one, open with unified… → `motion::tests::preset::an_unknown_or_retired_preset_opens_with_unified_and_a_saved_one_stays`
- 7. pop springs the width past its end and back; the height follows later and… → `motion::tests::preset::pop_springs_the_width_past_its_end_and_the_height_stays_inside_the_window`
- 8. bounce strength leaves the other presets and reduced motion alone → `motion::tests::preset::bounce_strength_leaves_the_other_presets_and_reduced_motion_alone`
- 9. saved settings without a bounce strength, or with an unknown one, use regular → `motion::tests::preset::an_unknown_bounce_strength_is_regular`
- 10. unified opens on SuperIsland's spring and closes with a short, quick rebound… → `motion::tests::preset::unified_opens_on_a_soft_spring_and_closes_with_a_short_rebound`
- 11. motion speed scales every preset's durations and delays while keeping curves… → `motion::tests::preset::motion_speed_scales_durations_and_delays_and_keeps_the_curves`
- 12. reduced motion ignores the motion speed multiplier on every preset (C217) → `motion::tests::preset::reduced_motion_ignores_the_speed`
- 13. saved islandMotionSpeed defaults to 1, clamps out-of-range values and falls… → `motion::tests::preset::the_speed_is_clamped_and_falls_back_to_one`

#### `island-pages-layout.test.mjs`（15 条：搬 15）

- 1. a missing or broken fuyu-island-pages keeps today's order → `pages::tests::layout::a_saved_layout_drops_repeats_and_blank_ids`、`pages::tests::order::an_empty_layout_keeps_the_declared_order`
- 2. a page the saved order has not seen goes right after the page before it in… → `pages::tests::layout::a_page_the_saved_order_has_not_seen_goes_right_after_the_page_before_it`
- 3. the header dots, Alt+number and page cycling follow the user's order and skip… → `pages::tests::order::the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages`
- 4. moving skips pages that are not listed and hiding toggles one id → `pages::tests::layout::moving_skips_pages_that_are_not_listed_and_hiding_toggles_one_id`
- 5. dragging a page puts it before another one or at the end → `pages::tests::layout::dragging_a_page_puts_it_before_another_one_or_at_the_end`
- 6. page icons are an optional map that old data does without and junk entries… → `pages::tests::layout::junk_icons_drop_out`
- 7. setting a page icon keeps order and hidden, and clearing the last one drops… → `pages::tests::layout::setting_a_page_icon_keeps_the_rest_and_clearing_it_goes_back`
- 8. page names are optional: old data has none, junk is dropped, blanks unset and… → `pages::tests::layout::page_names_are_trimmed_and_cut_to_sixteen_characters`
- 9. naming a page keeps every other field, and clearing the last name drops the… → `pages::tests::layout::naming_a_page_keeps_every_other_field_and_clearing_it_goes_back`
- 10. resolveHomePage follows the start-page strategy, urgent popups, hidden Fuyu… → `pages::tests::start::the_start_page_follows_the_setting_and_an_urgent_page_wins`、`pages::tests::start::a_hidden_last_page_or_home_page_is_not_where_the_island_opens`、`pages::tests::start::a_last_page_that_sits_on_a_side_is_not_where_the_island_opens`、`pages::tests::start::a_fixed_page_opens_while_it_can_be_shown`、`pages::tests::start::the_active_page_opens_when_something_is_going_on`；一拆五
- 11. activityPage takes the collapsed bar's top page, then a live hover card, and… → `pages::tests::start::the_active_page_comes_from_the_bar_then_live_cards_then_requests`
- 12. activityPage ignores the built-in Agent idle popup and only takes plugin page… → `pages::tests::start::the_active_page_comes_from_the_bar_then_live_cards_then_requests`
- 13. expandStartPage defaults to last and migrates the old rememberLastPage switch → `pages::tests::start::an_unknown_setting_opens_the_last_page`；`rememberLastPage` 的迁移归 `app/migrate`
- 14. headerDotPages stays an order-preserving subsequence of pageShortcutOrder… → `pages::tests::order::the_header_stays_a_part_of_the_order_when_unseen_pages_anchor_to_disabled_ones`
- 15. headerPageOrder follows the visual left-to-right header layout with qq and… → `pages::tests::order::the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages`、`pages::tests::order::a_page_moved_to_a_side_leaves_the_header_and_the_digits`

#### `island-plugin-pages.test.mjs`（8 条：搬 2，不搬 6）

- 1. a plugin's island page joins the header after the built-in dots, unless it… → `pages::tests::order::a_page_without_a_rank_goes_last`、`pages::tests::order::the_header_stays_a_part_of_the_order_when_unseen_pages_anchor_to_disabled_ones`

#### `island-window.test.mjs`（20 条：搬 10，不搬 10）

- 1. the collapsed island grows with its text between the min and max widths → `bar::tests::width::the_bar_grows_with_its_text_between_the_min_and_max_widths`
- 2. plugin slots widen the collapsed island by the width they need, up to the max → `bar::tests::width::extra_width_widens_the_bar_up_to_the_max`
- 3. the collapsed width setting moves the whole range, and alignment stays inside… → `bar::tests::width::the_width_setting_moves_the_whole_range_and_alignment_stays_inside_it`
- 5. the collapsed width is nudged so the centred island starts on a whole device… → `bar::tests::width::the_width_is_nudged_so_the_island_starts_on_a_whole_device_pixel`
- 8. pages and message sources that are switched off fall back to ones still on → `pages::tests::order::a_page_that_is_gone_falls_back_to_the_first_one_that_can_be_shown`；消息来源那半归消息插件
- 9. Alt+number follows the header from left to right and skips modules that are… → `pages::tests::order::the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages`、`pages::tests::shortcut::digit_modifiers_are_ordered_and_fall_back_to_alt`、`pages::tests::shortcut::a_digit_only_counts_with_exactly_the_chosen_modifiers`；缺小键盘那条断言，余下见「漏了的」
- 10. page shortcuts go through every page in the header's order, from the header… → `pages::tests::order::the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages`、`pages::tests::order::one_page_alone_has_nothing_to_cycle_to`、`pages::tests::shortcut::page_shortcuts_are_normalized_and_the_systems_own_are_refused`、`pages::tests::shortcut::cycling_uses_the_saved_shortcuts_and_the_defaults_for_bad_ones`
- 11. the translation page comes last in the page shortcuts, and only when it is an… → `pages::tests::order::an_empty_layout_keeps_the_declared_order`
- 12. pages the system lacks are switched off and the island skips them → `pages::tests::order::a_page_that_is_gone_falls_back_to_the_first_one_that_can_be_shown`；系统没有的页就是 `enabled: false`
- 15. a first-run hint widens the island past the usual cap, up to 460px → `bar::tests::width::a_notice_widens_the_island_past_the_usual_cap_up_to_460px`

#### `notch-header-overflow.test.mjs`（5 条：搬 5）

- 1. all tabs stay visible when they fit without a more button → `pages::tests::header::beside_the_notch_all_tabs_stay_when_they_fit_without_a_more_button`
- 2. overflow reserves room for the more trigger so visible tabs and trigger fit… → `pages::tests::header::beside_the_notch_overflow_reserves_room_for_the_more_button`
- 3. a single narrow last tab that fits on its own is never hidden behind a wider… → `pages::tests::header::a_narrow_last_tab_that_fits_is_never_hidden_behind_a_wider_more_button`
- 4. very narrow width puts every tab into the overflow menu → `pages::tests::header::a_very_narrow_notch_wing_puts_every_tab_into_the_menu`
- 5. overflow menu max height clamps inside short expanded panels and caps at the… → `pages::tests::header::the_overflow_menu_stays_inside_a_short_panel`

#### `notch-text.test.mjs`（11 条：搬 7，不搬 4）

- 3. an always-on row takes the first such line in priority order; hidden kinds go… → `bar::tests::line::book::the_lane_goes_first_then_the_users_order_then_the_newest`；只搬了一部分
- 4. a flashing kind takes the row only while it is flashing → `bar::tests::line::book::a_line_leaves_by_itself_after_the_time_of_its_lane`
- 6. a change is a new to-do or agent label, a new song for lyrics, or a line that… → `bar::tests::line::book::putting_the_same_line_again_changes_it_and_does_not_make_it_new`、`bar::tests::line::book::asking_for_the_very_same_line_again_does_not_give_it_more_time`
- 7. an agent line that starts interjecting is a change, and calming down again is… → `bar::tests::line::book::a_line_that_starts_to_need_you_is_new_and_one_that_calms_down_is_not`
- 9. changes that land together drop below the notch one after another instead of… → `bar::tests::line::book::lines_that_land_together_take_turns_instead_of_hiding_each_other`、`bar::tests::line::book::a_newer_line_waits_until_the_one_showing_has_had_its_four_seconds`
- 10. an agent waiting for you stays below the notch until it is answered, letting… → `bar::tests::line::book::a_waiting_line_leaves_at_once_when_it_is_answered_or_the_island_is_opened`；等你处理的在最上面的车道，不再和别的轮流
- 11. lines that are gone or not set to drop below the notch leave the queue → `bar::tests::line::book::a_line_taken_away_before_its_turn_never_shows`

#### `page-arrows.test.mjs`（14 条：搬 12，不搬 2）

- 1. in the panel left and right turn the page and up closes it → `pages::tests::keys::in_the_panel_left_and_right_turn_the_page_and_up_closes_it`
- 2. on the collapsed island down and enter open it and nothing else does → `pages::tests::keys::on_the_bar_down_and_enter_open_it_and_nothing_else_does`
- 3. modifier combinations stay with the shortcuts that own them → `pages::tests::keys::modifier_combinations_stay_with_the_shortcuts_that_own_them`
- 4. in the panel tab turns to the next page and shift tab to the previous one → `pages::tests::keys::in_the_panel_tab_turns_to_the_next_page`、`pages::tests::keys::modifier_combinations_stay_with_the_shortcuts_that_own_them`
- 5. tab turns the page from a list or tab strip but not out of a filled text box → `pages::tests::keys::tab_turns_the_page_from_a_list_but_not_out_of_a_filled_text_box`
- 6. a held key turns only one page → `pages::tests::keys::a_held_key_turns_only_one_page`
- 7. keys a control already handled or the IME is composing are left alone → `pages::tests::keys::keys_a_control_handled_or_the_ime_is_composing_are_left_alone`
- 9. an empty text box does not stop the page arrows, a filled one keeps its keys → `pages::tests::keys::an_empty_text_box_does_not_stop_the_arrows_and_a_filled_one_keeps_its_keys`
- 10. fields whose arrows change a value keep them even when empty → `pages::tests::keys::fields_whose_arrows_change_a_value_keep_them`
- 11. a sideways swipe turns one page and the rest of the gesture does nothing → `pages::tests::swipe::a_sideways_swipe_turns_one_page_and_the_rest_of_it_does_nothing`
- 12. on a Mac trackpad a second swipe turns again while the first one's momentum… → `pages::tests::swipe::a_second_swipe_turns_again_while_the_first_ones_momentum_dies_out`
- 13. a mostly vertical scroll never turns the page → `pages::tests::swipe::a_mostly_vertical_scroll_never_turns_the_page`

#### `page-hover-gate.test.mjs`（8 条：搬 8）

- 1. a pointer that moves onto a page button counts → `pages::tests::hover::a_pointer_that_moves_onto_a_tab_counts_and_a_resting_one_does_not`
- 2. a button sliding under a resting pointer does not switch pages back and forth → `pages::tests::hover::a_pointer_that_moves_onto_a_tab_counts_and_a_resting_one_does_not`
- 3. a pointer passing over buttons must rest briefly before a page opens, even… → `pages::tests::hover::a_pointer_passing_over_tabs_must_rest_briefly_even_with_no_delay_set`
- 4. a move while the island still resizes waits for it to settle instead of being… → `pages::tests::hover::a_move_while_the_island_still_resizes_waits_for_it_to_settle`
- 5. a pointer sweeping across a page button on its way to the panel does not open… → `pages::tests::hover::a_pointer_sweeping_across_a_tab_on_its_way_to_the_panel_does_not_open_it`
- 6. after a page of another width opens, the button that slid under the pointer… → `pages::tests::hover::the_tab_that_slid_under_the_pointer_waits_until_the_pointer_leaves_it`
- 7. pages of the same width keep hover switching from one button to the next → `pages::tests::hover::pages_of_the_same_width_keep_hover_switching`
- 8. a new page change forgets the button blocked by the previous one → `pages::tests::hover::a_new_page_change_forgets_the_tab_blocked_by_the_previous_one`

#### `page-size.test.mjs`（6 条：搬 6）

- 1. pages use the base panel width and height unless they have a taller page… → `pages::tests::size::pages_use_the_panel_size_unless_they_declare_a_taller_one`
- 2. built-in list and official plugin pages use their default heights and follow… → `pages::tests::size::declared_heights_follow_the_panel_slider`
- 3. the Fuyu page follows the panel size both wider and narrower than six columns → `pages::tests::size::the_home_page_follows_the_panel_both_wider_and_narrower`
- 4. a size dragged on the island wins over the page default → `pages::tests::size::a_size_dragged_on_the_island_wins_over_the_page_default`
- 5. the widest page is the widest dragged size or the panel width, whichever is… → `pages::tests::size::the_widest_page_is_the_widest_dragged_size_or_the_panel`
- 6. when sharePageSize is enabled, regular pages read and write the Home panel… → `pages::tests::size::a_shared_size_is_the_home_size_and_the_pages_keep_their_own_for_later`

#### `stage-align.test.mjs`（2 条：搬 2）

- 1. right-docked top island keeps collapsed shell at original spot and clamps… → `place::tests::fit::right_and_left_near_edge_top_and_bottom_islands_expand_inside_work_area_and_collapse_back`；开合途中见「第二遍补上的」
- 2. left-docked and bottom-free islands clamp smoothly without changing roomy… → `place::tests::fit::free_floating_island_near_any_corner_expands_inside_work_area_and_preserves_roomy_positions`、`place::tests::fit::right_and_left_near_edge_top_and_bottom_islands_expand_inside_work_area_and_collapse_back`

#### `tuck-recall.test.mjs`（5 条：搬 5）

- 1. an idle-tucked island comes back when a hold condition turns on → `open::tests::tuck::an_idle_tucked_island_comes_back_when_something_holds_it`
- 2. an island the user tucked away stays tucked while held → `open::tests::tuck::an_island_the_user_tucked_away_stays_tucked`
- 3. nothing happens without a hold, when not tucked, or with idle tucking off → `open::tests::tuck::nothing_happens_without_a_hold_when_not_tucked_or_with_idle_tucking_off`
- 4. re-tucking after a peek keeps the original source → `open::tests::tuck::tucking_again_after_a_peek_keeps_who_tucked_it`
- 5. a later tuck replaces the source and opening the island clears it → `open::tests::tuck::a_later_tuck_replaces_who_tucked_it_and_showing_the_island_clears_it`

#### `wheel-page-switch.test.mjs`（11 条：搬 11）

- 1. normalizeWheelDelta converts lines and picks the dominant axis → `pages::tests::wheel::a_scroll_turns_lines_into_pixels_and_picks_the_main_axis`
- 2. stepPageIndex wraps around at both ends and preserves single-page index → `pages::tests::wheel::stepping_wraps_at_both_ends_and_a_single_page_stays`
- 3. wheel tracker accumulates up to 50px, swallows inertia for 450ms + 150ms… → `pages::tests::wheel::small_moves_add_up_and_inertia_is_swallowed`
- 4. wheel tracker uses shorter cooldown without 150ms extension for discrete… → `pages::tests::wheel::mouse_notches_have_a_shorter_pause`
- 5. wheel tracker unlocks immediately on reverse scroll during cooldown → `pages::tests::wheel::scrolling_back_unlocks_at_once`
- 6. wheel tracker uses shorter cooldown for scaled Windows WebView2 mouse wheel… → `pages::tests::wheel::notches_are_recognized_at_every_screen_scale`
- 7. wheel tracker keeps 450ms inertia lock for fractional or multi-frame trackpad… → `pages::tests::wheel::trackpad_bursts_keep_the_long_pause`
- 8. wheel tracker falls back to 450ms lock with 150ms extensions on rapid 16ms… → `pages::tests::wheel::a_fast_stream_of_whole_steps_still_turns_one_page`
- 9. handleHeaderWheelSwitch steps along visual header pages, loops at both ends… → `pages::tests::wheel::the_header_wheel_walks_the_visible_pages_and_loops`
- 10. matchesWheelModifier requires the exact configured modifier key and supports… → `pages::tests::wheel::over_the_panel_only_the_chosen_modifier_turns_pages`
- 11. handlePanelWheelSwitch ignores plain wheel, prevents default on modifier… → `pages::tests::wheel::over_the_panel_only_the_chosen_modifier_turns_pages`；和第 10 条合一；拦事件归 `shell/ui`

#### `packages/plugin-base/test/island-surface.test.mjs`（4 条：搬 4）

- 1. setLine, setGlow, setProgress, setHoverCard cap priorities and validate inputs → `arbiter::tests::gate::long_text_is_cut_with_a_mark`、`arbiter::tests::gate::every_part_has_a_usual_and_a_longest_time`；参数检查归 sdk 和 kernel
- 2. requestReveal enforces holdMs cap, 30s cooldown, policy switches, and clear… → `arbiter::tests::attention::expanding_and_flashing_keep_thirty_seconds_between_two`、`arbiter::tests::desk::expanding_and_flashing_are_cut_to_their_longest_time`、`arbiter::tests::desk::the_users_switches_win`
- 3. per-plugin write rate limit, partial clear, debounced changed event, and… → `arbiter::tests::gate::a_plugin_writes_at_most_thirty_times_in_ten_seconds`；250 毫秒合并见「第二遍补上的」
- 4. startHost installs island.surface/v1, validates declared commands, and clears… → `arbiter::tests::desk::stopping_a_plugin_clears_its_banners_but_not_its_count`；「命令要先声明」归 kernel

#### `packages/plugin-base/test/island-surface-ambient-review.test.mjs`（4 条：搬 3，不搬 1）

- 1. S1: setTint and tone changes are rate-limited to once per 30s and blocked by… → `arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`、`arbiter::tests::desk::the_users_switches_win`；缺「30 秒最多换一次」，余下见「漏了的」
- 4. M3: trail and tint preserve first-claim order within the same lane so… → `arbiter::tests::slot::refreshing_keeps_the_claim_and_a_new_claim_goes_to_the_back`、`arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`

#### `packages/plugin-base/test/island-surface-arbitration.test.mjs`（4 条：搬 4）

- 1. four-lane ranking orders privacy > elevated > active > background and clamps… → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`；四档改三档，档内优先级的数值取消
- 2. effectiveLane enforces elevated authorization and background demotion → `arbiter::tests::slot::a_demoted_plugin_falls_behind_the_others`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`；授权取消
- 3. arbitration prefers higher lane first and newer candidate within the same lane → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`、`arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`
- 4. attention quota allows 3 interrupts per 10 minutes, refunds on button click… → `arbiter::tests::attention::three_interrupts_fit_in_ten_minutes_and_the_fourth_waits_for_the_first_to_age`、`arbiter::tests::attention::a_click_gives_one_interrupt_back_and_clears_the_dismissals`、`arbiter::tests::attention::three_dismissals_in_a_row_demote_and_restoring_starts_clean`；一拆三

#### `packages/plugin-base/test/island-surface-guardrails.test.mjs`（4 条：搬 2，不搬 2）

- 2. mandatory TTL applies to non-background lanes while background allows… → `arbiter::tests::gate::every_part_has_a_usual_and_a_longest_time`、`arbiter::tests::slot::what_ran_out_is_gone`
- 3. attention quota, button refund, 3 consecutive dismissals auto-demote, DND… → `arbiter::tests::attention::three_interrupts_fit_in_ten_minutes_and_the_fourth_waits_for_the_first_to_age`、`arbiter::tests::attention::a_click_gives_one_interrupt_back_and_clears_the_dismissals`、`arbiter::tests::attention::three_dismissals_in_a_row_demote_and_restoring_starts_clean`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`

#### `packages/plugin-base/test/island-surface-interrupts.test.mjs`（6 条：搬 4，不搬 2）

- 2. showBanner validates grow tiers, max 2 declared command actions, DND, quota… → `arbiter::tests::banner::text_and_buttons_are_cut_and_a_question_without_an_answer_is_a_plain_banner`、`arbiter::tests::banner::a_banner_stays_at_most_fifteen_seconds`、`arbiter::tests::desk::acting_on_a_banner_gives_the_interrupt_back`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`；三种大小取消；勿扰从拒收改成补发
- 3. flashWings enforces 2s hard cap, auto-retract, DND and release cleanup → `arbiter::tests::desk::expanding_and_flashing_are_cut_to_their_longest_time`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`
- 4. requestPage rejects foreign and built-in pages and gates urgent tier with… → `arbiter::tests::attention::every_kind_of_interrupt_spends_the_same_quota`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`；加急授权取消；「只能跳自己的页」见「拿不准」
- 5. setStatus enforces permission + opt-in, arbitrates single slot across… → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`、`arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`

#### `packages/plugin-base/test/island-surface-interrupts-review.test.mjs`（7 条：搬 5，不搬 2）

- 1. S1: flashWings enforces 30s cooldown, shared attention quota, DND/demotion… → `arbiter::tests::attention::expanding_and_flashing_keep_thirty_seconds_between_two`、`arbiter::tests::attention::every_kind_of_interrupt_spends_the_same_quota`、`arbiter::tests::desk::stopping_a_plugin_clears_its_banners_but_not_its_count`
- 2. M1 host: setStatus rate-limits state changes to 10s, gates blink by elevated… → `arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`；只搬了先到先得；闪烁授权取消；「10 秒最多变一次」见「拿不准」
- 5. M6 host: turning off master surface switch also disables urgentPage and… → `arbiter::tests::desk::the_users_switches_win`
- 6. N1 host: alternating setStatus and clear cannot bypass the 10s status cooldown → `arbiter::tests::gate::a_quick_clear_and_set_keeps_what_is_shown`、`arbiter::tests::gate::deferred_changes_merge_to_the_last_value`
- 7. N1 host: a clear inside the cooldown is cancelled by a later set and counts… → `arbiter::tests::gate::going_back_to_the_shown_value_cancels_the_pending_change`

#### `packages/plugin-base/test/island-surface-review-fixes.test.mjs`（5 条：搬 4，不搬 1）

- 3. M2 & L5: restorePlugin rejects stale setPolicy re-demotion and setPolicy… → `arbiter::tests::attention::three_dismissals_in_a_row_demote_and_restoring_starts_clean`、`arbiter::tests::desk::a_demotion_survives_a_restart`
- 4. M4 & N6: DND blocks setGlow while preserving setLine drop/always on host for… → `arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`；主行那半 M3
- 5. L1, L2, L6, L10: percent-encoded traversal rejected, repeated dismiss… → `arbiter::tests::attention::three_dismissals_in_a_row_demote_and_restoring_starts_clean`、`arbiter::tests::desk::stopping_a_plugin_clears_its_banners_but_not_its_count`

#### `packages/plugin-base/test/island-surface-visual-gate.test.mjs`（5 条：搬 5）

- 1. trail icon alternating every 340ms shows at most one change per 5s and ends… → `arbiter::tests::gate::an_icon_that_alternates_shows_one_change_per_gap_and_ends_on_the_last_value`
- 2. side row set/clear toggling is coalesced and a rapid clear-then-set keeps the… → `arbiter::tests::gate::a_quick_clear_and_set_keeps_what_is_shown`
- 3. badge text alternating during dnd is frozen and applied once after dnd ends → `arbiter::tests::gate::changes_while_frozen_wait_and_apply_once`
- 4. a deferred change is merged to the last value and applied when the gap elapses → `arbiter::tests::gate::deferred_changes_merge_to_the_last_value`
- 5. reverting to the visible value cancels the pending change → `arbiter::tests::gate::going_back_to_the_shown_value_cancels_the_pending_change`

#### `tests/unit/plugin/island-surface-ambient-review.test.mjs`（4 条：搬 3，不搬 1）

- 1. S1 bridge: DND, demotion, glow off, and motion/tint toggle disable plugin… → `arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`、`arbiter::tests::desk::the_users_switches_win`
- 3. M3 bridge and aggregation: trail/tint honor lane priority + first-claimant… → `arbiter::tests::slot::refreshing_keeps_the_claim_and_a_new_claim_goes_to_the_back`、`arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`；「内置染色盖过插件」取消

#### `tests/unit/plugin/island-surface-bridge.test.mjs`（6 条：搬 1，不搬 5）

- 2. per-plugin surface preferences independently gate surface, glow, and reveal → `arbiter::tests::desk::the_users_switches_win`

#### `tests/unit/plugin/island-surface-bridge-guardrails.test.mjs`（3 条：搬 2，不搬 1）

- 1. four-lane bridge arbitration ranks elevated > active > background, newer wins… → `arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`、`arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`；四档改三档
- 2. bridge enforces DND silence, auto-demotion to background, independent hold… → `arbiter::tests::slot::a_demoted_plugin_falls_behind_the_others`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`、`arbiter::tests::desk::a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come`；封面和「别收」那半 M2

#### `tests/unit/plugin/island-surface-interrupt-bridge.test.mjs`（2 条：搬 1，不搬 1）

- 2. bridge maps showBanner grow tiers, actions, flashWings expiry, requestPage… → `arbiter::tests::banner::banners_come_one_at_a_time_in_the_order_they_arrived`、`arbiter::tests::slot::the_higher_lane_wins_and_then_the_users_order`、`arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`

#### `tests/unit/plugin/island-surface-interrupts-review.test.mjs`（2 条：搬 2）

- 2. M1, M2, M3, M4, M6, L5 bridge: source labels, blink gate, first-come ties, no… → `arbiter::tests::banner::banners_come_one_at_a_time_in_the_order_they_arrived`、`arbiter::tests::desk::the_users_switches_win`、`arbiter::tests::slot::what_rotates_shows_the_newest_and_what_stays_keeps_its_place`

#### `tests/unit/plugin/island-surface-review-fixes.test.mjs`（5 条：搬 2，不搬 3）

- 5. M4, L1, L7: DND silences glow/drop/always/hold/urgent, bridge blocks encoded… → `arbiter::tests::desk::quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere`；权限说明不适用，封面 M2

### Rust 侧

「同名」是指函数名和旧的一样。

#### `bottom_edge.rs`（3 条：搬 2，不搬 1）

- `the_stage_sits_on_the_bottom_of_the_work_area_and_tucks_below_it` → `place::tests::edges`（同名）
- `only_drops_near_or_below_the_bottom_snap` → `place::tests::edges`（同名）

#### `drag_grid.rs`（7 条：搬 7）

- `near_the_top_or_bottom_the_island_centres_horizontally_within_reach` → `place::tests::drag`（同名）
- `near_a_side_a_collapsed_island_centres_vertically` → `place::tests::drag`（同名）
- `a_side_shared_with_another_screen_does_not_pull` → `place::tests::drag`（同名）
- `stacked_upper_monitor_bottom_edge_still_snaps_to_center` → `place::tests::drag`（同名）
- `the_scale_widens_the_reach_in_physical_pixels` → `place::tests::drag`（同名）
- `the_island_belongs_to_the_screen_under_its_centre` → `place::tests::drag`（同名）
- `over_a_top_bar_top_snapping_uses_the_top_edge_while_sides_stay_in_the_work_area` → `place::tests::drag`（同名）

#### `drag_hint.rs`（3 条：搬 3）

- `hints_only_the_edge_the_island_would_snap_to` → `place::tests::drag`（同名）
- `the_hint_line_sits_on_the_screen_edge_inside_the_stage` → `place::tests::drag`（同名）
- `over_the_menu_bar_the_top_hint_shows_from_its_lower_edge_and_sits_on_the_screen_top` → `place::tests::drag`（同名）

#### `follow.rs`（3 条：搬 3）

- `a_display_counts_only_while_the_point_stays_on_it` → `place::tests::follow`（同名）
- `displays_without_an_area_are_left_out_and_order_does_not_matter` → `place::tests::follow`（同名）
- `following_waits_two_seconds_after_the_layout_changes` → `place::tests::follow`（同名）

#### `island_monitor.rs`（5 条：搬 5）

- `an_island_low_on_a_side_is_on_the_screen_it_shows_on` → `place::tests::island_screen`（同名）
- `an_island_halfway_up_a_side_keeps_its_screen` → `place::tests::island_screen`（同名）
- `an_island_across_two_screens_is_on_the_one_that_shows_more_of_it` → `place::tests::island_screen`（同名）
- `an_island_on_no_screen_has_none` → `place::tests::island_screen`（同名）
- `a_tucked_island_across_two_uneven_screens_stays_on_the_one_it_was_put_on` → `place::tests::island_screen`（同名）

#### `notch.rs`（11 条：搬 11）

- `collapsed_island_is_at_least_notch_plus_two_wings` → `place::tests::notch`（同名）
- `sizes_are_in_unscaled_layer_units` → `place::tests::notch`（同名）
- `a_message_drops_one_row_below_the_notch` → `place::tests::notch`（同名）
- `a_full_notch_ring_grows_the_island_below_the_notch_but_not_when_tucked` → `place::tests::notch`（同名）
- `tucked_island_hides_just_inside_the_notch` → `place::tests::notch`（同名）
- `notch_only_when_centered_flush_and_over_the_menu_bar` → `place::tests::notch`（同名）
- `a_notch_left_behind_by_a_drag_is_settled_again` → `place::tests::notch`（同名）
- `auto_form_fits_the_notch_only_on_a_screen_with_one` → `place::tests::notch`（同名）
- `chosen_forms_are_left_alone` → `place::tests::notch`（同名）
- `simulated_notch_is_240_by_32_with_a_30_percent_gap_and_scales` → `place::tests::notch`（同名）
- `tucked_simulated_notch_keeps_its_width_and_drops_no_row` → `place::tests::notch`（同名）

#### `position_guard.rs`（4 条：搬 4）

- `external_push_below_top_bar_is_blocked_for_flush_and_tucked_island` → `place::tests::guard`（同名）
- `internal_slides_and_explicit_downward_moves_are_allowed` → `place::tests::guard`（同名）
- `dragging_under_menu_bar_non_top_or_flat_work_area_are_not_blocked` → `place::tests::guard`（同名）
- `negative_monitor_coordinates_still_block_top_bar_push` → `place::tests::guard`（同名）

#### `position_screen_tests.rs`（20 条：搬 19，不搬 1）

- `an_island_whose_screen_is_away_is_judged_as_if_it_sat_at_home` → `place::tests::screens`（同名）
- `a_saved_place_is_not_touched_while_its_screen_is_away_and_lands_right_when_it_is_back` → `place::tests::screens`（同名）
- `a_docked_island_stays_on_its_edge_when_its_screen_changes` → `place::tests::screens`（同名）
- `a_docked_island_follows_its_own_screen_when_another_becomes_the_main_one` → `place::tests::screens`（同名）
- `an_island_docked_on_an_unplugged_main_screen_goes_back_to_it` → `place::tests::screens`（同名）
- `one_of_two_identical_screens_going_away_does_not_dock_the_island_on_the_other` → `place::tests::screens`（同名）
- `a_place_saved_before_screens_were_recorded_is_found_by_its_coordinates` → `place::tests::screens`（同名）
- `widening_the_stage_shifts_by_the_scale_of_the_screen_the_island_is_on` → `place::tests::screens`（同名）
- `identical_screens_stacked_on_each_other_are_told_apart` → `place::tests::screens`（同名）
- `what_is_saved_for_one_of_two_identical_screens_does_not_land_on_the_other_after_a_restart` → `place::tests::screens`（同名）
- `a_screen_list_that_is_empty_for_a_moment_decides_nothing` → `place::tests::screens`（同名）
- `an_island_on_one_of_two_identical_screens_follows_it_again_once_the_other_is_gone` → `place::tests::screens`（同名）
- `unplugging_both_identical_external_screens_does_not_hand_their_place_to_a_different_laptop_screen` → `place::tests::screens`（同名）
- `a_freely_placed_island_on_one_of_two_same_id_screens_with_different_scales_keeps_its_screen_across_restarts` → `place::tests::screens`（同名）
- `an_island_on_one_of_two_identical_screens_keeps_its_share_of_the_width_when_that_screen_changes_size` → `place::tests::screens`（同名）
- `an_island_at_the_bottom_of_one_of_two_identical_screens_stays_there_when_that_screen_gets_smaller` → `place::tests::screens`（同名）
- `an_island_goes_back_to_the_bottom_of_one_of_two_identical_screens_shorter_than_the_laptop` → `place::tests::screens`（同名）
- `a_main_screen_that_grows_up_to_the_far_edge_of_its_twin_does_not_take_the_twins_island` → `place::tests::screens`（同名）
- `an_island_goes_back_to_its_screen_when_identical_screens_left_one_by_one_and_return_together` → `place::tests::screens`（同名）

#### `screen_watch.rs`（8 条：搬 8）

- `listing_order_alone_is_not_a_change` → `place::tests::watch`（同名）
- `plugging_a_display_in_or_out_is_a_change` → `place::tests::watch`（同名）
- `moving_the_dock_or_changing_resolution_is_a_change` → `place::tests::watch`（同名）
- `a_notch_appearing_alone_is_a_change` → `place::tests::watch`（同名）
- `a_placement_that_failed_is_tried_again_on_the_next_look` → `place::tests::watch`（同名）
- `a_layout_change_is_looked_at_twice_and_then_the_thread_rests` → `place::tests::watch`（同名）
- `a_burst_of_changes_waits_for_the_last_one` → `place::tests::watch`（同名）
- `a_scale_message_places_again_once_after_a_layout_change_and_then_only_compares` → `place::tests::watch`（同名）

#### `side.rs`（6 条：搬 6）

- `only_drops_near_a_side_snap` → `place::tests::side`（同名）
- `a_side_shared_with_another_monitor_is_not_outer` → `place::tests::side`（同名）
- `the_column_panel_and_handle_share_a_center_line_and_stay_on_screen` → `place::tests::side`（同名）
- `a_collapsed_side_island_is_a_column_and_tucks_into_the_handle` → `place::tests::side`（同名）
- `a_tall_side_column_grows_the_stage` → `place::tests::side`（同名）
- `only_left_and_right_are_stored_sides` → `place::tests::side`（同名）

#### `taskbar.rs`（9 条：搬 9）

- `the_collapsed_island_ends_at_the_slot_and_sits_in_the_middle_of_the_bar` → `place::tests::taskbar`（同名）
- `a_slot_not_yet_resized_keeps_the_island_where_it_is` → `place::tests::taskbar`（同名）
- `only_an_open_island_on_the_bar_stays_raised` → `place::tests::taskbar`（同名）
- `the_panel_rises_from_the_top_of_the_bar_with_a_gap` → `place::tests::taskbar`（同名）
- `the_panel_moves_inward_near_the_edges_of_the_taskbar` → `place::tests::taskbar`（同名）
- `a_press_on_the_panel_above_the_bar_is_not_outside_the_island` → `place::tests::taskbar`（同名）
- `a_full_screen_app_leaves_the_island_in_its_slot_instead_of_above_the_bar` → `place::tests::taskbar`（同名）
- `falls_back_when_the_bar_is_hidden_full_or_on_a_side` → `place::tests::taskbar`（同名）
- `a_taskbar_position_keeps_its_flag_when_the_island_changes_monitor` → `place::tests::taskbar`（同名）

#### `tests.rs`（46 条：搬 44，不搬 1，漏 1）

- `top_docked_taskbar_pushes_island_below_the_work_area` → `place::tests::edges`（同名）
- `custom_position_survives_tuck_and_reveal` → `place::tests::tuck`（同名）
- `a_dragged_island_slides_out_of_its_tuck_at_the_top_edge` → `place::tests::tuck`（同名）
- `notch_has_flat_top_and_rounded_bottom_at_all_scales` → `place::tests::hit`（同名）
- `default_notch_stays_at_top_when_expanding` → `place::tests::tuck`（同名）
- `compact_messages_and_mail_reader_keep_the_correct_cursor_boundary` → `place::tests::hit`（同名）
- `detached_island_rounds_top_corners` → `place::tests::hit`（同名）
- `docked_island_does_not_capture_cursor_outside_its_sides` → `place::tests::hit`（同名）
- `tuck_and_reveal_move_monotonically_between_physical_positions` → `place::tests::slide`（同名）
- `corner_radius_setting_scales_every_hit_test_radius` → `place::tests::hit`（同名）
- `squircle_corners_take_the_area_css_draws_beyond_a_circle` → `place::tests::hit`（同名）
- `an_update_heading_where_the_slide_ends_lets_it_finish` → `place::tests::slide`（同名）
- `the_island_follows_only_when_asked_and_only_while_collapsed` → `place::tests::follow`（同名）
- `banner_rect_takes_its_own_area_only` → `place::tests::hit`（同名）
- `popup_width_narrows_the_expanded_hit_area` → `place::tests::hit`（同名）
- `a_wide_plugin_page_fits_the_island_window_at_any_scale` → `place::tests::size`（同名）
- `the_collapsed_bar_widens_up_to_the_monitor_and_its_stage_still_fits` → `place::tests::size`（同名）
- `a_bottom_docked_island_sits_at_the_bottom_of_its_stage` → `place::tests::hit`（同名）
- `passthrough_polling_slows_down_when_hidden_or_far_from_stage` → `place::tests::pointer`（同名）
- `tuck_styles_position_and_hit_test_across_dpi_scales` → `place::tests::tuck`（同名）
- `custom_tuck_lip_height_and_width_follow_hit_testing_across_dpi_scales` → `place::tests::tuck`（同名）
- `shortcut_focus_survives_hover_release_and_restores_on_collapse` → shell/native 的 `rules::focus::tests::asking_for_the_keyboard_outlives_the_hover_that_came_first`
- `dimmed_passthrough_ignores_island_clicks_only_while_collapsed_and_untucked` → `place::tests::pointer`（同名）
- `game_passthrough_lets_clicks_through_only_the_tucked_strip` → `place::tests::pointer`（同名）
- `cursor_near_island_and_dim_wake_tracker_handle_approach_and_parked_cursor` → `place::tests::pointer`（同名）
- `ordinary_open_and_close_skip_stage_geometry_until_stage_inputs_change` → `place::tests::state`（同名）
- `a_hidden_side_handle_only_catches_the_edge_strip` → `place::tests::hit`（同名）
- `a_grown_message_preview_takes_clicks_on_its_whole_height` → `place::tests::hit`（同名）
- `the_collapsed_height_stays_between_the_bar_and_its_ceiling` → `place::tests::size`（同名）
- `the_stage_keeps_one_width_across_pages_of_different_widths` → `place::tests::size`（同名）
- `resize_reach_grows_the_stage_until_it_is_cleared` → `place::tests::size`（同名）
- `collapsed_stage_height_shrinks_safely_and_expands_for_popups` → `place::tests::size`（同名）
- `preview_mode_uses_preview_dimensions_radius_and_hit_tests_cleanly` → `place::tests::hit`（同名）
- `stacked_monitors_clip_lower_top_tuck_without_entering_upper_screen` → `place::tests::tuck`（同名）
- `stacked_monitors_clip_upper_bottom_tuck_without_entering_lower_screen` → `place::tests::tuck`（同名）
- `bottom_position_center_stays_on_upper_monitor_at_high_scale` → `place::tests::tuck`（同名）
- `point_in_notch_handles_rounding_inverted_top_radius_bounds_without_panicking` → `place::tests::hit`（同名）
- `stage_shrink_delay_scales_with_motion_speed_and_clamps_out_of_range_values` → `place::tests::size`（同名）
- `custom_position_restores_only_before_initial_hydration_or_reset` → `place::tests::state`（同名）
- `an_island_whose_display_is_gone_fits_the_notch_on_the_home_screen` → `place::tests::state`（同名）
- `right_and_left_near_edge_top_and_bottom_islands_expand_inside_work_area_and_collapse_back` → `place::tests::fit`（同名）
- `left_and_right_docked_side_islands_expand_inside_work_area_across_resolutions_and_scales` → `place::tests::fit`（同名）
- `free_floating_island_near_any_corner_expands_inside_work_area_and_preserves_roomy_positions` → `place::tests::fit`（同名）
- `tucked_island_on_any_edge_remains_assigned_to_its_display_across_multi_monitor_layouts` → `place::tests::fit`（同名）

#### `top_edge.rs`（8 条：搬 8）

- `default_position_is_attached_only_without_a_margin` → `place::tests::edges`（同名）
- `custom_position_is_attached_only_when_flush_with_the_top` → `place::tests::edges`（同名）
- `drops_near_the_top_snap_flush_and_others_stay` → `place::tests::edges`（同名）
- `the_top_edge_is_the_screen_top_over_the_menu_bar_and_the_work_area_under_it` → `place::tests::edges`（同名）
- `over_the_menu_bar_a_drop_at_its_lower_edge_still_snaps_to_the_screen_top` → `place::tests::edges`（同名）
- `a_drop_anywhere_above_the_top_edge_snaps_back_to_it` → `place::tests::edges`（同名）
- `an_island_dropped_off_the_top_belongs_to_the_nearest_screen_under_it` → `place::tests::edges`（同名）
- `a_drop_within_forty_points_of_the_centre_goes_home` → `place::tests::edges`（同名）

#### `outside_click.rs`（3 条：搬 2，不搬 1）

- 1. `only_a_new_press_outside_the_card_counts` → app/fuyu 的 `island::tests::a_press_beside_the_shape_is_outside`；「按住不放不算」不用测：系统给的是按下那一刻
- 2. `a_press_beside_or_below_the_card_is_outside_though_the_window_reaches_there` → app/fuyu 的 `island::tests::a_press_beside_the_shape_is_outside`

#### `topmost_guard_tests.rs`（11 条：搬 7，漏 4）

- 2. `the_island_stops_rising_over_a_window_that_keeps_coming_back_on_top` → shell/native 的 `rules::topmost::tests::a_window_that_keeps_coming_on_top_wins_after_five_raises`、shell/native 的 `rules::topmost::tests::a_gap_without_a_cover_starts_the_count_again`
- 4. `top_bar_geometry_matches_full_width_top_inset_bars_and_rejects_menus` → shell/native 的 `rules::topmost::tests::a_bar_along_the_top_is_told_from_a_floating_ball`；坐标是负数的副屏没测
- 7. `restores_topmost_when_island_loses_topmost_style_even_without_topmost_cover` → shell/native 的 `rules::topmost::tests::a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone`、shell/native 的 `rules::topmost::tests::tries_older_than_a_minute_do_not_count`
- 8. `caps_repeated_topmost_restores_within_sixty_seconds_without_spamming_logs` → shell/native 的 `rules::topmost::tests::a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone`、shell/native 的 `rules::topmost::tests::getting_the_place_back_from_outside_starts_over`、shell/native 的 `rules::topmost::tests::a_fullscreen_program_or_a_hidden_island_clears_everything`
- 9. `deduplicates_repeated_topmost_restore_failures_until_recovery` → shell/native 的 `rules::topmost::tests::a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone`；只搬了「不重复记」；抬不上去的失败日志新版没有
- 10. `never_restores_or_raises_when_behind_fullscreen_hidden_or_taskbar_owned` → shell/native 的 `rules::topmost::tests::a_fullscreen_program_or_a_hidden_island_clears_everything`
- 11. `logs_cover_raise_on_state_changes_and_logs_give_up_once_after_five_attempts` → shell/native 的 `rules::topmost::tests::a_window_that_keeps_coming_on_top_wins_after_five_raises`

## M2 搬上的

### 贴边和全屏避让（规则）

- `game-mode-apps.test.mjs` 第 1–5、7、8、10–18 条（20 条里 16 条）→ `open::tests::apps`、`open::tests::scenes`
- `game-mode-tuck.test.mjs` 7 条 → `open::tests::scenes`：`an_island_opened_and_closed_in_full_screen_goes_away_again_and_returns_at_the_end`、`an_island_the_user_tucked_stays_tucked_unless_they_used_it_in_full_screen`、`a_peek_does_not_make_it_forget_and_what_the_user_does_is_left_alone`
- `hover-focus.test.mjs` 第 9、10 条 → `open::tests::scenes::an_app_on_another_screen_keeps_the_island_quiet_but_where_it_is`
- `tuck-mode.test.mjs` 第 2–6 条 → `open::tests::scenes`：`each_way_can_be_picked_from_any_settings_and_leaves_the_list_alone`、`coming_back_from_never_brings_back_the_scenes_chosen_before`、`switching_off_the_last_scene_by_hand_is_remembered_like_picking_never`、`remembered_scenes_with_nothing_left_to_tuck_for_fall_back_to_full_screen`
- `tuck-lip.test.mjs` 第 1–4 条 → `settings::tuck::tests`
- `island-automation.test.mjs` 第 3–5 条 → `open::tests::tuck`：`idle_tucking_is_opt_in_and_doing_anything_starts_the_wait_again`、`while_the_user_is_busy_the_wait_starts_over_and_goes_on_afterwards`；按着鼠标、正在拼音输入由界面不让它计时
- `useTuckedHoverOpen.ts`、`useTuckPeek.ts` 旧版没有测试，规则照搬并补了 → `open::tests::tuck`

### 「有事，别收」

- `packages/plugin-base/test/island-surface-followup.test.mjs` 第 3–7 条、`packages/plugin-base/test/island-surface-review-fixes.test.mjs` 第 1 条 → `arbiter::tests::hold`
- 有意改：不占打断的次数；用户给插件开了「有事时别收」就不限时（shell-framework.md 第三节）

### 拖文件进岛

- `drag_passthrough.rs` 第 1 条 → `shell/ui::tests::files::files_do_nothing_while_nobody_takes_them`；第 2 条（从岛里往外拖不穿透）不用搬：新版只在系统报「有文件拖进来」时才让开，不靠鼠标按下的位置猜
- `tests/unit/plugin/island-drop-gateway.test.mjs` 不在这份对照的 966 条里；「拖进来开页、离开还原、放下交出去」→ `shell/ui::tests::files`。旧版几家都要时先不开页；新版开用户页面顺序里第一个能用的，开着的页自己收文件时不换页

### 岛看不见时改发系统通知

旧版在 `src/desktop/tauri/crates/fuyu-kernel/src/{outlet,reminders}_tests.rs`（不在岛的 966 条里），并入 `arbiter`：

- `outlet_tests.rs` 第 1、3、8 条（岛开着不发通知、关岛改发、再开收回、反复开关不重发）→ `arbiter::tests::outlet::each_banner_toasts_at_most_once_unless_its_words_or_buttons_change_or_it_returns_anew`、`arbiter::tests::desk::the_nine_combinations_of_banner_kind_and_room_follow_the_table`
- `outlet_tests.rs` 第 2、4 条（全屏让位与勿扰暂停）→ `arbiter::tests::outlet::held_by_quiet_first_toasts_only_after_quiet_ends`、`arbiter::tests::outlet::starting_quiet_leaves_hanging_toasts_up_and_holds_new_ones_until_quiet_ends`、`arbiter::tests::outlet::quiet_and_room_changes_in_any_order_deliver_to_where_the_island_ends_up`
- `outlet_tests.rs` 第 7 条（短消息过路不留）→ `arbiter::tests::outlet::returning_to_open_retracts_toasts_keeps_staying_ones_and_expires_only_delivered_ephemeral_ones`
- `outlet_tests.rs` 第 9 条（超过 3 条合并成汇总、处理后更新或收起）→ `arbiter::tests::outlet::more_than_three_pending_toasts_fold_the_older_ones_and_update_or_close_as_they_leave`
- `reminders_tests.rs` 第 1、7 条（同 id 原地更新、内容变了或撤回重发才再弹）→ `arbiter::tests::outlet::each_banner_toasts_at_most_once_unless_its_words_or_buttons_change_or_it_returns_anew`、`arbiter::tests::outlet::leaving_the_queue_closes_only_toasts_that_are_actually_hanging`
- 新版补充（一分钟 20 条限速、关岛时不停留的每插件上限 20 条、发送失败不重试且回岛补弹、乱序几千步不丢不重发）→ `arbiter::tests::outlet::a_plugin_sends_at_most_twenty_non_timer_toasts_a_minute_and_waits_for_the_rest`、`arbiter::tests::outlet::non_staying_banners_away_from_the_island_keep_only_the_newest_twenty_per_plugin`、`arbiter::tests::outlet::a_refused_toast_is_not_closed_or_retried_and_still_shows_on_the_island_when_it_opens`、`arbiter::tests::fuzz::random_steps_never_drop_staying_reminders_repeat_toasts_or_close_unshown_ones`

### 悬停卡、手势、竖条、拖边和触感

规则都在 `shell/core`。收起条的双击、中键、滚轮（`shell/ui::tests::gestures`）以及悬停卡（`shell/ui::tests::peek`、`app/fuyu` 的 `hovered::`、`shell/settings` 的 `island::peek::tests`）都已经接到界面；竖条和拖边的界面还没做。

- `hover-card-placement.test.mjs` 6 条 → `place::tests::card` 6 条
- `hover-preview.test.mjs` 7 条（旧版按名字猜一条属于「音乐」还是「待办」，新版每个插件自己交一张卡，先后按车道与插件次序排，官方和第三方一样）：
  - 1. previewWidth grows collapsed width by 40, never shrinks below collapsed width, and widens for dual layout → `bar::tests::peek::it_is_a_little_wider_than_the_bar_and_never_narrower`
  - 2. previewHeight scales from collapsed bar height without clipping tall bars → `bar::tests::peek::it_hangs_below_a_bar_of_any_height`
  - 3. buildPreviewCards orders by priority, pins urgent items, and falls back to clock when empty → `bar::tests::peek::an_urgent_card_comes_first_and_does_not_make_way`、`bar::tests::peek::the_day_and_clock_follow_the_local_offset_and_know_when_the_next_minute_starts`、`shell/ui::tests::peek::an_urgent_card_leads_until_it_expires_and_auto_expand_opens_the_panel`、`shell/ui::tests::peek::dual_layout_empty_states_notch_clamping_and_sung_lyrics_work_during_peek`
  - 4. buildPreviewCards consumes structured hoverCards, respects configured source filter/order, and handles empty actions → `bar::tests::peek::the_users_order_decides_and_what_was_hidden_stays_away`、`bar::tests::peek::cards_take_turns_unless_that_is_switched_off`、`shell/ui::tests::peek::clicking_a_button_keeps_the_card_while_clicking_the_card_or_bar_acts_or_expands`、`shell/ui::tests::peek::dual_layout_empty_states_notch_clamping_and_sung_lyrics_work_during_peek`、`app/fuyu` 的 `plugins::convert::tests::a_hover_card_takes_its_cover_sealed_buttons_and_page_or_action`
  - 5. matchHoverCardForChip resolves rich cards for hovered collapsed bar chips → `bar::tests::peek::an_item_under_the_pointer_brings_the_card_about_it`、`shell/ui::tests::peek::pointing_at_a_bar_item_shows_its_plugin_card_while_bar_buttons_hold_back_peek`
  - 6. aggregateContributions collects and sorts hoverCards by urgency then priority → `bar::tests::peek::one_plugin_has_one_card`、`bar::tests::peek::an_urgent_card_comes_first_and_does_not_make_way`、`shell/ui::tests::peek::an_urgent_card_leads_until_it_expires_and_auto_expand_opens_the_panel`
  - 7. normalizeHoverPreviewSettings preserves valid config and sanitizes invalid values → `bar::tests::peek::the_choices_are_kept_and_missing_ones_are_the_usual`、`settings::tests::values_out_of_range_are_brought_back`、`shell/settings` 的 `island::peek::tests::preview_rows_appear_only_when_preview_is_chosen_and_keep_every_choice`
- `collapsed-gestures.test.mjs` 第 1、3、4 条 → `bar::tests::gestures`；第 2 条是存取，归 kernel
- `side-column.test.mjs` 8 条 → `bar::tests::column` 8 条
- `island-resize.test.mjs` 第 1–7、9 条和 `resize.rs` 2 条 → `place::tests::resize`；`island-resize.test.mjs` 第 8 条是网页里点在哪个元素上出菜单，新版不适用
- `hover_haptic.rs` 4 条 → `open::tests::haptic`；让触控板震一下归 `shell/native`，只有 Mac 有

### 仍不搬

- `game-mode-apps.test.mjs` 第 6 条：两份名单在新版是两个字段；第 9 条：旧存档的写法；第 19、20 条：归待办插件
- `tuck-mode.test.mjs` 第 1、7 条，`tuck-lip.test.mjs` 第 5 条：旧设置迁移和坏数据，归 `app/migrate`
- `island-automation.test.mjs` 第 1、2 条：待办轮换，归待办插件
- `edge_hover_tests.rs` 10 条不在这份对照里：讲的是岛离屏幕边有一道缝时的悬停。新版的岛现在只贴顶，窗口不动只动形状，没有缝；做「不贴边」的岛时要照它的规则写
- `tuck-hold.test.mjs` 5 条：按功能名写死的四个开关，有意取消，改成插件自己说

## M1 不搬的

### 整份不搬

| 旧文件 | 条数 | 是什么 | 去向 |
|---|---|---|---|
| `bar-mirror.test.mjs` | 4 | 网页把任务栏岛的画面抄给另一个窗口 | M4 任务栏岛，新版同进程，多半不用 |
| `center-pattern.test.mjs` | 9 | 中心图案 | M4 |
| `collapsed-overflow-hooks.test.mjs` | 9 | React 循环和 DOM 量宽；装箱规则已在 `bar::pill`、`bar::lanes` | 不适用 |
| `companion-windows.test.mjs` | 2 | 侧边翼和桌面组件的窗口 | M4 |
| `cover-color.test.mjs` | 7 | 从封面取色 | `app/kit` 或音乐插件 |
| `custom-panels.test.mjs` | 17 | 主页看板 | M3 |
| `empty-island.test.mjs` | 6 | 首页空态和打招呼；插件宿主的状态已取消 | M3 首页，拿不准 |
| `first-hints.test.mjs` | 8 | 小贴士 | `shell/ui`，里程碑没写 |
| `glass-backdrop-migration.test.mjs` | 6 | 旧设置迁移 | `app/migrate` |
| `glass-capture-hub.test.mjs` | 4 | 毛玻璃 | 界面 |
| `glass-frame.test.mjs` | 10 | 毛玻璃 | 界面 |
| `glass-palette.test.mjs` | 6 | 流动玻璃的颜色 | 界面 |
| `idle-dim.test.mjs` | 4 | 闲置变淡；两条是设置默认值 | `shell/ui` 和 kernel，里程碑没写 |
| `island-core-copy.test.mjs` | 3 | 网页文案的打包 | 不适用 |
| `island-entry.test.mjs` | 5 | 后端给网页窗口发事件的入口 | 不适用 |
| `island-form-migration.test.mjs` | 5 | 旧设置迁移；第 5 条「自动形态先按顶部排」和 `place::tests::notch::auto_form_fits_the_notch_only_on_a_screen_with_one` 相近 | `app/migrate` |
| `island-idle-animations.test.mjs` | 4 | 中心图案和毛玻璃的闲时动画 | M4 |
| `island-ink.test.mjs` | 5 | 文字颜色和主题 | `app/kit` |
| `island-outline.test.mjs` | 5 | 外形描边和圆角的画法 | `shell/ui` 的 `outline.rs` |
| `island-overlay-dismiss.test.mjs` | 5 | React 弹层；「岛收起时弹层一起关」到 M2 弹窗底座时要重写 | 不适用 |
| `island-panel-awake.test.mjs` | 6 | React 面板的休眠和预热 | 不适用 |
| `island-reopen-paths.test.mjs` | 2 | 网页窗口的重开，源码扫描 | 不适用 |
| `island-runner-allowlist.test.mjs` | 3 | 源码扫描 | 不适用 |
| `island-spotlight.test.mjs` | 6 | 装完插件后在岛上点亮它 | M3 或 M4，随插件管理 |
| `jelly-lively.test.mjs` | 5 | 中心图案（水母） | M4 |
| `level-popup.test.mjs` | 2 | 音量和亮度提示 | 系统提示插件 |
| `menu-bar-placement.test.mjs` | 4 | 旧设置迁移；设置搜索那条到 M3 | `app/migrate` |
| `mini-ring.test.mjs` | 6 | 小圆环的画法 | `app/kit` 的 `progress`（那边有同类测试） |
| `motion-tokens.test.mjs` | 2 | CSS 变量 | 不适用 |
| `notch-glow-sources.test.mjs` | 4 | AI 会话、音乐、消息各自的光 | 各插件 |
| `notch-rim.test.mjs` | 9 | 刘海描边 | M4 |
| `notch-ring.test.mjs` | 10 | 刘海光圈和切桌面的扫光 | M4 |
| `notch-settings.test.mjs` | 10 | 刘海描边和光圈的设置 | M4 |
| `notice-rim-pulse.test.mjs` | 9 | 来消息时边缘闪光 | 界面，里程碑没写，拿不准 |
| `page-icon-value.test.mjs` | 7 | 设置里选页图标；读旧值归 `app/migrate` | M3 |
| `page-switch.test.mjs` | 9 | 换页动画的画法和设置 | `shell/ui`，拿不准 |
| `panel-board-drag.test.mjs` | 7 | 主页看板的拖放 | M3 |
| `panel-fade.test.mjs` | 7 | 面板淡出的画法和设置 | 界面 |
| `panel-free-snap.test.mjs` | 6 | 主页看板的吸附 | M3 |
| `panel-no-scrollbar.test.mjs` | 1 | CSS 扫描 | 不适用 |
| `panel-paging.test.mjs` | 8 | 主页看板的分页 | M3 |
| `pixel-jellyfish.test.mjs` | 13 | 中心图案（水母） | M4 |
| `reduced-motion.test.mjs` | 5 | CSS 扫描；减少动画的规则在 `motion::preset` | 不适用 |
| `row-menu-place.test.mjs` | 6 | 菜单弹在哪 | `app/kit` 弹层，M2 弹窗底座 |
| `row-menu-target.test.mjs` | 2 | DOM 事件 | 不适用 |
| `side-dock-action-slot.test.mjs` | 2 | 侧边翼按钮 | M4 |
| `side-docks.test.mjs` | 12 | 侧边翼 | M4 |
| `strip-geometry.test.mjs` | 14 | 主页看板的格子 | M3 |
| `taskbar-bar.test.mjs` | 3 | 任务栏岛的界面；抬高的规则已在 `place::tests::taskbar::only_an_open_island_on_the_bar_stays_raised` | M4 任务栏岛 |
| `tray-mark.test.mjs` | 2 | 托盘图标的画法 | `app/fuyu` 的托盘 |
| `tray-menu.test.mjs` | 13 | 托盘卡 | M3 |
| `widget-entrance.test.mjs` | 5 | 组件的进场动画 | M3 |
| `window-services-layers.test.mjs` | 2 | 网页的服务代理 | 不适用 |
| `window-services-map.test.mjs` | 2 | 网页的按需加载 | 不适用 |
| `drag_follow_macos.rs` | 1 | Mac 上拖动 | M2，`shell/native` |
| `expand_shortcut.rs` | 1 | 快捷键展开时的键盘焦点 | `shell/native` 和 `shell/ui`，M2 焦点其余部分 |
| `follow_point_macos.rs` | 2 | 多屏时跟随指针 | M2，`shell/native` |
| `glass_capture.rs` | 7 | 毛玻璃 | 界面 |
| `glass_macos.rs` | 3 | 毛玻璃 | 界面 |
| `layer.rs` | 5 | 上层和下层的切换 | M2，`shell/native` |
| `passthrough_macos.rs` | 3 | Mac 的穿透和缓存 | `shell/native` 的 Mac 部分，还没有测试 |
| `plugin_requests.rs` | 1 | 插件请求开页时叫出岛 | kernel 和 `shell/ui` |
| `screen.rs` | 1 | Mac 每块屏按自己的缩放换算 | `shell/native` 的 Mac 部分，还没有测试 |
| `shortcuts.rs` | 2 | 快捷键的注册和旧默认值 | kernel 和 `app/migrate` |
| `space_switch.rs` | 4 | 切桌面的扫光 | M4 |
| `taskbar_drag.rs` | 2 | 任务栏岛的拖放虚框 | M4 |
| `visibility_watch.rs` | 2 | 岛看不见时的诊断日志 | `app/fuyu`，拿不准要不要 |
| `watch.rs` | 4 | 轮询间隔和网页启动的兜底 | 不适用：改用定时器，没有网页要等 |

### 只有几条不搬

#### `blank-click.test.mjs`（7 条：搬 6，不搬 1）

- 1. hasOpenOverlay queries OPEN_OVERLAY_TARGET on the given root：DOM 选择器，不适用

#### `collapsed-items.test.mjs`（12 条：搬 11，不搬 1）

- 12. unread messages are not offered while every chat source is off：聊天来源全关时不给未读条目：归消息插件

#### `collapsed-menu.test.mjs`（10 条：搬 7，不搬 3）

- 1. a collapsed bar item may carry a label for the menu：插件协议的元数据；Rust 里是 `MenuItem.label` 字段
- 9. the island window's dictionary carries the built-in item names the menu shows：网页窗口的词典，不适用
- 10. activeUsageGaugeIds registers only enabled usage providers and active…：用量环：归用量插件

#### `collapsed-opens.test.mjs`（7 条：搬 6，不搬 1）

- 1. island.collapsed/v1 lists opens among its metadata：插件协议的元数据，不适用

#### `hover-action-zone.test.mjs`（8 条：搬 7，不搬 1）

- 8. scrollable collapsed message previews are covered by action zone selectors：CSS 选择器，不适用

#### `hover-focus.test.mjs`（14 条：搬 13，不搬 1）

- 14. openIslandPageWithFocus opens the page, shows a hidden island, and takes…：先开页再拿键盘：归 `shell/ui`（`Island::open_at` 是这个次序，还没有测试）

#### `island-contributions.test.mjs`（12 条：搬 7，不搬 5）

- 2. writing the same contributions again does not notify：同样内容再写不通知：归 kernel 或 `shell/ui`，见「拿不准」
- 4. settle marks the table once：网页启动时的「已就绪」标记，不适用
- 7. the other kinds are folded into one view：网页的合并视图，不适用
- 8. updating one contribution reuses unchanged style.vars and slot collections：React 对象复用，不适用
- 10. an unchanged glow and playback keep their identity so the notch ring does not…：React 对象复用，不适用

#### `island-hover.test.mjs`（11 条：搬 9，不搬 2）

- 6. hover haptic defaults off with light strength and rejects unknown strengths…：触感：M2，设置归 kernel
- 8. legacy expandTrigger and clickCollapseOnLeave derive collapseMode without…：旧设置推导：归 `app/migrate`

#### `island-plugin-pages.test.mjs`（8 条：搬 2，不搬 6）

- 3. page shortcuts reach plugin pages in header order, before the bell, and…：有意改：没有内置页，也就没有「插件不能排到内置页前面」
- 4. a plugin page whose enabled() throws stays out instead of breaking the header：网页里 `enabled()` 抛错，不适用
- 5. page titles follow the interface language and fall back sensibly：页名的语言：归 kernel 和 `shell/ui`
- 6. plugin display names come from the host's status list and ignore entries…：插件显示名：归 kernel
- 7. when a dormant plugin wakes up under a different page id, resolveIslandPage…：休眠后换页 id，不适用：页写在清单里，id 不变
- 8. dormant page placeholders stay mounted while waking and while island client…：休眠占位：归 `shell/ui`（`Standing`）和 kernel

#### `island-window.test.mjs`（20 条：搬 10，不搬 10）

- 4. the todo list scrolls after as many rows as fit under the max panel height：待办列表的行数：归待办插件
- 6. a stored island position is rounded and invalid data is ignored：位置的存取：归 kernel
- 7. a stored island position keeps the screen it was docked on and drops a broken…：位置的存取：归 kernel
- 13. with the clipboard on, screenshot history lives in the clipboard page instead…：截图和剪贴板插件
- 14. screenshot history groups shots by calendar day, newest first：截图插件
- 16. single-flight frame queue coalesces bursts, trails in-flight work, and…：网页的帧队列、IPC、storage 事件，不适用
- 17. a hidden window flushes the frame queue on a timeout and goes back to…：网页的帧队列、IPC、storage 事件，不适用
- 18. latest sender sends at once, then only the newest item after the one in flight：网页的帧队列、IPC、storage 事件，不适用
- 19. external resize tracker enters resizing mode only on rapid geometry…：网页的帧队列、IPC、storage 事件，不适用
- 20. resolvePositionResetSettings prefers freshly stored settings over a stale…：React 旧闭包，不适用

#### `notch-text.test.mjs`（11 条：搬 7，不搬 4）

- 1. by default lasting text goes to the +N panel, while agent and meeting changes…：按类选去向：还没有这个设置，「+N」也点不开
- 2. stored settings that still send agent and meeting text to +N are moved to the…：旧设置迁移：归 `app/migrate`
- 5. reserved, dropped, always-on and unknown lines are left alone：`reserve`、`drop`、`always` 三种标记取消，不适用
- 8. stored modes are read per kind, falling back to the panel for anything unknown…：按类选去向：还没有这个设置

#### `page-arrows.test.mjs`（14 条：搬 12，不搬 2）

- 8. page arrows and arrow keys are on unless switched off：设置默认值的读写：归 kernel（新默认值在 core 的 `settings.rs`）
- 14. pageSwipe is on unless switched off：设置默认值的读写：归 kernel（新默认值在 core 的 `settings.rs`）

#### `packages/plugin-base/test/island-surface-ambient.test.mjs`（5 条：搬 0，不搬 5）

- 1. setTrail validates icon, label, declared command, tone, TTL and clears cleanly：参数检查：归 sdk 和 kernel
- 2. setSideRow enforces short text, icon, declared command and optional TTL：参数检查：归 sdk 和 kernel
- 3. setBadge allows only the plugin's own island pages and rejects built-in or…：只能给自己的页加角标：归 kernel
- 4. setTint accepts strict hex colors, rejects invalid colors and raw CSS fields：颜色格式检查：归 sdk 和 kernel
- 5. restricted host blocks all 4 ambient methods, access record logs calls, and…：权限和访问记录：归 kernel

#### `packages/plugin-base/test/island-surface-ambient-review.test.mjs`（4 条：搬 3，不搬 1）

- 3. M2: setBadge stages pending badges before island syncs a plugin's pages and…：角标等页面同步，不适用：页写在清单里

#### `packages/plugin-base/test/island-surface-followup.test.mjs`（7 条：搬 6，不搬 1）

- 2. N2: setHoverCard urgent without island:surface-elevated degrades silently…：悬停卡加急的授权：有意取消

#### `packages/plugin-base/test/island-surface-guardrails.test.mjs`（4 条：搬 2，不搬 2）

- 1. four-lane gating rejects privacy lane and requires permission plus user…：有意改：privacy 档和授权都取消
- 4. line.segments, hoverCard.cover authorization, category, and independent hold…：主行分段已搬到 `bar::tests::line::pieces`；悬停卡封面和「别收」开关 M2

#### `packages/plugin-base/test/island-surface-interrupts.test.mjs`（6 条：搬 4，不搬 2）

- 1. N6: setLine written during DND preserves drop and always for recovery after…：有意改：勿扰只管打断，主行照常露；`drop` 和 `always` 取消
- 6. protocol and INTERFACES mark builtinOnly island slots as deprecated in favor…：旧协议的弃用标记，不适用

#### `packages/plugin-base/test/island-surface-interrupts-review.test.mjs`（7 条：搬 5，不搬 2）

- 3. M3 host: showBanner and flashWings reject built-in system/notification icon…：有意改：没有内置功能，不存在冒充内置图标
- 4. M4 & M5 host: requestPage stages before plugin page sync, reconciles after…：页面同步前先记着，不适用：页写在清单里

#### `packages/plugin-base/test/island-surface-review-fixes.test.mjs`（5 条：搬 4，不搬 1）

- 2. S2 & L4: hoverCard rejects built-in categories, gates urgent by elevated…：悬停卡：M2

#### `tests/unit/plugin/island-surface-ambient-bridge.test.mjs`（3 条：搬 0，不搬 3）

- 1. computeSafeIslandTint guarantees readable text and icon contrast for extreme…：染色后文字还看得清：归 `app/kit`
- 2. mapSurfaceSnapshot maps trail, sideRow, own-page badge, and tint without…：网页的映射，不适用
- 3. aggregateContributions derives busy and coordination hints from public…：网页的合并，不适用

#### `tests/unit/plugin/island-surface-ambient-review.test.mjs`（4 条：搬 3，不搬 1）

- 4. L1: computeSafeIslandTint also preserves contrast against custom user…：染色后文字还看得清：归 `app/kit`

#### `tests/unit/plugin/island-surface-bridge.test.mjs`（6 条：搬 1，不搬 5）

- 1. mapSurfaceSnapshot maps line, glow, progress, hoverCard and caps priorities…：有意改：没有内置功能，不再压低插件的优先级
- 3. island.collapsed-center/v1 stays active for external plugins when…：中心图案：M4
- 4. internal island slots are marked builtinOnly and rejected by slots and…：内部插槽，不适用
- 5. externalSlotProps strips internal host/settings/features props while…：React 属性过滤，不适用
- 6. @fuyu/pomodoro surface helper publishes line, progress, hoverCard, completion…：番茄钟插件

#### `tests/unit/plugin/island-surface-bridge-guardrails.test.mjs`（3 条：搬 2，不搬 1）

- 3. plugin surface prefs normalize legacy data, persist hold/elevated/forceReveal…：旧设置的读取：归 kernel 和 `app/migrate`

#### `tests/unit/plugin/island-surface-interrupt-bridge.test.mjs`（2 条：搬 1，不搬 1）

- 1. N6 bridge: elevated drop/always line is suppressed during DND and recovers…：有意改：勿扰只管打断，主行照常露；`drop` 和 `always` 取消

#### `tests/unit/plugin/island-surface-review-fixes.test.mjs`（5 条：搬 2，不搬 3）

- 1. S1: plugin setHold pauses idle tucking but never recalls an idle-tucked…：「别收」只拦贴边、不把岛拉回来：M2
- 2. S2: plugin hover cards stay in plugin category, gate urgent on elevated…：悬停卡：M2
- 4. M2 & M3: restored demotions resist stale snapshots, compact overrides avoid…：设置的存取：归 kernel

#### `bottom_edge.rs`（3 条：搬 2，不搬 1）

- 3. `stored_bottom_position_round_trips`：位置的 JSON 读写，归存储层

#### `position_screen_tests.rs`（20 条：搬 19，不搬 1）

- 12. `a_saved_mark_without_a_top_is_still_read`：旧存档没有 `top` 时的 JSON 读法，归存储层（`ScreenMark.top` 已是 `Option`）

#### `tests.rs`（46 条：搬 44，不搬 1，漏 1）

- 18. `stored_position_without_an_edge_reads_as_before`：位置的 JSON 读写，归存储层

#### `entry.rs`（5 条：搬 0，不搬 5）

- 1. `a_quick_ask_recording_does_not_outlive_the_island_the_user_sees`：快问录音：归语音插件
- 2. `each_request_only_comes_from_the_window_that_offers_it`：网页窗口的权限，不适用
- 3. `an_entry_waits_until_the_page_listens_and_is_handed_over_once`：等网页监听的收件箱，不适用：同一个进程
- 4. `a_gone_or_reloaded_page_has_to_listen_again`：等网页监听的收件箱，不适用：同一个进程
- 5. `what_nobody_takes_expires_and_the_queue_stays_short`：等网页监听的收件箱，不适用：同一个进程

#### `hover_report.rs`（3 条：搬 2，不搬 1）

- 2. `a_sliding_window_keeps_hover_near_island_and_releases_when_cursor_leaves`：滑动时保持悬停：M2 贴边

#### `lifecycle.rs`（6 条：搬 0，不搬 6）

- 1. `a_loop_of_an_earlier_window_knows_it_is_over`：网页窗口的代次，不适用
- 2. `a_new_window_starts_collapsed_where_the_last_one_was`：重开的岛先是收起、位置照旧：归 `app/fuyu`；崩了是整个程序重来，天然收起；位置随拖动到 M2
- 3. `an_island_opened_for_one_visit_closes_only_once_it_is_collapsed_again`：关着岛时临时叫出来：归 `app/fuyu`，还没做
- 4. `a_visit_that_ends_during_a_preview_or_a_drag_is_looked_at_again`：关着岛时临时叫出来：归 `app/fuyu`，还没做
- 5. `only_the_exact_switch_starts_fuyu_without_the_island`：开发用的环境变量，不适用
- 6. `pending_shortcut_reveal_is_not_downgraded_by_as_is_requests`：排队的「叫出来」不降级：归 `app/fuyu`，还没有测试

#### `outside_click.rs`（3 条：搬 2，不搬 1）

- 3. `the_watch_lasts_as_long_as_the_card_is_open`：盯多久的计数，不适用：改成系统通知
