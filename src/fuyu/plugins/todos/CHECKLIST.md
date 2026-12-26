# 待办：行为清单

出处 `docs/architecture/rust-rewrite/productivity.md`「1. 待办」和「0. 几项共用的规则」，方案在 `features/productivity.md` 3.5。勾上表示新版做到并有测试；做到了但没测试、只能在主程序里看的不勾，后面写明。

## 行为

- [x] 轻语法：多于一个词才解析；项目、优先级、日期、重复；全剥完保留原文；项目只在开头或后面只剩标记时认；纯数字不算项目；全角 `！` `＠`；过了的 `MM-DD` 算明年
- [x] 标题开头的 `HH:mm`（可带结束时间、全角冒号）是提醒时刻，待办自己的时间优先
- [x] 跨天：归档昨天；开了顺延带到今天并保留 id；到期的以后待办并进今天
- [ ] 跨天时每日笔记换成模板（归 `notes` 插件）
- [x] 重复：每天、工作日（看调休）、每周可选几天、每月夹到月底、每年；间隔 1–365、剩余 1–999
- [ ] 农历每年（`sdk/libs/lunar` 是空的，搬来的这类待办完成后不排下一次，界面上不给选）
- [x] 到点弹出只有 strong；定时和截止的提醒带「完成」，其余只能稍后
- [x] weak 只在岛里变色（`coverage::weak_alerts_only_change_island_colors_without_ringing`）
- [x] 启动宽限 2 分钟（新版按到点窗口 5 分钟算：过窗口的不登记，窗口内的照响一次；`coverage::timed_reminder_arms_once_within_five_minute_window_and_skips_when_past`）
- [x] 收起条：有进行中的显示标题和已用时长；没有时显示未完成数
- [x] 开了轮换就轮着显示没完成的（`coverage::collapsed_bar_rotates_open_todos_and_pauses_while_working`）
- [ ] 有进行中的待办时不自动贴边（主程序的事）
- [x] 空页面「今天还很轻」
- [x] 归档日没记录写「这一天没有记录」（`coverage::empty_archive_day_shows_no_record_message`）
- [x] 出错说明：读不出、损坏挪开、有记录读不懂、写不进去、导出失败（`plugin::a_record_that_cannot_be_read_is_left_alone`、`old::a_save_that_fails_is_tried_again_later_and_later_and_then_completed`、`coverage::error_notices_cover_unreadable_damaged_and_export_failures`）
- [x] 岛关掉照样跨天和提醒（主程序的到点单和系统通知；`app/shell/core::arbiter/tests/outlet.rs`、`app/shell/ui::tests/toasts.rs`、`app/fuyu::toasts/tests.rs`）
- [ ] 插件关掉后页、收起条、快捷键一起撤（主程序的事）
- [x] 时钟往后拨几天再拨回：回到今天，两边写的都在，不记在未来的日期下
- [x] 换时区后到点的东西立刻重排
- [x] 专注倒计时：开始待办时启动，停下按实际分钟记，一次只记一次

## 共用规则

- [ ] 写盘用事务，两处保存不互相丢（库由 `db/v1` 保证，只有插件一处写）
- [ ] 坏了留底接着走（`db/v1` 挪开坏库并开新库；`.bak` 和快照新版没有）
- [x] 读不了时不写
- [x] 提醒出口：岛开着出卡片、关掉发系统通知、全屏先留着、补发合并（主程序的事；`app/shell/core::arbiter/tests/outlet.rs`、`app/shell/ui::tests/toasts.rs`、`app/fuyu::toasts/tests.rs`）

## 必须保住的规则

- [x] 做完或删掉收回提醒；取消完成收回刚排的下一次
- [x] 从任何入口勾完都排下一次；当天没勾完重复不断
- [x] 改重复日时挪到最近的匹配日
- [x] 专注时长只计一次
- [x] 凌晨的时刻按「一天从几点开始」算
- [ ] 归档跟着别处同步来的不被覆盖（同步契约还没有）
- [x] 项目能置顶、拖动，待办能跨项目拖（`coverage::projects_can_pin_reorder_and_todos_drag_across_projects`）
- [x] 每日摘要写进当天笔记，再写一次替换上一份
- [x] 待办环：晚一天完成或已带到今天的不算逾期（记录和今天按 id 认）
- [x] 读完文件前收到的动作排队，服务回「还没读完」

## 数据和接口

