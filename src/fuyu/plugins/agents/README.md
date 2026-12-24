# AI 会话

把各家 AI 代理的会话合成一张清单，搜索里点一下跳回它的窗口。自己还没有页面。

## 给代理插件用：`agents.harness/v1`

```rust
let harness = cx.service::<HarnessV1>();
cx.run(async move { harness.put(Caller::default(), sessions).await }, Act::Told);
```

- 一次给全自己名下的会话，整份换掉上一份；给空清单就是撤掉。
- `agent`、`id` 必填；`host`、`link`、`remote` 决定点了能跳到哪。
- 启动时给一次。停用或卸载后清单会被撤掉，再开要重新给。
- 每个插件最多 100 条，全部最多 240 条，超了先丢结束得久的。

## 给别的插件用：`agents/v1`

- `sessions`、状态 `sessions`：所有插件交来的会话合成的清单，最近的在前，有变化才发；`status`、`stale`、`remote`、`ended` 原样。归档、设置里不列的、时间范围和条数上限只管本插件给人看的清单（现在是搜索），不从这里去掉。
- `open(Key)`：跳到那个会话，经 `terminals/v1`；不认识的回 `nowhere`。
