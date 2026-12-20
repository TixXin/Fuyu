---
id: C5b
title: 日历第二步：Microsoft Graph（新版 Outlook / Microsoft 365 账户，登录授权）、会前在岛上弹出提醒并带加入按钮、周视图
status: 待做
scope: docs/architecture/calendar-graph-plan.md, docs/features/calendar.md, docs/architecture/src-tauri-map.md, src/desktop/tauri/src/calendar/, src/desktop/tauri/src/user_error_codes.json, src/desktop/ui/features/calendar/, src/desktop/ui/i18n/sections/calendar.ts, src/desktop/ui/i18n/sections/errors.ts, src/desktop/ui/i18n/sections/settings/calendar.ts, tests/unit/calendar/, tests/regression/calendar/, tests/regression/snapshots/calendar/
needs: user
---

## 备注

- 总管 2026-12-20 定：释放并标为 `needs: user`，待用户注册 Microsoft Entra 公共客户端应用并提供 Client ID。
- 代码已在 main：周视图 `d4b2f069f`、会前提醒横幅 `5452e120b`、Microsoft Graph 接入 `c7af009b5`（`feat(calendar): sign in with a Microsoft account to read Outlook / Microsoft 365 calendars (C5b)`）及方案 `20634bd79`。
- 用户需做：按 `docs/architecture/calendar-graph-plan.md` 第 7 节在 Microsoft Entra 注册公共客户端应用，把 Client ID 给开发会话并设 `FUYU_MS_GRAPH_CLIENT_ID`，再用真实个人账号和工作账号各登录实测一次。
- 未做项：设备码兜底和「设置里填自己的 Client ID」没做（属后续代码工作）。

## 交接

- 2026-12-07 06:26 mac-agy-3：已完成：1) Microsoft Graph 接入方案 docs/architecture/calendar-graph-plan.md（20634bd79），含 OAuth PKCE/设备码对比、凭据库存储与刷新、最小权限、与 CalDAV/ICS 及 C215 合并隐藏并存设计、Azure 应用注册步骤和 5 个待用户确认的问题及推荐；2) 会前强提醒横幅完善（5452e120b：5 分钟自动收起上限、立即加入读屏标签及真实组件单测/回归页断言）；3) 日历面板周视图（CalendarWeek 7 列网格、翻周/回本周、会议一键加入、三段切换与设置页默认视图、单测、回归页、searchIndex 与文档）。剩余：Microsoft Graph OAuth 与同步实现，待用户按方案完成 Azure 应用注册并确认 5 个问题后继续。实测清单（本机不另起或重启开发版浮屿，未真岛肉眼观察）：1) 在真岛打开日历页切到「周视图」，核对 7 列布局、深浅色岛对比度、翻周/回本周、点列头跳回单日议程与会议卡一键加入；2) 触发真实会前强提醒横幅，核对「立即加入」打开链接并自动暂停媒体，开会 5 分钟后未操作时横幅自动收起。
- 2026-12-11 10:30 mac-agy-3：2026-12-11 Sonnet 接手（原认领者 mac-agy-3 超 24h 无动静）：先做 Graph 的 Rust 代码（graph_auth/graph 解析与映射、凭据与刷新），授权流程用 mock 单测；真实 Microsoft 登录、Azure 注册应用、Client ID 留给用户
- 2026-12-11 10:39 claude-c5b-graph：2026-12-11 Graph 代码做完待用户：1) 按 docs/architecture/calendar-graph-plan.md 第 7 节在 Entra 注册公共客户端应用，把 Client ID 给我们并在构建环境设 FUYU_MS_GRAPH_CLIENT_ID（没设时登录按钮灰着，提示用 ICS）；2) 用真实个人和工作账号各登录一次实测：授权页、回跳页、日历与会议链接、改密码后出现「重新登录」；3) 会前岛提醒的实测见上一条交接。没做：设备码兜底、设置里自填 Client ID
- 2026-12-19 21:31 agy-gm-close：放回，总管 2026-12-20 定：周视图、会前提醒与 Graph 代码已在 main，待用户注册 Microsoft Entra 应用并提供 Client ID，释放并标 needs: user
