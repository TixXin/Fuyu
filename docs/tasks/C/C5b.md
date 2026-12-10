---
id: C5b
title: 日历第二步：Microsoft Graph（新版 Outlook / Microsoft 365 账户，登录授权）、会前在岛上弹出提醒并带加入按钮、周视图
status: 进行中
owner: mac-agy-3
host: tixxindemacbook-air
claimed: 2026-12-07 05:56
scope: docs/architecture/calendar-graph-plan.md, docs/features/calendar.md, src/desktop/ui/features/calendar/, src/desktop/ui/i18n/sections/calendar.ts, src/desktop/ui/i18n/sections/settings/calendar.ts, src/desktop/ui/windows/settings/searchIndex.json, src/desktop/ui/windows/settings/whatsNewIndex.json, tests/unit/calendar/calendar-week.test.mjs, tests/unit/calendar/calendar-prefs-and-upcoming.test.mjs, tests/regression/calendar/calendar.tsx, tests/regression/calendar/calendarExtraChecks.tsx, tests/regression/snapshots/calendar/calendar.html
---

## 交接

- 2026-12-07 06:26 mac-agy-3：已完成：1) Microsoft Graph 接入方案 docs/architecture/calendar-graph-plan.md（20634bd79），含 OAuth PKCE/设备码对比、凭据库存储与刷新、最小权限、与 CalDAV/ICS 及 C215 合并隐藏并存设计、Azure 应用注册步骤和 5 个待用户确认的问题及推荐；2) 会前强提醒横幅完善（5452e120b：5 分钟自动收起上限、立即加入读屏标签及真实组件单测/回归页断言）；3) 日历面板周视图（CalendarWeek 7 列网格、翻周/回本周、会议一键加入、三段切换与设置页默认视图、单测、回归页、searchIndex 与文档）。剩余：Microsoft Graph OAuth 与同步实现，待用户按方案完成 Azure 应用注册并确认 5 个问题后继续。实测清单（本机不另起或重启开发版浮屿，未真岛肉眼观察）：1) 在真岛打开日历页切到「周视图」，核对 7 列布局、深浅色岛对比度、翻周/回本周、点列头跳回单日议程与会议卡一键加入；2) 触发真实会前强提醒横幅，核对「立即加入」打开链接并自动暂停媒体，开会 5 分钟后未操作时横幅自动收起。
