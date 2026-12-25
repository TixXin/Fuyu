# 系统提示：行为清单

## 行为

出处 `docs/architecture/rust-rewrite/capture-ai-media.md`「十、设备和电量」「十一、系统状态」。勾上表示新版做到并有测试；要主程序继续接线、或只有在真机上看过才知道的不勾，行尾写清现状。

- [x] 音量、亮度提示 1.5 秒；0% 或静音用静音图标，低于 50% 用小音量图标（`rules::the_icon_says_silent_at_zero_or_muted_and_small_under_half`、`plugin::a_change_of_volume_pops_up_but_the_first_reading_does_not`、`plugin::level_banner_uses_expected_icons_and_duration`）
- [ ] 岛展开、贴边、安静时不弹音量亮度；岛关掉不显示，也不改发系统通知——插件侧只有纯规则 `levels::pops_up`（`rules::nothing_pops_up_over_an_open_tucked_or_quiet_island`）且从不发系统通知（`plugin::level_popup_off_hides_banner_and_never_sends_system_notification`）；主程序侧展开面板仍画横幅（`src/fuyu/app/shell/ui/src/island/look.rs:64-92`）、贴边在 `shows_messages` 开启时会滑出（`src/fuyu/app/shell/ui/src/island/away.rs:215-219`）、安静模式只排队不丢弃瞬时提示（`src/fuyu/app/shell/core/src/arbiter/banner.rs:212-239`），且关岛 `Island::show(false)` 未调用 `Desk::set_island(false)`（`src/fuyu/app/shell/ui/src/window.rs:143-155`、`src/fuyu/app/shell/core/src/arbiter/desk.rs:93-95`）
- [x] 拖滑块立即生效；松手后音量 300 毫秒、亮度 800 毫秒内不理系统回报；静音状态照常更新（`rules::a_late_system_report_does_not_pull_a_dragged_slider_back`、`plugin::a_dragged_slider_is_not_pulled_back_by_a_late_report`、`plugin::settle_windows_ignore_late_reports_while_mute_still_updates`）
- [ ] 拖动被打断时保留最后的值——插件侧已用 `.live()` 每次移动立即写入并续期 hold，中途停止不会回跳（`plugin::an_interrupted_drag_keeps_the_last_value`）；主程序 `src/fuyu/app/kit/src/slider/mod.rs:321-335` 仅在收到 `MouseMoveEvent`/`MouseUpEvent` 时结束拖动，缺窗口失焦/拖动取消收尾与真机验证
- [x] 读不到亮度时用界面语言写一句「调不了亮度」，不照抄系统的英文报错，60 秒后再试（`plugin::a_display_that_cannot_be_dimmed_is_said_in_the_users_language`；60 秒重试已在 `src/fuyu/app/system/capture/src/screen/rule.rs:6-10`、`screen/mod.rs:171` 实现并接入 `src/fuyu/app/system/all/src/screen.rs:40-43`）
- [ ] 藏系统自带提示只有 Windows，默认关，安静时不藏——插件侧已限 Windows、默认关且在 `levelPopup` 关闭时还回（`rules::a_mac_never_gets_the_windows_only_reminders`、`plugin::the_system_overlay_is_only_hidden_while_the_setting_is_on`、`plugin::the_system_overlay_is_never_hidden_on_macos_or_when_level_popup_is_off`）；主程序 `Shell::hide_system_osd` 已接（`src/fuyu/app/system/integration/src/shell.rs:103-147`、`src/fuyu/app/system/all/src/integration.rs:9-24`），但缺安静模式/关岛时归还（`src/fuyu/app/shell/ui/src/island/away.rs:99-105`、`src/fuyu/app/fuyu/src/app.rs:146-154`）、音量亮度变化补藏 `Shell::level_changed`（`src/fuyu/app/system/integration/src/shell.rs:149-159`）与 Windows 真机验证
- [ ] 大写打开提示 1.5 秒、关闭 0.9 秒；`badge`、`both` 留角标，点角标关掉大写——插件侧已齐（`rules::caps_lock_only_flashes_for_a_real_key_press`、`plugin::only_a_key_press_flashes_caps_lock_while_the_badge_follows_the_state`、`plugin::caps_lock_modes_and_off_alert_control_flash_and_badge`、`plugin::clicking_the_badge_turns_caps_lock_off_only_when_that_is_allowed`）；主程序 `DeviceV1::set_caps_lock` 已实现并接入（`src/fuyu/app/system/machine/src/device/win.rs:86-91`、`mac.rs:264-266`、`src/fuyu/app/system/all/src/machine.rs:41-55`、`src/fuyu/app/fuyu/tests/bridge.rs:163-222`），尚缺 Windows/macOS 真机确认（`src/fuyu/app/system/machine/CHECKLIST.md:6`）
- [x] 只有按键引起的变化才闪；睡眠醒来状态变了只更新角标（`rules::caps_lock_only_flashes_for_a_real_key_press`、`plugin::only_a_key_press_flashes_caps_lock_while_the_badge_follows_the_state`；唤醒判定已在 `src/fuyu/app/system/machine/src/device/rule.rs:41-52`、`src/fuyu/app/system/all/src/machine.rs:46-49` 实现）
- [ ] 大写开着、焦点在别的程序的密码框时一直提示（只有 Windows）——插件侧已齐（`rules::a_mac_never_gets_the_windows_only_reminders`、`plugin::caps_lock_in_someone_elses_password_field_keeps_warning_until_either_ends`、`plugin::the_focus_is_not_watched_on_a_mac_or_with_the_warning_off`）；主程序 `AccessibilityV1::focused` 已接（`src/fuyu/app/system/desktop/src/accessibility/mod.rs:40-64`、`src/fuyu/app/system/all/src/desktop.rs:62-76`），但缺 Windows 真机验证（`src/fuyu/app/system/desktop/CHECKLIST.md:6`），且 `focused()` 未标 `.by_user()`、密码框横幅无按钮被判为 `Cause::Plugin` 而受 10 分钟 3 次配额限制（`src/fuyu/app/system/all/src/desktop.rs:69-72`、`src/fuyu/app/fuyu/src/plugins/convert.rs:80-86`、`src/fuyu/app/shell/core/src/arbiter/desk.rs:221`）
- [x] 数字锁定提示默认关，只有 Windows（`rules::a_mac_never_gets_the_windows_only_reminders`、`plugin::num_lock_defaults_off_and_only_flashes_on_windows`；`DeviceV1::num_lock` 已在 `src/fuyu/app/system/machine/src/device/mod.rs:66-88`、`src/fuyu/app/system/all/src/machine.rs:50-53` 实现）
- [ ] 大写提示：岛展开时用右上角小胶囊；贴边时岛滑出来、结束再收回；安静时不弹——插件侧仅发普通横幅（`plugin::only_a_key_press_flashes_caps_lock_while_the_badge_follows_the_state`）；主程序展开面板按整张横幅卡片绘制、无右上角小胶囊（`src/fuyu/app/shell/ui/src/panel.rs:62-75`、`look.rs:64-92`），贴边滑出受 `shows_messages` 开关制约（`src/fuyu/app/shell/ui/src/island/away.rs:215-219`），安静模式会排队而非丢弃瞬时提示（`src/fuyu/app/shell/core/src/arbiter/banner.rs:212-239`）
- [ ] 摄像头、麦克风在用时收起条和侧边栏出现按钮，点开系统隐私设置；刘海光晕摄像头绿、麦克风橙——插件侧已完成收起条标记、绿/橙语气与点开隐私设置（`rules::camera_and_microphone_are_marked_while_any_app_holds_them_even_unnamed`、`plugin::a_marker_names_who_holds_the_camera_and_goes_when_they_let_go`、`plugin::the_marker_opens_the_privacy_page_of_the_device_on_this_system`）；主程序 `ShellIntegrationV1::open` 已接但缺真机验证（`src/fuyu/app/system/integration/src/open/mod.rs:101-125`、`CHECKLIST.md:12`），侧边栏 `side-dock.action/v2` 主程序未绘制（`src/fuyu/app/fuyu/src/plugins/placed.rs:33-39`），刘海光晕在 SDK 与界面均无接口/绘制（`src/fuyu/sdk/plugin/src/cx.rs`、`src/fuyu/app/shell/ui/src/island/look.rs`）
- [x] 占用和插拔变化由主程序推送，插件不轮询（`plugin::plugin_relies_on_push_watches_without_polling`；`DeviceV1::in_use` 推送已在 `src/fuyu/app/system/machine/src/device/win.rs:256-311`、`src/fuyu/app/system/all/src/machine.rs:41-45` 实现，外设插拔提示不归本插件）

