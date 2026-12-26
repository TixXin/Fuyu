# 会话历史

`@fuyu/agent-history` · 浮屿官方插件 · Windows / macOS

记下岛上看到过的 AI 代理会话，几天后还能按天回看、搜索，并跳回对应的窗口。

## 装好后在哪里

- **岛的展开页**：多出「会话历史」一页，按天分组（今天、昨天、日期），每行是标题、代理、目录和最后活动时间。
- **设置 → 插件 → 会话历史**：保留天数和记录范围。

## 怎么用

1. 从装好起岛上看到的会话会自动记下来。要记下标题和目录，到插件详情打开「读取 AI 会话内容」（默认关）；不打开时只按代理和时间记录。
2. 展开岛切到「会话历史」页，顶部搜索标题、目录或远程主机，也可以按代理筛选。
3. 点一条会话，会跳到它对应的终端或编辑器窗口；会话已经关掉时页面底部会提示。

## 设置

- **历史保留**：关 / 3 / 7（默认）/ 30 / 90 天。到期的记录会自动删除；选「关」会停止记录并清掉已有记录。
- **代理**：取消勾选的代理，它的会话不再记录。
- **记录远程（SSH）会话**：默认开。
- **记录会话标题**：默认开。标题可能含敏感内容，关掉后已记录的标题也会一并清除。

## 记什么、存在哪

每个会话每天一条：代理、会话号、标题（可关）、目录、阶段、第一次看到和最后更新时间、远程主机。按天存成 `history/<日期>.jsonl`，放在插件自己的数据目录里，不跨设备同步，不联网。设置在同一目录的 `config.json`（另有 `.bak` 备份）；读不出设置又没有备份时，先暂停记录，也不清理，等你重新选保留多久。

## 限制

- 只记录浮屿运行期间岛上看到的会话；装插件之前的历史不补。
- 岛上「列出多久内的会话」（Agent 设置页）决定能看到多旧的会话，想看多日历史请用这个插件。
- 不读会话内容（「读取 AI 会话内容」授权只用来拿会话列表里的标题和目录），也不新增任何扫描：只在岛上已有的会话变化推送到来时取一次会话列表，合并后写盘。

---

# Session history

`@fuyu/agent-history` · official Fuyu plugin · Windows / macOS

Keeps a record of the AI agent sessions the island has seen, so you can browse and search them by day later and jump back to their windows.

## Where it shows up

- **Island page**: a new "Session history" page grouped by day (Today, Yesterday, dates); each row shows the title, agent, model (when the agent reports one), folder and last activity time.
- **Settings → Plugins → Session history**: how long to keep history and what to record.

## How to use

1. From install on, sessions the island sees are recorded automatically. To record titles and folders, switch on **Read AI conversations** in the plugin's details (off by default); without it sessions are recorded by agent and time only.
2. Open the island and switch to "Session history". Search by title, folder or remote host, or filter by agent.
3. Click a session to jump to its terminal or editor window; if it is closed, a note appears at the bottom.

## Settings

- **Keep history for**: off / 3 / 7 (default) / 30 / 90 days. Expired records are deleted automatically; Off stops recording and clears what was recorded.
- **Agents**: untick an agent to stop recording its sessions.
- **Record remote (SSH) sessions**: on by default.
- **Follow the agents hidden on the island**: on by default. Agents you hide in the island's agent settings are not recorded or shown here (saved records are kept and show again once unhidden); turn it off to record every agent.
- **Record session titles**: on by default. Titles can contain sensitive text; turning it off also removes recorded titles.

## What is recorded and where

One entry per session per day: agent, session id, title (optional), model (optional), folder, phase, first-seen and last-update time, remote host. Stored as `history/<date>.jsonl` in the plugin's own data folder; never synced or sent anywhere. Settings are in `config.json` there, with a `.bak` copy. If they can't be read and there is no copy, recording and clean-up pause until you choose how long to keep history again.

## Limits

- Only sessions seen while Fuyu was running are recorded; nothing from before installing is backfilled.
- The island's "List sessions from the last" (Agent settings) decides how old a session can be and still be seen; use this plugin for multi-day history.
- It never reads session content (the Read AI conversations approval is only used for the titles and folders in the session list) and adds no scanning: it only fetches the session list when the island's existing change push arrives, and writes are coalesced.
