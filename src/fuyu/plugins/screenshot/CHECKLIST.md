# 截图：行为清单

出处 `docs/architecture/rust-rewrite/capture-ai-media.md`「一、截图」「四、识字」和 `features/capture-ai.md`「screenshot：截图」。勾上表示新版做到并有测试（测试用假服务，没有上真屏）。标「归主程序」的是选区窗口（`screen-pick/v1`、kit 的 `screen_pick`）的事，插件够不着。

## 入口

- [x] 框选、直接复制、识别文字、整屏、上一次区域、延时六个命令，默认键与旧版一致
- [x] PrintScreen 打开后单按框选（只 Windows）
- [x] 延时 3/5/10 秒，收起条倒数，点它或再按一次取消；选区开着时不接
- [x] 整屏先选好指针所在的屏，上一次区域先选好那块；`afterSelect` 管框选和上一次，不管整屏
- [x] 上一次区域重启后仍在
- [x] 上一次区域每块屏幕各记一个（最多 8 块）：用最近截过、屏幕还在、又没超出屏幕的那一个；都不合适时提示「这块屏幕上还没有」（`tests/last.rs`）
- [ ] 托盘「截图」、岛头部剪刀（含右键延时）：要主程序或接入点，没做
- [ ] 小键盘数字也算 Ctrl+Shift+数字：归 `hotkey`
- [ ] 录屏入口：是别的插件
- [x] 长截图入口：命令（默认 Ctrl+Shift+5）和工具条按钮，选好区域就开始（`tests/long.rs`）

## 选区和标注

- [x] 工具条全部标注工具；颜色、粗细、填充、文字底框按设置开局
- [x] 快速模式（直接复制、识别、`afterSelect` 不是工具条）松开就完成、不出工具条
- [x] 快捷键提示卡开关跟设置走，按 `?` 改过的记住
- [x] 十字准线按设置
- [x] C 取色：复制色值，选区留着并提示
- [x] 定住所有屏、点窗口和控件、滚轮换层级、Shift、直接输宽高、放大镜、量距离、撤销重做、右键退一步、双击和 Enter 完成、Esc 规则：在主程序做（`app/system/capture` 的 `pick`、kit 的 `screen_pick`），有测试（`every_screen_is_frozen_with_the_windows_in_its_own_pixels`、`a_click_takes_the_window_and_the_wheel_changes_what_it_takes`、`the_wheel_steps_out_from_a_control_and_a_right_click_steps_back`、`a_drag_selects_moves_and_resizes_and_shift_keeps_it_square`、`the_size_can_be_typed`、`colours_are_copied_measures_show_while_held_and_the_card_toggles`、`unsaved_marks_make_escape_ask_and_a_second_press_soon_after_closes`、`a_double_click_in_the_box_finishes`）；放大镜只做过眼看代码，没有单独的测试；整组没在真屏幕上核对，等用户在场
- [x] 方向键把选区挪 1 像素，加 Shift 改宽高（旧版没有）（`arrow_keys_move_the_box_by_a_pixel_and_resize_it_with_shift`）
- [x] 有没保存的标注时第一次 Esc 只提示，几秒内再按一次才关（kit 的 `screen_pick` 做，有 kit 测试；遮罩没拿到键盘时的全局 Esc 走同一条）
- [x] 在工具条上改的颜色、粗细、填充、文字底框记在插件状态里，下次照用；改设置里的某一项就换掉那一项。旧版还记最近用过的自定义颜色，新版工具条只有八个固定色，没这回事
- [ ] 快捷键提示卡换角：第 M4 批
- [ ] 裁剪、旋转、美化：旧版选区里没有裁剪旋转；美化在贴图里，选区上没做

## 选完

- [x] Enter、双击：复制（整屏同）；`afterSelect` 为保存、复制并保存时照做
- [x] 复制：图和历史文件一起进剪贴板；历史关掉时不带文件
- [x] 保存：目录要完整路径且不能带 `..`、最多 1024 字；`png` / `jpeg`（质量 90，`.jpg`）/ `webp`；文件名规则（`{date}` `{time}`、去非法字符、保留名加 `_`、120 字）；重名加 `_2`
- [x] 保存失败选区留着并说明，可以再试；存成了但没复制上算保存成功
- [x] 贴住：贴在截的位置
- [x] 识别文字：复制全文，岛上显示第一行；没认出、没装语言、没复制上各有提示；英文识别没装时每次启动提示一次
- [x] 自动打码：邮箱、手机和国际电话、IPv4/IPv6、常见密钥前缀和 JWT、带标签的值、32 位以上大小写加数字的长串、二维码；没有可打的要说。盖的是纯黑块，不是马赛克（旧版是马赛克）
- [x] `{app}` `{title}`：开始截图时前台窗口的程序名和标题（`windows/v1`，只在文件名用到时问）；浮屿自己的窗口不算，标题和程序名一样时略掉
- [ ] jpeg 透明处垫白：归 `image/v1`（屏幕图本身不透明）
- [ ] 剪贴板同时放 CF_DIB 和 PNG、占用时重试：归 `clipboard/v1`
- [ ] 录屏、问 AI、发给 Agent、图床：别的批次或别的插件。放进文件中转、建成待办、放进便签、贴住、美化由那几个插件用 `screenshot.actions/v1` 加
- [x] `screenshot.actions/v1`：别的插件往工具条、卡片、历史加按钮（`tests/actions.rs`）；`screenshots/v1`：别的插件把图交来当截图收下（`tests/screenshots.rs`）；没在真屏幕上点过

