# 日历 `@fuyu/calendar` 对照清单

来源：[行为清单](../../../../docs/architecture/rust-rewrite/productivity.md)第 3 节、[功能设计](../../../../docs/architecture/rust-rewrite/features/productivity.md) 3.4 和 3.7、旧版 main 的代码和修复提交。勾上的是做完并有测试或对过代码的；没勾的后面写原因。

## 行为清单

- [ ] A01 会前 N 分钟起收起的岛显示倒计时，有链接带「加入」，开始后按 `holdMinutes` 保留
- [ ] A02 展开是议程加月历；进行中的高亮，结束的变淡
- [ ] A03 会前横幅：会前 `bannerMinutes` 分钟到开始后 5 分钟（先结束的到结束）；一次运行里每场一次；关了标题只写「会议」
- [ ] A04 20 点后明天调休上班或假期第一天时提醒一次
- [ ] A05 没加日历：「还没有日历」，不联网，仍能看月历和带时刻的待办
- [ ] A06 读不到：继续用上次的日程和提醒，写原因；整次失败写「这次没读到日历」
- [ ] A07 第一轮没读完：「正在同步…」
- [ ] A08 岛关掉时会前和前一晚提醒改系统通知
- [ ] A09 每 15 分钟读一次，刷新按钮马上读，开页用现成结果
- [ ] A10 读上月 1 日到下下月 1 日；`calendars.icloud.com` 节假日订阅读今年和明年
- [ ] A11 一个日历连着失败 3 次、又过了 30 分钟才提醒
- [ ] A12 来源最多 8 个，不存密钥；读不出时不覆盖
- [ ] A13 限额：ICS 16 MB、重复 500 次、CalDAV 20 日历 1000 条每批 100 一次 8 MB、微软 20 日历 1000 条 10 页
- [ ] A14 一次调用最多等 40 秒，卡 10 分钟作废重来
- [ ] A15 插件 `calendar/v1`；`holidays/v1`；`calendar.source/v1`
- [ ] A16 设置项（默认值和取值）：countdownScope、countdownFormat、holdMinutes、bannerEnabled、bannerMinutes、holidayEveReminder、pauseMediaOnJoin、agendaRange、hideDeclined、ignoreFreeInCountdown、mergeDuplicateEvents、foldAllDay、showWeekNumbers、showInternationalFestivals、includeTimedTodos、weekStartsOn、customMeetingDomain、隐藏日历、不倒计时日历、日历颜色、calendarRemindMinutes、calendarShowTitle
- [ ] A17 入会命令：默认没有快捷键；`calendarRemindMinutes` 为 0 时找不到会议
- [ ] A18 加日历：名字最多 40 字，没填用主机名；存之前试读一次
- [ ] A19 添加预设：飞书、钉钉、企业微信、iCloud、Google、Outlook、Microsoft、其他；按地址猜种类
- [ ] A20 节假日订阅一键添加（`calendars.icloud.com`，按语言猜地区）
- [ ] A21 月历：周起始日、周数、休 / 班、有日程的点、上下月、回到今天
- [ ] A22 周视图
- [ ] A23 日标题：节日、国际节日、下一个特殊日、假期还有几天
- [ ] A24 今天以后的日子能直接添加待办
- [ ] A25 带时刻的待办：`H:MM` 或 `H:MM-H:MM` 开头，默认 30 分钟，标题里的链接当会议链接，做完的不显示
- [ ] A26 合并重复：标题、起止、是否全天相同且地点对得上；待办和空标题不合并
- [ ] A27 托盘卡片、桌面组件、悬停卡片、行卡片

## 旧版修复提交

- [ ] F01 ee1cb47c2 钉钉从 `/.well-known/caldav` 找，手动跟重定向
- [ ] F02 36e6fc06c 拒绝 `calendar-query` 时改 `PROPFIND` 加 `calendar-multiget`
- [ ] F03 8373c3fe7 出错详情不带订阅链接和账号
- [ ] F04 599e17a8c 每个日历的密钥每次启动只读一次
- [ ] F05 957a43576 失败说原因；同时只读一轮；调用最多等 40 秒；读不出来源表不覆盖；BOM 能读
- [ ] F06 25167efd2 读失败保留上次会议；睡醒和时钟拨回马上重读
- [ ] F07 22abd40f4 Windows 时区全认；`UNTIL` 按事件时区；缺 `END` 的提醒块和超大 `DURATION` 不影响别的；没有 `UID` 的不互相顶掉
- [ ] F08 9de5d99a3 重复一定会结束；全天只比日期；读不出的 `UNTIL` 只显示第一次；缺结尾的最后一条留下
- [ ] F09 09ebaad6c 微软令牌按系统时间续，401 重试一次
- [ ] F10 7da825307 待办变了要重读
- [ ] F11 2167e4dae 读着的时候删掉或添加别的日历，改动不丢
- [ ] F12 63c4bce17 非 ASCII 的参会人地址不崩
- [ ] F13 b79d8d2f0 指定看某一天的请求只用一次
- [ ] F14 811d51f59 数据落盘：新版没这回事，状态由主程序存
- [ ] F15 07cec2aad、c811bcbfc、986117bdf、39db249f8、6e2e4056d、68174f83b、359bbbc11、3a38efa43：Tauri 命令、钥匙串线程、代理地址、clippy 和测试修整，新版没这回事
- [ ] F16 db81aeea3 快捷键被占的提示：归主程序
- [ ] F17 44f001381、88bb6b00e、ca610a635、84289f542、71db83959：旧界面的版式和颜色，新版没这回事

## 时间（共同要求）

- [ ] T01 时钟拨快几天再拨回：不卡在未来，提醒不丢
- [ ] T02 换时区马上重排到点的事，全天日程仍在原日期
