# 多会话并行开发：外面的做法

> 日期：2026-12-22。问题：一个总管会话、一个推手会话、十几个干活的会话同时改一个仓库，外面有哪些经过验证的做法可以学。范围：Claude Code 官方文档、Anthropic 工程博客、martinfowler.com、OpenAI 开发者社区、Mergify 和 GitHub 的合并队列文档、dev.to 上的个人实践。关键词：parallel Claude Code sessions、orchestrator cost、agent teams、prompt cache TTL、merge queue batching、git worktree vs clone。相关任务：无。我们自己的数据和整改清单在 [workflow-review-2026-12-22.md](../../investigations/meta/workflow-review-2026-12-22.md)。

## 结论

1. **贵在总管的上下文，不在干活的会话。** 唯一有实测数字的一篇里，总管 59% 的花费发生在上下文超过 60 万 token 以后。
2. **状态写进文件，总管只读结论。** 总管不翻子会话的原始记录；每个会话留一份进度文件，换人时从文件接着做。
3. **一波 2–5 个。** 官方建议团队从 3–5 个起步，另一篇的经验是一波 2–4 个。没有任何来源实测过十几个同时跑更划算。
4. **一批里多数会失败时，不该攒批。** Mergify 文档直接写了：多数批次会挂的时候，攒批是错误的工具；先把不稳的测试隔离出来。
5. **审查按影响面分级。** 高风险改动多看一轮，低风险的只做机械检查。

这些来源大多是个人经验或厂商文章，只有第 1 条来自一次实际运行的日志统计，而且是作者自己统计的，没人复核。

## 详细

### 成本和上下文

| 做法 | 来源 | 可信度 |
|---|---|---|
| 每次请求都会重发整个上下文，开一整天的会话会一直消耗额度；换任务就 `/clear` | [Claude Code：成本](https://code.claude.com/docs/en/costs) | 官方 |
| 空闲会话也会因为定时任务、后台命令和跨会话消息被叫醒，重发上下文 | 同上 | 官方 |
| 订阅用户的主对话缓存留 1 小时，子代理、workflow 默认只留 5 分钟；`subagentPromptCacheTtl` 可以改成 `1h`，写入更贵 | [Claude Code：提示缓存](https://code.claude.com/docs/en/prompt-caching) | 官方 |
| 一次运行处理 63 亿 token，98% 是缓存读取；总管 59% 的花费在超过 60 万 token 之后；12% 花在被额度打断的代理上；沿用最高思考档的子代理用量约 2 倍，产出一样 | [OpenAI 社区：减少编排](https://community.openai.com/t/scaling-multi-agent-coding-keep-the-intelligence-reduce-the-orchestration/1403652) | 实测，单人单次 |
| 问一句进度就把子代理的原始记录拉进总管，之后一直占着上下文 | [The Orchestrator's Tax](https://martinfowler.com/articles/orchestrator-tax.html) | 个人经验 |

### 分工和交接

| 做法 | 来源 | 可信度 |
|---|---|---|
| 从 3–5 个队员起步，每人 5–6 个任务，各管一组不同的文件 | [Claude Code：agent teams](https://code.claude.com/docs/en/agent-teams) | 官方 |
| 进度日志加一份 JSON 功能清单，代理只许改「通过」字段；用 JSON 是因为模型不容易把它改坏 | [Anthropic：长时间运行的代理](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents) | 官方工程实践 |
| 每次开工先读进度文件和 `git log`，跑一次基本检查，再只做一件事 | 同上 | 官方工程实践 |
| 有别的会话在写时，不做影响整个仓库的 git 操作（例如 stash） | [The Orchestrator's Tax](https://martinfowler.com/articles/orchestrator-tax.html) | 一次事故 |
| 工作副本隔开了代码，但隔不开 `~/.claude` 里的共用文件，要加锁或分目录 | [三个会话并行 8 小时](https://dev.to/kenimo49/i-ran-3-claude-code-sessions-in-parallel-for-8-hours-they-overwrote-each-others-context-twice-4bba) | 个人经验 |

### 合入和审查

| 做法 | 来源 | 可信度 |
|---|---|---|
| 攒批只在多数改动都能过时划算；失败的批次要拆开找出坏的那个，其余照常合入 | [Mergify：batches](https://docs.mergify.com/merge-queue/batches/) | 厂商文档 |
| 拆批的前提是失败为真；不稳的测试先隔离，否则白拆 | [Mergify：批次失败](https://docs.mergify.com/merge-queue/batches/failures) | 厂商文档 |
| GitHub 合并队列会把失败的 PR 踢出去，再重建后面的组 | [GitHub：合并队列](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue) | 官方 |
| 按影响面分级审查；改动要小，还要附证据 | [Agentic Code Review](https://addyosmani.com/blog/agentic-code-review/) | 观点，引用了第三方数据 |

## 没查到的

- 十几个会话同时改一个仓库的对照数据。
- 官方对「等很久的测试时怎么不让缓存过期」的建议：文档里没有。
- Google 讲不稳测试的那篇文章没读到正文，这里没有引用它的数字。
- GitHub 合并队列能不能用在个人账号的仓库上：读到的页面没写，未核实。
