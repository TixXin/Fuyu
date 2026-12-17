# 更新记录 · Changelog

## 0.1.0

- 首个版本：把岛上看到过的 AI 代理会话（代理、会话号、标题、目录、阶段、更新时间、远程主机）按天记到插件自己的数据目录，在岛的展开页按天分组回看，可搜索、可按代理筛选，点一条跳到对应的终端或编辑器窗口。
- 设置：历史保留天数（关 / 3 / 7 / 30 / 90，默认 7，到期自动清理）；记录范围（哪些代理、是否记远程会话、是否记标题）。
- 只订阅岛上已有的会话变化推送，不新增任何扫描、不读会话内容；变化合并后再写盘，收起闲置时不新增 CPU。

- First release: records the AI agent sessions the island sees (agent, session id, title, folder, phase, update time, remote host) per day in the plugin's own data folder, and shows them grouped by day on the island page with search, an agent filter, and a jump to the matching terminal or editor window.
- Settings: how long to keep history (off / 3 / 7 / 30 / 90 days, default 7, expired records are removed automatically) and what to record (which agents, remote sessions, titles).
- It only listens to the session change pushes the island already has: no extra scanning, no session content read, writes are coalesced, and a collapsed idle island uses no extra CPU.
