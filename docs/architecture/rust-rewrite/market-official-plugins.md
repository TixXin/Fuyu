---
status: proposed
last_reviewed: 2027-01-02
---

# 其余官方插件怎么上架

**建议分 5 批，第一批上待办、笔记、计时、倒数日、世界时钟、天气、计算器这 7 个。** 它们不碰账号，也不要系统授权，图和文案大半备好了。先拿它们把「真机过一遍再上架」这套步骤跑顺，后面几批照做。

## 现在的情况

- `src/fuyu/plugins/` 里有 63 个官方插件，上架了 14 个，都是 AI 会话那一套。剩 49 个，都有代码和测试，版本都是 0.1.0。
- **最大的缺口是没在装好的 Fuyu Next 里用过。** 清单里多数没勾的条目是「真机核对」「窄窗口」「用真的旧数据导一次」。
- **清单有一部分过时了。** 好几份还写着主程序画不出悬停卡、桌面组件和插件设置页，或者计时、倒数日的对外接口没定，这些现在都有了。要先对一遍，才知道真正差什么。
- **首次打开会推荐的插件，大多还没上架**，选了也装不上。其中「语音输入」连插件都还没有写，要先从 `src/fuyu/app/packaging/first.json` 里拿掉。
- 流水线不用再改。12 月 30 日为第一批备过投稿，里面的流水线补丁后来另外合入了，投稿文件钉的是旧提交，要重新生成。

## 分批

| 批 | 插件 | 为什么放这里 |
|---|---|---|
| 1，7 个 | `todos` `notes` `timer` `countdown` `world-clock` `weather` `calculator` | 不碰账号和系统授权，出错影响小。都有预览图了 |
| 2，12 个 | `clipboard-history` `snippets` `search` `launcher` `file-shelf` `screenshot` `pins` `music` `lyrics` `system-indicators` `system-monitor` `keep-awake` | 每天都用，首次打开也推荐。要读剪贴板、录屏、键盘这些系统能力，两个系统都得真机看 |
| 3，15 个 | `ai-services` `translation` `ask` `text-actions` `actions` `calendar` `mail` `messages` `push` `agent-usage` `agent-cost` `github-issues` `stock` `image-host` `devices` | 要账号、密钥或系统通知，得用真账号试。`ai-services` 先上，翻译、提问、划词都靠它 |
| 4，11 个 | `daily-widgets` `off-work-countdown` `health-reminders` `teleprompter` `bookmarks` `file-search` `window-snap` `ssh-hosts` `external-storage` `center-pattern` `about` | 用的人少一些，互相不依赖，可以穿插着上 |
| 5，4 个 | `backup` `sync` `local-api` `mobile-bridge` | 会动全部数据，或者对外开口子。要等前面的插件稳定，再单独做安全检查。`sync` 还有 47 条没勾，差得最多 |

同一批里有先后的：

- `music` 要先于 `lyrics`，`screenshot` 要先于 `pins`，`search` 要先于 `launcher`、`snippets`。
- 依赖没上架的插件也能装，只是少一截功能。写成必需的只有：`lyrics` 要 `music`，`translation`、`ask`、`text-actions` 要 `ai-services`，`push`、`mobile-bridge` 要 `agents`。

## 每个插件过这几关

1. **对清单**：没勾的逐条看。主程序已经支持的，补上；这一版不做的，写明并从界面上拿掉，不留点了没反应的开关。
2. **看包**：`fuyu plugin check` 没有错，包不超过大小上限，中英文名字和简介不是占位文字，图标在深浅两种主题下都看得清。
3. **真机用一遍**，Windows 和 Mac 各一次，用装好的发布版，不用开发版：
   - 装上，每一页、收起条、桌面组件、设置项都点到；
   - 退出再开，数据还在；停用、卸载干净；
   - 拿旧版数据的**副本**导一次，旧文件一个字不变；
   - 开着 10 分钟，看内存和处理器有没有一直涨。
4. **配图**：1 到 3 张预览图，不露个人信息。
5. **上架**：照[官方插件怎么上架](market-publishing.md#官方插件怎么上架)开 PR，检查全绿再合入。
6. **从市场装一次**：两台机器都从市场装上，能打开，才算完。

哪一关没过，就把那个插件挪到下一批，不拖住同批的其他插件。

## 怎么做

- 第一批在一个会话里做完，顺便把真机那一关写成能重复跑的步骤。从第二批起按插件分给几个会话，各改各的文件夹。
- 开发在 `main` 上，测试交给 PR 的检查。真机同一台机器一次只给一个会话用。
- **每批上架前给你看一页**：有哪些插件、截图、明知没做的功能。你点头才合入。
- 第一批等 0.1.5 的下一版 Fuyu Next 发布后再上架，用那一版做真机测试。前两关现在就能开始。

## 要你定的

| 问题 | 建议 |
|---|---|
| 批次这样分行不行 | 先做第 1 批。有特别想早点用上的，往前挪 |
| 「语音输入」在首次打开的推荐里 | 先拿掉，等插件写出来再放回去 |
| 没做完的小功能要不要等 | 不等。写进更新说明，以后自动更新补上；会丢数据、点了没反应的必须先修 |
| 第 3 批要用真账号 | 到时候请你登录测试用的账号或密钥，代理不经手 |