- [x] `todos/v1`：`list`、`days`、`add`、`update`、`remove`，`source` + `externalId` 重复添加变更新，归档日只读，已完成的不能移到以后
- [ ] `note`、`setNote` 挪到 `notes/v1`
- [x] 能被搜索找到（`search.source/v1` 交清单）：今天没完成的和以后安排的，副标题是项目、截止日或计划日；之后只交增减，搜索插件要清单时整份重交；不订阅 `asked`
- [x] 选中搜索结果打开待办页的对应分段；那条没了就说明
- [ ] 本机接口和 `fuyu mcp`（主程序的事）
- [x] 标题 500 字、备注 1000 字、一次专注 ≤600 分钟
- [x] 子任务 50、`externalId` 128（`coverage::subtasks_cap_at_fifty_and_external_id_caps_at_128`）
- [x] 保存目录下 `<日期>.md`，带当天笔记；内容没变不重写（`plugin::a_new_day_saves_the_old_one_as_markdown_with_the_note`、`coverage::export_skips_rewriting_when_markdown_content_is_unchanged`）
- [x] 第一次启动经 `legacy/v1` 读旧家目录的 `todos.json`（主文件没有才读 `.bak`），旧文件只读；重复启动不重复导入，不覆盖新版里已经写的
- [x] 旧文件坏了、版本不认识或设置没读全时什么都不记，下次启动再试
- [x] 按旧设置结转到今天、归档按旧保留天数清理、项目置顶顺序和页上的排序 / 已完成显示 / 子任务展开带过来（测试只用假的 `legacy/v1`）
- [x] 旧设置经 `adopt_settings` 带进本插件设置：待办偏好里和清单同名的项、页上的开关和轮播秒数、保存目录、旧摘要插件和进度环插件的设置；「未完成结转」照旧版：全新安装是关（本插件默认关），存过设置但缺这项的老用户按开；新版里选过的不盖 —— 有测试（假实现）
- [ ] 提示音、旧进度环的显示条数 / 点击完成 / 完成变色新版没有对应设置；旧插件是否被停用没有判断（停用过也会带）
- [ ] 删除记录（`tombstones`）、提醒已读、专注计时状态、只存在网页存储里的更早版本待办（没有导）
- [ ] 真机导入（主程序已接上 `legacy/v1`，见 `app/fuyu/src/old.rs`；开发构建要设 `FUYU_NEXT_OLD` 才读得到旧数据。只用造的旧数据导过，没用真的旧文件试过）

## 设置

- [x] 旧的设置项都在清单里，键名不变；`sortBy`、`doneDisplay`、`expandSubtasksByDefault` 改成页上菜单记在插件状态里
- [ ] `completionSound`（没有可用的提示音能力）
- [ ] `todoProjects` 是插件自己的数据，不是设置项
- [ ] `quickAddShortcut`（命令「快速记一件待办」，用户自己配键；主程序自 341065574 起会打开待办页，焦点是否落到输入框没核实）
- [ ] `noteTemplate`（归 `notes` 插件）

## 3.5 里还没做的

- [x] 组件「待办」（中、大），首页和桌面上都能摆：没做完的在前，做完的在后变淡；点圆圈勾选，点标题打开那一条，点右上角打开待办页；放不下时最后一行是「还有 N 条」（只放得下两行时不写）；旧版桌面和首页上的待办卡片搬过来（`widget::the_card_shows_what_fits_checks_off_and_opens_the_page`）；空列表的中号在 Windows 桌面上看过，有待办时没看过
- [x] 组件里直接添加待办：顶上的输入框写一件事，回车加上；认得和待办页一样的简写，不跟着待办页的筛选和待选日期走（有测试，Windows 私有桌面里点进去打字回车试过）
- [ ] 侧边翼、悬停卡、岛面一行（主程序画不出这些接入点）
- [ ] 同步数据（`sync.data/v1` 没有可用契约）
- [x] 截图上的「建成待办」（`screenshot.actions/v1`，卡片和历史）：标题和备注取图里的字，规则照旧版；没字时标题写窗口名或时间（`shots::the_title_and_the_note_come_from_the_text`、`shots::without_text_the_title_says_where_or_when_it_was_taken`）
- [x] 待办还没读完时按下不丢，也不先写；读不出来就说没建成；同一次按下只做一次（`shots::a_press_before_the_todos_are_read_waits_for_them`、`shots::a_shot_becomes_one_todo_without_the_path_of_the_picture`）
- [ ] 截图建的待办不带图：备注现在放不了图，图的路径也不写进去（旧版会带）
- [ ] 真的截一张图按一次（截图插件那头的按钮做好后在主程序里看）
- [ ] 备注配图和截图保留的图（多行框不能贴图，页上放不了数据目录里的图）
- [x] 日期月历用在添加框旁（`coverage::composer_calendar_schedules_new_todo_for_picked_date`）
- [x] 清空全部归档、重置项目（`coverage::clear_all_history_and_reset_projects_require_confirm_and_persist`）

## 通用

- [x] 中英两份文案键一致
- [ ] 窄窗口下不溢出、只靠键盘能用完（要在主程序里看）
- [ ] 能点的图标都有读屏名字（自动化节点树已测 `coverage::all_clickable_icons_and_buttons_have_accessible_names`，尚未用真读屏软件核实）

## 旧版的问题（没有照抄）

- 时钟拨快再拨回后日期停在未来：到点前不跨天、定时和收尾提醒不响、笔记记在未来日期。
- 每次改动整份重写文件、把全部数据广播给所有窗口。
- 导出的 Markdown 里写死中文的「[!高]」「截止」。
- 待办规则在界面和内核各写一遍。

## 旧版修复提交