## 要主程序接上才看得到的

五路系统服务（`audio/v1`、`screen/v1`、`device/v1`、`accessibility/v1`、`shell-integration/v1`）均已在 `src/fuyu/app/system/` 实现并由 `src/fuyu/app/fuyu/src/engine.rs:218-228` 接入主程序，点角标关大写亦有假键盘桥接测试（`src/fuyu/app/fuyu/tests/bridge.rs:163-222`）。

尚未勾上的条目主要差两类：
1. **真机确认**：`set_caps_lock`（Windows/macOS）、`accessibility/v1::focused` 密码框（Windows）、`hide_system_osd`（Windows）、`open` 系统隐私设置页（Windows/macOS）。两样同时在用时，点收起条标记打开摄像头隐私页。
2. **主程序能力与接线**：安静模式/关岛归还系统音量条与 `Shell::level_changed` 补藏；音量亮度在展开/贴边/安静时的抑制与关岛调用 `Desk::set_island(false)`；`accessibility/v1::focused` 的 `.by_user()` 标记以免密码框横幅撞 10 分钟 3 次配额；大写提示的展开态右上角小胶囊与贴边独立滑出；侧边栏 `side-dock.action/v2` 与刘海光晕；滑块在窗口失焦/拖动取消时的收尾。

## 旧代码的修复提交

