# macOS 上读取其他应用的通知

> 日期：2026-12-01。问题：浮屿能不能在 Mac 上把任意应用的系统通知搬到岛上（C57 的 Mac 部分）。范围：GitHub 上 boring.notch（TheBoredTeam/boring.notch）的 PR、issue、源码和发版说明，DynamicLake 的介绍页与评测，9to5Mac、Michael Tsai 博客、Mac Power Users 论坛关于 Sequoia 通知数据库的讨论；关键词 notch notification mirroring、AXObserver notificationcenterui、usernoted db2、Sequoia notification database TCC。相关任务：C57（#1349）。

## 结论

**这一版 Mac 不做，设置里标「仅 Windows」。** 理由：

1. **没有公开接口。** macOS 没有 Windows `UserNotificationListener` 那样让第三方读别的应用通知的 API。
2. **能走的路只有辅助功能读屏。** boring.notch 2.8 rc（dev 分支）的做法是用一个 XPC 辅助进程给 `com.apple.notificationcenterui` 挂 `AXObserver`，从横幅窗口的辅助功能树里读标题、副标题、正文，再把系统横幅挪出屏幕。要用户授予辅助功能权限，且只读得到正在屏幕上显示的横幅：专注模式、「预览：从不」、锁屏时都读不到内容。
3. **它自己的 issue 列出的问题和我们的验收冲突**：转发型应用（如 iPhone 镜像、浏览器网页通知）认不出真正的来源（#1617、#1736）；打开通知中心历史时旧通知被当成新通知再弹一次（#1577、#1579）；系统通知进程重启后监听失效（#1719）；系统横幅先闪一下再被挪走（#1721）；图标经常拿不到（#1605）。依赖未公开的窗口结构，每次系统大版本都可能失效。
4. **读数据库不可行。** Sequoia 起通知数据库移到 `~/Library/Group Containers/group.com.apple.usernoted/db2/db`，受 TCC 保护（此前能直接读是漏洞 CVE-2024-40838，已修）；要完全磁盘访问权限，而且读别的应用通知内容的路子正是苹果在堵的。另有说法 Tahoe 26.3 又修了相关漏洞 CVE-2026-20648，未核实。

**以后要做的前提**：苹果出公开接口，或者辅助功能方案在 boring.notch 正式版里稳定一个大版本以上（上面几个 issue 都关掉）。到时候另开任务，不在 C57 里做。

## 详细

| 做法 | 要的权限 | 能拿到 | 问题 |
|---|---|---|---|
| 辅助功能读横幅（boring.notch 2.8 rc） | 辅助功能 | 屏幕上横幅的标题、副标题、正文；应用名靠横幅里的文本猜 | 只有横幅显示时才有；来源识别、重复、监听失效、闪烁、图标见上 |
| 读 usernoted 数据库 | 完全磁盘访问 | 历史通知全部内容 | Sequoia 起受 TCC 保护；苹果在持续修相关漏洞；格式未公开 |
| 公开 API | — | — | 没有。`UNUserNotificationCenter` 只管自己应用的通知 |

DynamicLake 宣传能在刘海里显示其他应用的通知，没找到它实现方式和所需权限的公开资料（未核实）。

## 来源

- boring.notch 通知镜像 PR：https://github.com/TheBoredTeam/boring.notch/pull/1503
- 源码（dev 分支）：https://github.com/TheBoredTeam/boring.notch/blob/dev/BoringNotchXPCHelper/NotificationWatcher.swift
- 相关 PR / issue：https://github.com/TheBoredTeam/boring.notch/pull/1617 、/pull/1579 、/pull/1719 、/pull/1721 、/issues/592 、/issues/1577 、/issues/1586 、/issues/1605 、/issues/1736
- boring.notch 发版说明（2026-12-01 查，2.8 仍是 rc）：https://github.com/TheBoredTeam/boring.notch/releases
- 9to5Mac 关于 Sequoia 通知数据库的文章（2024-09-01）：https://9to5mac.com/2024/09/01/security-bite-apple-addresses-privacy-concerns-around-notification-center-database-in-macos-sequoia/
- Michael Tsai 博客（2024-07-15）：https://mjtsai.com/blog/2024/07/15/sequoia-finally-addresses-notification-center-privacy
- Mac Power Users 论坛讨论：https://talk.macpowerusers.com/t/big-problems-with-the-system-process-usernoted/42998
- DynamicLake 评测：https://thesweetbits.com/tools/dynamiclake-review/ ；Product Hunt 页：https://www.producthunt.com/p/dynamiclake/dynamiclake-2