- e82bda287 追加笔记不留空行：新版没这回事（笔记归 `notes/v1`）
- 8b8017156 两个窗口同时移动：新版没这回事（只有插件一处改数据）
- 3892d12ee 两边都改时挪到以后的不丢：新版没这回事
- 5d24d5c51 别处的待办到之前不让保存：新版没这回事
- 9094a602a 满了、没了时留住正在打的字：已加条目（输入框的字归主程序；别处删掉正开着的待办时详情直接收起，没核实字是否丢）
- c362a3cbb 更新器回退记录：新版没这回事
- 057b6a3fb 笔记停笔后再通知：新版没这回事
- 7da825307 改动通知插件宿主：已加条目（每次写库发 `changed`，假主程序看不到发布，没测试）
- d82960abf 编辑器关掉不盖别处的改动：新版没这回事（按字段改）
- 6b72081d5 Mac 输入法回车和 Esc：新版没这回事
- afa455d55 文件中转站列表读不了：新版没这回事
- 7d3483946 动作日程保存失败：新版没这回事
- 450e0c685 记专注时不丢别的场次：新版没这回事（同时只有一个倒计时）
- 43c1348b5 读不了之后的陈旧写入：有测试（读完前不写）
- f7e919b01 暂时读不了的文件不动：有测试（同上）
- 80a346646 过期、替换、晚间提醒也收回：有测试
- 42ca2a38b 坏文件留底并从备份恢复：已加条目（留底由 `db/v1` 做，备份恢复没有）
- 26b4ba261 收回排出去的重复和提醒：有测试
- 16d79edd7 晚一天完成的不算逾期：有测试
- b84a48093 正在打的摘要时间不被改：新版没这回事（设置页归主程序）
- dac88e292 读不到待办时重试摘要：有测试（笔记写不进去时 10 分钟后重试，`coverage::failed_auto_digest_schedules_ten_minute_retry_and_recovers`）
- c85283af8 收起条重播动画：新版没这回事
- 084b69a36 宿主新接口的兜底：新版没这回事
- f9e82e089、449b71136 工作线程的锁：新版没这回事
- b1d0c30bd 设置原子写：新版没这回事
- af4fcd3ba 插件目录残留：新版没这回事
- 6e2e4056d、95dd264f2、63f01d1c3、c30dd2a4b 编译检查：新版没这回事
- ea0a1a452 通知所有窗口：新版没这回事
- 1e1820d35、184e23243、b11bc29e4、18466c1e0、e4cd829cd、63617cb68 性能：新版没这回事
- 8fcd7e158 设置页脚注：新版没这回事
- 85456962d 项目置顶和拖动：有测试（`coverage::projects_can_pin_reorder_and_todos_drag_across_projects`）
- 88bb6b00e 窄宽度溢出和浅色对比：已加条目（没核实）
- e380867ec 非 Markdown 字段变了也更新归档：新版没这回事（归档就是整条记录）
- 17fedcfbf、db81aeea3 快捷键冲突说明：新版没这回事（主程序）
- 5af04345e 缓存和定时器上限：新版没这回事
- e4e37b147 各种失败要处理：新版没这回事
- c68e0e774 存储里坏掉的条目：有测试（读不懂的行跳过、不删）
- 7a4db8ec3、825526fd3 收起时关弹层：新版没这回事
- 715d54a59 收尾提醒按一天起点：有测试（时刻换算）
- 877d22c20 提醒跟着设置、游戏里不打扰：已加条目（打扰与否归主程序）
- 4d1c1ed41 挪到重复锚点：有测试
- 73589606c 提醒颜色跨天刷新：已加条目（颜色在重画时算，页开着不动时不会自己变）
- 2f3d3f477 笔记冲突：新版没这回事
- 9b302c9e1 归档列表和笔记重叠：新版没这回事
- a7f568a06 不盖掉同步来的归档：已加条目（同步还没有）
- cf9947ec8、467b72539 保留图片的清理：已加条目（配图还没做）
- 95760fea3 归档页显示当天笔记和图片：有测试（笔记）；图片没做
- c3bf01f58 停止钮悬停变宽：新版没这回事
- 532cfb609 截图关掉时照常提供 `todos/v1`：新版没这回事
- d1092d859、ffe662e00 接口勾完也排下一次：有测试
- ba5bdec4d 当天没勾完重复不断：有测试
- 0e82db6b2、71db83959 语言：新版没这回事
- d820722a4 Esc 关设置窗口：新版没这回事
- 2c212faf9 添加时带上备注：有测试
- 0474d7fac 周小结柱子的悬停提示：新版没这回事
- 0e6b20b4c 专注分钟只算一次：有测试
- 10bf0d79c 环的宽度：新版没这回事
- 519188d7c 启动时抢先到的命令：已加条目（见「必须保住的规则」末条）
- 0905a3c26 启动失败不盖新数据：有测试
- 98847fc6e 项目增删是明确请求：新版没这回事
- a1a60e710 行高按标题折行：新版没这回事
- 06a95dfc9 焦点环和少动效：新版没这回事
- 39899816f、e52809ba4 旧数据反复导入：新版没这回事
- eeb40abf8 `localStorage` 被禁：新版没这回事
