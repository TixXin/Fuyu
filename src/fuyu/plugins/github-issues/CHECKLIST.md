# GitHub Issues：行为清单

完整清单在 `docs/architecture/rust-rewrite/checklists/github-issues.md`。这里只记插件这一层：勾上表示新版做到并有测试；要接上主程序和界面才能看的不勾。

## 做到的

- [x] 仓库认 `owner/repo` 和 GitHub 链接，最多 20 个，不分大小写去重；首次装给示例仓库，添加第一个时换掉
- [x] 请求带 `User-Agent` 和 15 秒超时，带上次的 ETag，仓库一个接一个取
- [x] 刷新失败留着已取到的列表；404 清掉列表和 ETag
- [x] 额度用完不再发请求，到点后手动刷新恢复
- [x] 仓库改名跟着改
- [x] 隐藏 PR 时整页都是 PR 就往后翻，最多 4 页，下次不带 ETag
- [x] 只有编号更大的才算新；换排序或标签后第一次不提醒
- [x] `../..` 不再能当仓库添加（旧版的 bug 9）
- [x] 核对仓库失败时说原话，不一律说「连不上 GitHub」（旧版的 bug 3）
- [x] 清空仓库、关掉提醒和收起条开关后，定时、横幅、收起条都撤掉（`clearing_repos_disabling_options_and_restarting_withdraw_timer_banner_and_bar`）
- [x] 中英两种语言不缺字（`english_locale_has_no_chinese_or_raw_keys_across_states`）
- [x] 纯图标按钮有读屏名字；超过 10 条出筛选框，每敲一下就筛、方向键能从框里走进列表，筛选词没清时框不收起（`icon_only_buttons_have_accessible_names_and_keyboard_flow_works`）
- [x] 列表为空时报「待设置」：新版改成空态加设置按钮，总管 12-25 定（`empty_and_sample_states_show_setup_prompt_and_open_settings`）

## 还要主程序和界面

- [ ] 点一行在浏览器里打开（`shell-integration/v1`）——插件侧有测试（`tapping_an_issue_or_pull_request_opens_it_via_shell_integration`），真机看过再勾
- [ ] 定时刷新（`timer/v1`）；省电模式放慢归主程序——插件侧有测试（`timer_registers_updates_cancels_and_refreshes_on_due`），真机看过再勾
- [ ] 新 issue 提醒走消息能力（现在用横幅顶着，岛关着时不会改发系统通知）
- [ ] 旧设置搬过来（仓库列表和改过的设置只搬一次）——插件侧有测试（`the_old_repositories_and_changed_settings_come_over_once`），发布版真机看过再勾
- [ ] 窄窗口下不溢出，只靠键盘能把整个插件用完
