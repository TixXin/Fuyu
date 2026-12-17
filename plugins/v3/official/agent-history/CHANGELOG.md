# 更新记录 · Changelog

## 0.2.0

- 记下并显示每个会话用的模型（来自岛的会话解析，读不到的代理留空）；搜索也能按模型找。0.1.0 记下的历史文件没有模型，照常读取，不会丢。
- 需要岛的版本带 `agents.sessions` 的 `model` 字段；老版本岛上没有该字段，模型栏不显示，其他功能不受影响。

- Records and shows the model each session used (taken from the island's session parsing; agents that do not report one stay blank), and search matches the model too. History files written by 0.1.0 have no model and still load as before.
- Needs an island whose `agents.sessions` carries the `model` field; on an older island the model tag is simply not shown and everything else keeps working.

## 0.1.0

- 首个版本：把岛上看到过的 AI 代理会话（代理、会话号、标题、目录、阶段、更新时间、远程主机）按天记到插件自己的数据目录，在岛的展开页按天分组回看，可搜索、可按代理筛选，点一条跳到对应的终端或编辑器窗口。
- 设置：历史保留天数（关 / 3 / 7 / 30 / 90，默认 7，到期自动清理）；记录范围（哪些代理、是否记远程会话、是否记标题）。
- 只订阅岛上已有的会话变化推送，不新增任何扫描、不读会话内容；变化合并后再写盘，收起闲置时不新增 CPU。

- First release: records the AI agent sessions the island sees (agent, session id, title, folder, phase, update time, remote host) per day in the plugin's own data folder, and shows them grouped by day on the island page with search, an agent filter, and a jump to the matching terminal or editor window.
- Settings: how long to keep history (off / 3 / 7 / 30 / 90 days, default 7, expired records are removed automatically) and what to record (which agents, remote sessions, titles).
- It only listens to the session change pushes the island already has: no extra scanning, no session content read, writes are coalesced, and a collapsed idle island uses no extra CPU.
