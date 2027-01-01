# AI 会话

各家 AI 代理的会话、审批和提问都在这里。自己的页面把会话列成列表、按项目分组或紧凑一行，点一行跳回窗口，也能看正文、发一句、打断。子代理收在它所属的会话那一行里，点箭头展开；要你处理的子代理单独一行。

它是主插件，下面的子插件（清单里写 `part_of = "@fuyu/agents"`）分两种：

- **功能**：会话提醒 `agent-notices`、会话历史 `agent-history`、终端和编辑器 `terminals`。
- **代理适配**：Claude Code、Codex 等十家自带，别人也能写。没装那家软件时适配插件不启动。写法见 `src/fuyu/sdk/GUIDE.md`「接一家 AI 代理」。

自带的写在清单的 `parts` 里，从市场装「AI 会话」时一起装。

- **审批卡**：允许、拒绝、总是允许（只放行卡上列出的规则、只在本会话）、回终端处理。命令按代码、改动按差异、计划按 Markdown 显示。计划里的链接另写出目标网址，显示文字对不上的标红。放行类按钮要看完内容才能点，内容太长、只显示了一部分时不给。几家同时等着时排成一队，快捷键 Ctrl+Alt+Y / N / E。
- **代理接入**：页面上的机器人按钮，设置里也有一份。列出每家接没接上，在这里接上、修复、接管旧版、断开。
- **在岛上审批和回答**：一个开关管所有代理。关掉后要批准的请求和提问马上交回终端。第一次启动时沿用旧版浮屿的选择。

## 给代理插件用：`agents.harness/v1`

```rust
let harness = cx.service::<HarnessV1>();
cx.run(async move { harness.put(Caller::default(), sessions).await }, Act::Told);
```

- 一次给全自己名下的会话，整份换掉上一份；给空清单就是撤掉。
- 一种 `agent` 只认一个插件：和它的钩子归谁是同一个选择（`relay/v1` 的 `vouch`）。别家报的会话丢掉，同一份里其它 agent 照收；没有插件拿钩子的 agent 谁报都收。选择变了，不归它的撤掉并发 `wanted`。
- `agent`、`id` 必填；`host`、`link`、`remote` 决定点了能跳到哪。
- `turn_ms` 是本轮开始时间（归档的会话靠它知道开了新一轮），`last_prompt` 是最近一次提示；不知道就留空。`listed`、`unseen` 由本插件填。子代理填 `parent_id`，不填 `turn_ms` 和 `link`，就会收进上级那一行；归档上级时跟着收起。
- `describe` 报上自己带了哪几家、叫什么、钩子接上没有；收到 `setup` 且 `is_for` 是自己时照办。
- `approvals` 交等着的请求，收到 `decide` 就答复代理，再用 `answered` 回话。自己画卡的把 `own_card` 设成真。
- `rules` 说在不在岛上审批。没收到前先留着请求，关着时马上交回。
- 启动时给一次，清单变了再给；收到 `wanted` 时重给。停用或卸载后清单会被撤掉。
- 每个插件最多 100 条，全部最多 240 条，超了先丢结束得久的。

## 读正文和发消息：`agents.transcript/v1`、`agents.control/v1`

- `page(Ask)`：一页最多 40 条，`before` 给 0 是最新一页，给 `Page::before` 或任意一条的 `pos` 是更早的。现在读得了 Claude Code 和 Codex 的记录。
- 发之前先问 `can(Key)`：`send` 有值才发得出去，没有时 `no_send` 说为什么；打断看 `no_interrupt`。
- `send`、`interrupt` 只在用户刚点的那一下调用。
- 关掉的会话由本插件起命令行续聊（`via` 是 `CommandLine`），跑着时 `can` 说在忙，`interrupt` 停掉它。
- `archive`、`pin`、`seen` 改清单。

## 从别处处理审批：`agents.approvals/v1`

`list` 给出正在等的卡，`arrived`、`closed` 两个事件跟着卡走，`grant` 说调用者最多能做什么，`decide` 交一个决定。现在只有随程序带的手机远控能决定，是不是它由主程序答（`relay.is_phone`），别的插件借它转手不算。「允许」先问主程序有没有勾过的手机刚点了这一条（`relay.by_phone`），没有就回 `not-user`；「总是允许」和回答问题一律不收。`origin`、`phone` 只用来显示。决定经 `agents.harness/v1` 的 `decide` 事件交给持卡的代理插件，由它向主程序作答，再用 `answered` 回话。

## 给别的插件用：`agents/v1`

- `sessions`、状态 `sessions`：所有插件交来的会话合成的清单，最近的在前，有变化才发；`status`、`stale`、`remote`、`ended` 原样。归档、设置里不列的、超出时间范围和条数上限的也在里面，只是 `listed` 为假；`unseen` 是还没看过。
- `open(Key)`：跳到那个会话，经 `terminals/v1`；不认识的回 `nowhere`。