| 提交 | 修的什么 | 怎么处理 |
|---|---|---|
| `d862f0223`、`cbc8a8f84`、`0e34062ec`、`4698f878c` | 静音时什么情况取消静音 | 已加条目：所有入口都走 `audio.set_volume`，规则已在 `app/system/sound/CHECKLIST.md` 勾上；插件侧传 `from` 有测试（`plugin::a_dragged_slider_is_not_pulled_back_by_a_late_report`） |
| `6e4c23748`、`c37e2f078` | 拖动中系统回报把滑块拉回去；静音状态丢了 | 有测试（`rules::a_late_system_report_does_not_pull_a_dragged_slider_back`、`plugin::settle_windows_ignore_late_reports_while_mute_still_updates`） |
| `c37e2f078`、`6ee7aa46e` | 拖动被打断后跳到别的值 | 已加条目（第 4 条；插件侧有测试 `plugin::an_interrupted_drag_keeps_the_last_value`，主程序滑块失焦/取消收尾待补） |
| `9c2d7a0e1` | 收起条滚轮调音量不起作用 | 已加条目：归外壳，每格 5%（`app/shell/core/src/bar/gestures.rs:33-34` 已定义手势，`app/fuyu/src/ring.rs:142-147` 尚未接到音量） |
| `dce7b8d2d` | 关大写的提示太长像卡住 | 有测试（`rules::caps_lock_only_flashes_for_a_real_key_press`、`plugin::only_a_key_press_flashes_caps_lock_while_the_badge_follows_the_state`） |
| `d4c34a633` | 藏系统自带音量/亮度弹窗及崩溃恢复 | 已加条目（第 6 条；退出/崩溃/关插件恢复在 `app/system/integration/CHECKLIST.md` 已勾，安静/关岛/补藏未接） |
| `8cab6a6ca` | 摄像头、麦克风占用改为后台推送不轮询 | 有测试（第 13 条；`plugin::plugin_relies_on_push_watches_without_polling`、`app/system/machine/CHECKLIST.md` 已勾） |
| `63f01d1c3`、`0e422afc1` | 旧工程的 clippy、编译与旧测试快照问题 | 新版没这回事 |
| `179e03d34` | 旧设置页被误删 | 新版没这回事（设置项声明在 `Cargo.toml`） |
| `ca610a635` | 浅色岛上的字看不清 | 新版没这回事：颜色由 `kit` 给，插件不写色值 |