## 提示卡

- [x] 复制、保存后岛上横幅，停 `cardSeconds` 秒，0 不出；历史为 0 天时复制不出卡片
- [x] 卡片上「贴住」「打开文件夹」
- [x] 缩略图、拖出文件：卡片上有那张图，按住拖到别的程序里，带走历史里的那个文件，没进历史就带存好的那个（那时只有图标没有缩略图，图片在插件自己的文件夹外面）；拖走后卡片收掉。样子在真机上看过，拖出去没实测
- [x] 鼠标移上去不走（主程序的横幅都这样，`app/shell/core/src/arbiter/banner.rs`）
- [ ] 岛关着时改发系统通知：归主程序

## 历史

- [x] 最多 100 张，按天数清理，超出的文件删掉
- [x] 每张写的是图片的像素大小，Mac 的 Retina 屏上也是
- [x] 按天分组；按图里的文字搜（不分大小写和全半角，忽略空白）
- [x] 点一下复制；贴住；删除（失败要说）；文件没了从清单去掉
- [x] 选「不保留」后页面上可以删掉已有的（旧版是改设置时问，插件弹不出框）
- [x] `historyText` 开着时在后台一张张认字
- [x] 缩略图、网格：历史页画成一格一格，格子上是那张图（`data:history/<名字>`）
- [x] 拖出文件：格子能拖到别的程序里，带走历史里的那张图（没做过真机实测）
- [x] 旧版历史、缩略图、识别结果搬过来：`screenshots/` 与 `screenshots/kept/` 的图片分批分块拷进 `history/`（新版按 `data:history/<名>` 直接画缩略图，不搬 `.thumb.txt`），`<名>.words.json` 转成历史文字，`kept` 保留状态不按天清理，过期与超 100 张的普通旧图不搬，与新版已有历史合并不重复 —— 有测试（`tests/old.rs`：`old_history_kept_pictures_and_recognized_words_come_over_in_order`、`large_batches_stream_in_pieces_and_yield_with_pace`、`interrupted_or_unreadable_migration_resumes_without_duplicates`、`existing_new_history_merges_without_duplicating_or_overwriting`、`damaged_pictures_and_words_are_skipped_without_crashing`）
- [ ] 桌面组件 `screenshot-recent`、给待办笔记留图（`keep`）：没做

## 出错和其他

- [x] 另一个插件占着选区时静默忽略
- [x] Mac 没有屏幕录制权限时说缺的是它、在系统设置哪里打开、可能要重开浮屿（弹系统授权框和打开设置页归主程序）
- [ ] 功能开关的提示（`screenshot.off`）：归主程序
- [x] 旧版设置与同步过来的设置项（`fuyu-screenshot-settings`、`fuyu-screenshot-annotation`、`fuyu-settings.screenshotGuides` 及 `settings.json` 的 `newerValues.noScreenshotHistory`）经 `adopt_settings` 和插件状态带过来，新版已选过的不盖 —— 有测试（`tests/old.rs`：`old_and_synced_settings_are_adopted_and_applied`、`newer_values_no_screenshot_history_beats_old_fallback_seven`、`choices_already_made_in_new_version_are_not_overwritten`）
- [x] 旧版改过的 `shortcuts.*` 由主程序搬给对应命令，默认键不搬；录屏新版没有对应命令（`app/migrate/src/shortcuts/tests.rs`）
- [x] 长截图：滚动拼接，竖着横着都行，横竖只能在拼第二屏之前换；固定的页头页脚只留一份；标注不进长图（`app/system/capture` 的 `long` 测试、`app/system/image` 的拼接测试）
- [x] 长截图控制条：空格开始暂停、H 换方向、Enter 和 Ctrl+C 复制、Ctrl+S 保存、Esc 取消，边上有预览和状态字；控制条和边框不进画面，选区里能照常点（`app/kit` 的 `screen_pick` 测试、`app/shell/ui` 的 `longs` 测试）
- [x] 长截图接不上时说出来、退回一半重来，不出错图；两轮没动算到底，2 万像素自动暂停（`app/system/capture` 的 `long` 测试）
- [x] 长截图存不上时进历史并提示，历史设为不保留就放进剪贴板（`tests/long.rs`）
- [ ] 长截图在真屏上滚一遍：等用户在场。Mac 上自动滚动已写（要「辅助功能」权限，没有时说出来、仍可自己滚；`app/system/input` 的 `wheel` 测试），没真滚过
- [x] 图上原位翻译：工具条「翻译」按钮，认字后按段发给 `translator/v1`（只发文字），译文盖回原处，底色取周围、放不下就缩字；再点切回原文，可撤销，选区一动就去掉（`tests/translate.rs`，`app/kit` 的 `screen_pick`、`image_annotate` 测试）
- [x] 原位翻译分批发：每次不超过 5000 字，一次只发一个请求；有一段失败时译好的照样盖上并说几段没译、为什么，再点只补这几段；截图关掉后不再发剩下的（`tests/translate.rs`）
- [ ] 原位翻译在真屏上认一次字：等用户在场
