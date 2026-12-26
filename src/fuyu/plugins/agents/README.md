# AI 会话

把各家 AI 代理的会话合成一张清单，搜索里点一下跳回它的窗口。自己的页面按五种视图列出会话，点一行跳回窗口，也能看正文、发一句、打断。

## 给代理插件用：`agents.harness/v1`

```rust
let harness = cx.service::<HarnessV1>();
cx.run(async move { harness.put(Caller::default(), sessions).await }, Act::Told);
```

- 一次给全自己名下的会话，整份换掉上一份；给空清单就是撤掉。
- 一种 `agent` 只认一个插件：和它的钩子归谁是同一个选择（`relay/v1` 的 `vouch`）。别家报的会话丢掉，同一份里其它 agent 照收；没有插件拿钩子的 agent 谁报都收。选择变了，不归它的撤掉并发 `wanted`。
- `agent`、`id` 必填；`host`、`link`、`remote` 决定点了能跳到哪。
- `turn_ms` 是本轮开始时间（归档的会话靠它知道开了新一轮），`last_prompt` 是最近一次提示；不知道就留空。`listed`、`unseen` 由本插件填。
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
