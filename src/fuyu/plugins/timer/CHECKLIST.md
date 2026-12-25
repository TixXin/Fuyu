# 计时器：行为清单

出处 `docs/architecture/rust-rewrite/productivity.md`「4. 计时」。勾上表示新版做到并有测试；要接上主程序和界面才能看的不勾。

## 行为（M1：倒计时和秒表）

- [x] 时长写法和上下限与旧版一样，最多 12 个
- [x] 收起条显示最近到点的倒计时，没有就显示在走的秒表
- [x] 到点有「再加 5 分钟」「知道了」
- [x] 空页面写「输入时长开始倒计时，或开一个秒表」
- [x] 删掉的计时不会回来
- [x] 重启后在走的倒计时重新登记，过了点的等用户处理
- [ ] 到点岛上提示并响一声（要主程序的 `timer/v1` 和横幅）
- [x] 改系统时间后照样准点，睡眠时间算进去（主程序的到点单：`setting_the_clock_back_does_not_delay_a_countdown_but_setting_it_forward_counts`、`waking_up_and_a_set_clock_are_heard_at_once`；真机睡一次没试）
- [x] 岛关掉时到点改发系统通知（主程序做到：`the_nine_combinations_of_banner_kind_and_room_follow_the_table`、`a_reminder_while_the_island_is_off_goes_out_and_comes_back_with_it`；真屏验过到点单）
- [ ] 插件关掉后页、小块、快捷键都撤，倒计时不响（插件侧已测：只经 `timer/v1` 与清单接入点登记，删/停计时撤收起条与闹钟，停下不误撤休眠期闹钟，停用再启用按剩余时间重登记；实际停用时撤页、撤小块、撤快捷键与释放闹钟归主程序，须在主程序里验）
- [ ] 岛、桌面组件、侧边翼看到同一批计时（桌面组件还没做）

## 以后（不在 M1）

番茄钟、休息提醒、闹钟、四种布局、桌面组件、旧数据搬过来。

## 通用

- [x] 中英两种语言都不缺字（两份文案键与占位符一致，中英文全部页面状态、收起条、提醒与清单文案均有测试：`both_languages_have_the_same_keys_placeholders_and_manifest_titles`、`no_word_is_missing_in_either_language_across_states`）
- [ ] 窄窗口下不溢出（要在主程序里看）
- [ ] 只靠键盘能用完
- [x] 能点的图标都有读屏名字（节点树检查 `page::every_surface_passes_the_shared_screen_checks`；没用真读屏软件听过）
