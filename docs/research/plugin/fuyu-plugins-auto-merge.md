# fuyu-plugins 上架 PR 的自动合并为什么不触发

> 日期：2026-12-10。问题：`pnpm plugin:publish-official` 在 `TixXin/fuyu-plugins` 开的上架 PR 打开了自动合并（auto-merge），v0.3.17-beta.3 / beta.4 两次（[#68](https://github.com/TixXin/fuyu-plugins/pull/68)、[#69](https://github.com/TixXin/fuyu-plugins/pull/69)）都没自己合，要总管手动合，原因是什么。范围：用 `gh api` 读了 fuyu-plugins 的规则集（含历史版本和 rule-suites 评估记录）、旧式分支保护、仓库设置、`.github/workflows`、#64/#68/#69 的时间线、检查运行与工作流运行，并拿 `TixXin/fuyu` 主仓库做对照；查了 GitHub 社区讨论和 githubstatus。只读，没改任何设置、没推提交。来源：v0.3.17-beta.4 发版复盘第 5 项。

## 结论

1. **fuyu-plugins 里自动合并从没成功过一次。** 全仓库只有 #64、#68、#69 三个 PR 开过自动合并（都是 `publish-official.mjs` 在 2026-12-07 加上 `gh pr merge --auto` 之后），三个全是手动合的。
2. **#64、#68 的根因已确认：规则集要求 1 个审批，而审批没人能给。** 规则集「main protection」在 2026-11-22 到 2026-12-10 05:17Z 之间是 `required_approving_review_count: 1`。上架 PR 的作者就是唯一的管理员 TixXin，GitHub 不允许作者批自己的 PR；仓库里的 `approve-v3.yml` 只批「协作者自己的插件、复审绿色」的例行更新，官方插件既「不是 @tixxin 的插件」又是黄色复审，一律留给维护者。所以自动合并在规则意义上是**正确地一直等**。
3. **#68 改成 0 个审批后也不合，是因为改规则集不会唤醒自动合并（推断）。** 自动合并只在 PR 上有新事件（推提交、检查跑完、提交审批）时重新判断。#68 的检查在 12-09 17:07Z 就跑完了，05:17Z 改规则集之后 PR 上再没有任何事件，自动合并就一直睡着，05:24Z 被手动合入。GitHub 官方文档没写「改规则集不触发重判」，这一条是按事件时间线推出来的，没在 GitHub 那边核实。
4. **#69 的原因没能从配置上找出来，已排除的见下表；暂定为 GitHub 异步自动合并在这个仓库上没被触发。** #69 打开自动合并时审批数已经是 0；最后一个提交 `b0d40ba` 的两个必需检查 `check`、`v3-report` 在 18:03:11Z 全绿；18:11:35Z 手动合入时规则集评估（rule-suite）四条规则全是 `pass` 而不是 `bypass`，即手动合并并没有用到管理员绕过，说明合并条件当时确实满足。同样的设置在 `TixXin/fuyu` 主仓库里自动合并 6–7 秒内就触发（[#1887](https://github.com/TixXin/fuyu/pull/1887)、[#1879](https://github.com/TixXin/fuyu/pull/1879)），所以不是账号或 `gh` 用法问题。

## 处理结果（2026-12-10，用户定：建议 1–3 都照做）

- 建议 1：`scripts/plugins-v3/publish-official.mjs` 开 PR 后仍先开自动合并兜底，再前台每 15 秒用 `gh pr checks --required --json` 查必需检查，全绿就 `gh pr merge --merge --delete-branch`；检查失败、5 分钟内一个必需检查都没报上来、30 分钟没跑完都以退出码 1 打出 PR 地址。已有上架 PR 开着时，重跑脚本会接着等它的检查再合，所以修好 PR 或改了规则集后重跑一次就行（建议 3 也靠这个落地）。
- 建议 2：fuyu-plugins 的旧式分支保护已删（`DELETE /repos/TixXin/fuyu-plugins/branches/main/protection`），删前只有 `enforce_admins: true`；规则集的 4 条规则仍生效，`main` 仍显示受保护。要恢复就重建一条只勾「Do not allow bypassing the above settings」的 `main` 规则。下一次上架时看自动合并有没有在检查通过后几秒内抢先合入，就能知道它是不是原因（脚本会打 `Auto-merge merged …`）。
- 建议 3：写进了 `fuyu-official-plugin` skill 第 5 步（改规则集后重跑脚本）。

## 建议（改设置和改脚本都等用户定）

按推荐顺序：

1. **改 `scripts/plugins-v3/publish-official.mjs`：不再依赖 GitHub 的异步自动合并，开 PR 后自己等必需检查再直接合。** 开完 PR 先照旧 `gh pr merge --auto --merge`（作兜底），然后前台跑 `gh pr checks <PR> --repo TixXin/fuyu-plugins --required --watch --fail-fast`，全绿后再跑 `gh pr merge <PR> --repo TixXin/fuyu-plugins --merge`（PR 已被自动合并合掉时这一步报已合并，当成功处理）；检查挂了就打印 PR 地址退出，和现在失败时的提示一样。这正是两次人工补救做的事，手动合并在规则集里评估为 `pass`，不需要任何绕过权限，也不需要改 fuyu-plugins 的设置。代价是脚本要多等 2–3 分钟（#69 的检查跑了约 2 分钟）。
2. **（可选，需用户在 fuyu-plugins 设置里操作）删掉 fuyu-plugins 遗留的旧式分支保护规则。** 它只剩「管理员也受约束」（`enforce_admins: true`）一项，别的要求都关着，保护已经全由规则集负责；主仓库 `TixXin/fuyu` 的旧式规则是 `enforce_admins: false`，这是两边能看到的少数差别之一。删掉可以排除它对自动合并的干扰，但**没有证据表明它就是原因**，删了之后要在下一次上架时看自动合并是否在检查跑完后几秒内触发来验证。
3. **以后再改审批数之类的规则集设置，要给等着的 PR 补一个事件**，比如 `gh pr merge <PR> --disable-auto` 后再 `--auto --merge`，或者直接手动合；不要指望改完设置它自己合。
4. **顺手：** `gh pr merge --auto --delete-branch` 的删分支在自动合并路径上不生效（fuyu-plugins 的 `delete_branch_on_merge` 是关的），`publish/official-v3-*` 分支会留在 fuyu-plugins 里，可以在第 1 条直接合并时一起删，或打开仓库的「合并后自动删分支」。

不建议为了让自动合并能走而把审批数改回 1 再给官方插件加自动审批，或给 Actions 更大的绕过权限：现在 0 审批 + 必需检查已经够把关，审批只会让自动合并多一个卡住的点。

## 详细

### fuyu-plugins 当前的保护配置（2026-12-10 查询）

| 项 | 值 | 来源 |
|---|---|---|
| 仓库 `allow_auto_merge` | `true`（合并方式 merge / squash / rebase 都允许） | `gh api repos/TixXin/fuyu-plugins` |
| 规则集 | 只有一条 `main protection`（id 27350247，active，作用于默认分支） | `gh api repos/TixXin/fuyu-plugins/rulesets` |
| 必需检查 | `check`、`v3-report`，都限定 GitHub Actions（integration 15368），不要求分支最新（strict false） | `gh api repos/TixXin/fuyu-plugins/rules/branches/main` |
| PR 规则 | 审批数 0；不要求代码所有者审批；不要求最后一次推送被批；推送后撤销旧审批；`require_extra_approval_for_unattributed_changes: true` | 同上 |
| 合并队列 | 没有（规则里无 `merge_queue`） | 同上 |
| 绕过名单 | DeployKey 始终绕过；仓库管理员角色（id 5）仅在 PR 上绕过（`bypass_mode: pull_request`） | `gh api repos/TixXin/fuyu-plugins/rulesets/27350247` |
| 旧式分支保护 | 存在，只开了 `enforce_admins`；GraphQL 显示不要求审批、不要求检查 | `gh api .../branches/main/protection` 与 GraphQL `branchProtectionRules` |
| Actions 能否批 PR | `can_approve_pull_request_reviews: true`（给 `approve-v3.yml` 用） | `gh api .../actions/permissions/workflow` |

旧式保护的子接口 `.../protection/required_pull_request_reviews` 会返回 `required_approving_review_count: 1`，但 GraphQL 的 `requiresApprovingReviews` 是 `false`，主仓库也一样返回 1 而自动合并照常工作，所以这是关掉后残留的存量值，不是生效中的要求。

`require_extra_approval_for_unattributed_changes` 在 GitHub 官方文档里没查到字段说明；能找到的二手资料说它针对「不归属到某个人的 Copilot 代理 PR」，在基础要求至少 1 个审批时再加 1 个（未核实）。#68/#69 的提交作者和提交者都关联到 TixXin 账号，主仓库也开着同一项，所以它不是原因。

### 规则集的审批数变化

`gh api repos/TixXin/fuyu-plugins/rulesets/27350247/history`：

| 版本 | 时间（UTC） | `required_approving_review_count` |
|---|---|---|
| 57937230 | 2026-11-16 04:34 | 建立 |
| 59032689 | 2026-11-22 08:22 | 1 |
| 61987403 | 2026-12-10 05:17 | 0 |

### 三个开过自动合并的 PR

| PR | 自动合并打开 | 必需检查全绿 | 合入 | 当时审批数 | 卡住的原因 |
|---|---|---|---|---|---|
| [#64](https://github.com/TixXin/fuyu-plugins/pull/64) | 12-08 13:50:01Z | 当天 | 12-09 14:14:34Z（先 `auto_merge_disabled` 再手动合） | 1 | 缺审批，作者批不了自己，`approve-v3` 不批官方插件 |
| [#68](https://github.com/TixXin/fuyu-plugins/pull/68) | 12-09 17:05:12Z | 12-09 17:07:04Z | 12-10 05:24:05Z 手动 | 1，05:17Z 起 0 | 先缺审批；改成 0 后 PR 上没有新事件，自动合并没重判 |
| [#69](https://github.com/TixXin/fuyu-plugins/pull/69) | 12-10 17:49:49Z | 第一个提交 `3f1801c` 的 `v3-report` 失败；`b0d40ba` 18:03:11Z 全绿 | 12-10 18:11:35Z 手动 | 0 | 配置上找不到，见下 |

#30–#63 都没开过自动合并，是直接手动合的。

### #69 逐项排除

- **必需检查名对得上**：`b0d40ba` 上的检查运行有 `check`（18:01:49Z success）和 `v3-report`（18:03:11Z success），应用都是 github-actions（app id 15368），和规则集要求一致；两个都在同一个检查套件（Check submission 工作流，运行 48611166311）里，没有同名的重复检查。
- **没有审批要求**：GraphQL `reviewDecision` 为 `null`（不需要审批时就是 null），规则集审批数 0，不要求最后推送被批、不要求代码所有者。
- **没有合并队列**、不要求分支最新、没有会话解决要求。
- **自动合并没被关掉**：时间线只有 `auto_merge_enabled`，没有 `auto_merge_disabled`；合入后 `autoMergeRequest` 仍是 17:49:49Z 那次（主仓库已自动合入的 PR 也保留这个字段，所以这不说明什么）。中途推的 `b0d40ba` 是同一作者推的，主仓库 #1887、#1879 也是开了自动合并后再推提交，照样自动合入。
- **手动合并没走绕过**：`gh api repos/TixXin/fuyu-plugins/rulesets/rule-suites/5724595461`（合并提交 `ae346be`）结果 `pass`，`pull_request`、`required_status_checks` 都是 `pass`。对照：Publish v3 随后直推 main 的 `0571879` 那次是 `bypass`，详情写着「Changes must be made through a pull request.」。
- **不是那个永远排队的 Cursor 检查套件**：`b0d40ba` 上有一个 `cursor` 应用的套件一直 `queued`、0 个运行；但主仓库 PR 上也有 `cursor` 和 `claude` 两个这样的套件，自动合并照常触发，而且它们不在必需检查里。
- **不是 `approve-v3.yml` 干扰**：它在 18:03:17Z 跑完（运行 48611582624），日志是「Left for a maintainer」（官方插件不是 @tixxin 的、复审黄色），只读了审批列表，没提交审批也没改 PR。
- **GitHub 故障**：githubstatus 上 12-10 17:16–17:32Z 有一次影响 Issues / Pull Requests / Actions 的「critical」事故，但在 #69 开自动合并（17:49Z）之前已经恢复；18:01Z 起的事故只涉及 Copilot。不能排除余波，未核实。

和主仓库 `TixXin/fuyu`（自动合并正常）相比，fuyu-plugins 能看到的差别只有：旧式保护 `enforce_admins` 为 true（主仓库 false）、绕过名单多一个 DeployKey、必需检查两个（主仓库一个）、推送后撤销旧审批开着（主仓库关）、Actions 可以批 PR。这些都不应该挡住已满足条件的合并，所以 #69 留作「未查明」，用建议第 1 条绕开，第 2 条作为下一次上架时的验证实验。

## 来源

- GitHub REST：`repos/TixXin/fuyu-plugins`、`/rulesets`、`/rulesets/27350247`、`/rulesets/27350247/history/{59032689,61987403}`、`/rules/branches/main`、`/branches/main/protection`、`/rulesets/rule-suites` 与 `/rule-suites/{5724595461,5724648958}`、`/issues/{64,68,69}/timeline`、`/commits/{3f1801c,b0d40ba}/check-runs` 与 `/check-suites`、`/actions/runs`、`/contents/.github/workflows/{approve-v3,check-submission}.yml`、`/contents/scripts/v3/approve.mjs`；GraphQL `branchProtectionRules`、`pullRequest(69)`。查询日期 2026-12-10。
- 对照：`TixXin/fuyu` 的规则集、旧式保护、[#1887](https://github.com/TixXin/fuyu/pull/1887) 与 [#1879](https://github.com/TixXin/fuyu/pull/1879) 的时间线和检查完成时间。
- 本仓库 [scripts/plugins-v3/publish-official.mjs](../../../scripts/plugins-v3/publish-official.mjs)（自动合并调用在 `options.autoMerge` 分支，提交 e877205fb 引入）。
- [GitHub 状态页事故列表](https://www.githubstatus.com/history)（2026-12-10 的事故时间）。
- [GitHub 文档：规则集可用规则](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)（没找到 `require_extra_approval_for_unattributed_changes` 的说明）。
- 社区讨论（只作参考，非官方）：[auto-merge doesn't work with rulesets #162623](https://github.com/orgs/community/discussions/162623)、[ruleset bypass only works in Evaluate mode #153705](https://github.com/orgs/community/discussions/153705)。
