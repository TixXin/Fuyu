# 更新记录 · Changelog

## 0.4.1

- 设置文件读不出或坏了时，不再当成只保留 7 天去清理历史：有备份就从备份恢复，没有就先暂停记录、不清理，并提醒你重新选保留多久；某一天的历史一时读不出，也不会被新记录整份盖掉。

- When the settings file can't be read or is damaged, history is no longer cleaned up as if it were kept for 7 days: the settings come back from the backup, or, without one, recording and clean-up pause and you are asked to choose again. A day that can't be read for a moment is no longer overwritten by new records.

## 0.4.0

- 清单声明「读取 AI 会话内容」权限（`agents:transcript`）：之后的浮屿版本只把会话标题和工作目录给你授权过的插件。装好或更新后到插件详情打开这个开关，历史里才有标题和目录；不打开照常按代理和时间记录。已经记下的标题和目录保留。
- 需要浮屿 0.3.18-beta.4 或更新。

- The manifest now declares the **Read AI conversations** permission (`agents:transcript`): later Fuyu versions give session titles and working folders only to plugins you approved. Switch it on in the plugin's details after installing or updating to get titles and folders in the history; without it sessions are still recorded by agent and time. Titles and folders already recorded are kept.
- Requires Fuyu 0.3.18-beta.4 or newer.

## 0.3.2

- 历史页第一次读取失败时显示原因提示和「重试」，不再是一片空白；恢复后不再留着旧的报错。
- 修复夏令时切换前后「昨天」标错、保留天数多删或少删一天的问题。
- 修复没有代理活动时过期记录一直不清理，以及同步进行中到来的更新被漏掉的问题。

- When the history page fails to load it now says so and offers "Try again" instead of staying blank, and an old error no longer lingers after recovery.
- Fixed "Yesterday" being wrong and retention being off by a day around daylight saving changes.
- Fixed expired records never being cleared while no agent was active, and updates arriving during a sync being missed.

## 0.3.1

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 0.3.0

- 默认跟随岛上隐藏的代理：在岛的代理设置里隐藏的代理，不再记录、历史页也不显示（已记下的保留，取消隐藏后重新出现）；岛上改了隐藏，历史页跟着变。设置里新增「跟随岛上隐藏的代理」，关掉就记录全部代理。
- 需要岛的版本在 `agents.sessions` 的回答里带 `hiddenProviders`；老版本岛没有该字段，等于没有隐藏的代理，行为和 0.2.0 一样。

- Follows the agents hidden on the island by default: agents hidden in the island's agent settings are no longer recorded and are not shown on the history page (records already saved are kept and come back when the agent is unhidden); changing the hiding on the island updates the page. A new "Follow the agents hidden on the island" setting records every agent when turned off.
- Needs an island whose `agents.sessions` answer carries `hiddenProviders`; on an older island there are simply no hidden agents and behaviour is the same as 0.2.0.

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
