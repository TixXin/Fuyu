# GitHub issue 的进度和模式标签

> 日期：2026-12-07。问题：让每个 issue 在列表上都像群反馈那样挂着标签，一眼看出进度（待做、正在做、等你……）和是用什么模式在做（Mac 会话、Windows 会话、自动驾驶、云端……）；调研别人怎么做，给出改规则的方案。范围：GitHub 官方文档和 changelog（issue types / fields / statuses、Copilot 代理）、Kubernetes 和 GitLab 的标签体系、用标签给 AI 代理认领 issue 的开源仓库、「标签即代码」的同步工具；本仓库的标签、`docs/tasks/README.md`、`scripts/tasks/`、`.github/workflows/claude-fix.yml`，浮汐仓库的 `bridge/fuxi_bridge/{issues,autopilot}.py`。相关任务：F67（#1610）、F68（#1611）。

## 结论

1. **用标签，不等 GitHub 原生状态。** GitHub 2026-11-23 出了原生「issue 状态」，但还是预览版、值固定（Backlog / Todo / In progress / In review / Done / Not planned / Duplicate），表达不了「模式」，自动变化又靠「issue 关联 draft PR」，我们攒批 land、不写 `Closes #N`，触发不了。issue fields 个人仓库已能用（单选、多选等），但列表上的显示和筛选不如标签直接。标签是唯一今天就能像截图那样挂在列表行上、能 `label:` 筛选、浮汐和 `gh` 都已经在读的东西。
2. **加两组互斥标签，前缀分组**：`进度/…`（每个开着的 issue 恰好一个，七个值）和 `模式/…`（在做的时候一个，父任务可以多个）。Kubernetes 的 `kind/`、`triage/` 和 GitLab 的 scoped labels 都是这个思路；GitHub 没有「同组自动互斥」，由我们的脚本保证。
3. **标签不靠人手打，由脚本从现有的真相算出来。** 进度和模式的真相已经在任务文件（`status`、`owner`、`host`、`needs`、`issue`）和浮汐的自动驾驶状态里；新增一个「按任务算出应有标签、和 issue 现有标签对齐」的同步命令，挂进 `task:claim`、`tasks add/release/done/drop` 和 land 流程，再加一个 GitHub Action 在 `main` 更新时和每天兜底对齐一次。
4. **顺带解决撞车。** 别人用标签认领的经验是：多个代理共用一个 GitHub 账号时，assignee 区分不了谁在做，标签可以（见来源 [claim-label]）。把 `进度/进行中` 加进浮汐自动驾驶的跳过清单，自动驾驶就不会去碰会话已经认领的 issue。
5. **旧的触发标签保留**：`claude-fix`、`fix-mac`、`fix-win`、`fix-fg` 是「交给谁去做」的命令，继续用；它们触发后由执行方换上 `模式/…`。`fix-local`（旧名兼容）和空描述的 `fix-fg` 补描述，不删。

## 方案

### 标签清单

名字用中文、`组/值` 格式（和 Kubernetes `kind/bug` 一样，搜索写 `label:"进度/进行中"`），描述写中英两句。颜色按组分色系，进度按阶段换色，列表上一眼能分开。

**进度**（开着的 issue 恰好一个；关闭时去掉）

| 标签 | 什么时候 | 从哪算 |
|---|---|---|
| `进度/待分诊` | 新 issue，还没人看过、没建任务 | issue 没对应任务，也没被浮汐分诊 |
| `进度/待做` | 已建任务，没人认领 | 任务 `status: 待做` |
| `进度/进行中` | 有会话或代理在做 | 任务 `进行中`；或浮汐自动驾驶 / `claude-fix` 正在跑 |
| `进度/等你` | 只有你能做，或等你回答、验收 | 任务 `待用户确认`，或 `needs: user` |
| `进度/待合入` | 做完了，提交在 land PR 里等合 | 任务已 `done` 但 `origin/main` 上还没有；或 issue 关联了 PR（`Fixes #N`） |
| `进度/已合入` | 已合入 main，等回复并关闭 | `origin/main` 上任务已完成，issue 还开着（`pnpm progress` 列的那一类） |
| `进度/卡住` | 代理没修成 | 现有 `claude-stuck`（保留它，同时换成这个进度） |

`fixed-in-beta`（已在测试版修复，待确认）照旧，按 2026-12-07 的规则 issue 合入就关，所以它大多出现在已关闭的 issue 上，不另设进度值。

**模式**（谁在做；只在 `进行中`、`待合入`、`卡住` 时挂）

| 标签 | 含义 | 从哪算 |
|---|---|---|
| `模式/Mac 会话` | Mac 上的 Claude Code / Codex 等会话认领 | 任务 `host` 是 Mac 的机器名（`tixxindemacbook-air` 及别名） |
| `模式/Windows 会话` | Windows 上的会话认领 | `host` 是 Windows 的机器名（`desktop-1td3u0t`、`tixxin-computer`…） |
| `模式/自动驾驶` | 浮汐自动驾驶在分诊、实现或等合并 | 浮汐自动驾驶写 |
| `模式/云端代理` | `claude-fix` 工作流在 GitHub Actions 上跑 | 工作流开跑时写 |
| `模式/本机脚本` | 浮汐 `/修` 交给 `fix-local.sh` / `fix-win.ps1` | 修复脚本开跑时写（前台弹窗仍看 `fix-fg`） |
| `模式/人工` | 你本人在做（真机实测、要账号的） | `needs: user` 且你认领 |

任务文件的 `host` 只有机器名、没有平台，所以机器名到 Mac / Windows 的对应放在同步脚本旁的一张小表里，新机器加一行；查不到的机器名不挂模式标签，同步命令的输出提示补表。

**父任务**（如 C204、E92）：进度取子任务里最「靠前」的（有一个进行中就是进行中），模式取所有在做子任务的并集，可以同时挂两个。

**来源和类型**：`from-wechat`、`bug`、`enhancement` 不动。自建任务的 issue 目前一个类型标签都没有，这次不强制补：标题里的 `[C219]` 已经说明分组，硬猜 bug / enhancement 容易错。

### 谁来写

```text
任务文件 / 浮汐状态 ──算──▶ 应有标签 ──对齐──▶ issue 标签
         ▲                              （只动 进度/ 和 模式/ 两组）
 task:claim · tasks add/release/done/drop · land · mq:wait
 GitHub Action：push 到 main、每天一次
 浮汐：分诊 / 实现 / 合并 / 卡住 各阶段
```

- **同步命令**：`pnpm issue labels [--dry-run] [<编号…>]`，读本地和 `origin/main` 的任务文件算应有标签，对每个开着的 issue 只增删 `进度/`、`模式/` 两组，别的标签不碰；`--dry-run` 只打印差异。没对应任务、也没 `模式/自动驾驶` 等外部标签的 issue 记 `进度/待分诊`。
- **即时**：上面几个任务命令成功后顺手同步那一个 issue，失败只警告、不拦命令（标签只是显示，锁还是任务文件）。
- **兜底**：`.github/workflows/issue-labels.yml` 在 issue 新开、关闭、重开时同步那一个，任务文件合入 `main` 时和每天跑一次全量对齐，修掉本机命令没联网、别的机器的会话、手动改动造成的偏差。它只看 `origin/main`，本机刚认领还没推的任务在那里还是「待做」，所以它带 `--keep-claims`：不把 `进度/进行中` 降回 `待做` / `待分诊`。
- **标签本身即代码**：`scripts/issues/labelCatalog.mjs` 列出所有标签的名字、颜色、描述和机器名对照表，同步命令先 `gh label create --force` 建齐。不用第三方 label-sync Action，也不另放 YAML（仓库没有 YAML 解析依赖），`gh` 已经够用。
- **浮汐**（另一个仓库）：自动驾驶各阶段写 `进度/` 和 `模式/自动驾驶`，`fix-local.sh` / `fix-win.ps1` 开跑写 `模式/本机脚本`；`GH_SKIP_LABELS` 加上 `进度/进行中`、`进度/等你`，避免抢会话手里的 issue。`claude-fix.yml` 开跑时写 `进度/进行中` + `模式/云端代理`，失败分支在换 `claude-stuck` 时一起换 `进度/卡住`。

### 规则改动（`docs/tasks/README.md`「GitHub issue」节加一条）

> **标签**：每个开着的 issue 有且只有一个 `进度/` 标签，在做时有 `模式/` 标签，由 `pnpm issue labels` 和任务命令自动维护，不手动打这两组；要改就改任务（认领、交接、`done`）。清单和颜色在 `scripts/issues/labelCatalog.mjs`。

`fuyu-task` skill 不需要新步骤：认领、完成这些命令本身会同步。

### 和其他做法比

| 做法 | 列表上看得到 | 能表达模式 | 自动化 | 结论 |
|---|---|---|---|---|
| 标签（本方案） | 是，彩色胶囊 | 是 | 自己写，`gh` 就能 | 选它 |
| 原生 issue 状态（2026-11 预览） | 看板上是；列表待核实 | 否，值固定 | 靠关联 PR / 指派代理，我们的流程触发不了 | 等正式版后可以把「进度」镜像过去，作为补充 |
| issue fields（个人仓库可用） | 未核实 | 是（单选） | API / MCP 可写 | 备选；值得在正式版状态出来后一起评估 |
| GitHub Projects 看板 | 只在项目视图里 | 是 | 有内置工作流 | 多一个地方要维护，列表页看不到 |
| 指派人（assignee） | 是 | 否：所有会话共用你的账号 | — | 区分不了谁在做 |
| 认领时的置顶评论 | 要点进去看 | 是 | 可以 | 已有「认领后先回复」规则，不再加 |

### 落地步骤（每步一个任务，先 issue 后任务）

1. **F67**：标签清单、`pnpm issue labels` 同步命令和单测；`--dry-run` 先给你看 43 个开着的 issue 会怎么挂，确认后补齐历史。
2. **F68**：挂进 `task:claim`、`tasks add/release/done/drop`、land 和 `mq:wait`；加 `issue-labels.yml` 兜底工作流；`claude-fix.yml` 写进度和模式；改 `docs/tasks/README.md`。
3. **浮汐仓库**：自动驾驶和本机修复脚本写标签，跳过清单加两项。
4. **以后**：原生 issue 状态正式版后，评估把 `进度/` 镜像到它，用仓库看板代替一部分 `pnpm progress`。

## 详细

### 现状（2026-12-07）

- 仓库 23 个标签；最近 300 个 issue 里 250 个一个标签都没有，有标签的几乎都是浮汐建的群反馈（`from-wechat` + `bug` / `enhancement`）。
- 进度只在任务文件里：`status`（待做 / 进行中 / 待用户确认 / 已完成 / 不做）、`owner`、`host`、`needs`；`pnpm tasks`、`pnpm progress` 看得到，GitHub 上看不到。
- 「谁在做」分散在几处：`claude-fix`（云端）、`fix-mac` / `fix-win` / `fix-local` / `fix-fg`（浮汐交本机脚本）、`autopilot`（自动驾驶生成）、`autopilot-skip`（不让自动驾驶领）、`claude-stuck`（没修成）。它们是触发器或来源，不是进度，修完也不会摘。
- 浮汐自动驾驶按 `GH_SKIP_LABELS`（`from-wechat`、`wontfix`、`invalid`、`duplicate`、`autopilot-skip`、`claude-stuck`、`fixed-in-beta`）跳过 issue，看不到会话已经认领。

### 别人怎么做

- **前缀分组、组内互斥**：常见是 `type:` / `priority:` / `status:` 三组，每个 issue 3–5 个标签（类型、优先级、流程、领域各一）；GitLab 的 scoped labels 原生保证同组只留一个，GitHub 没有，要靠自动化 [label-guides] [gitlab-labels]。
- **Kubernetes**：新 issue 由机器人打 `needs-triage`，成员用 `/triage accepted` 换成 `triage/accepted`；所有标签在 `label_sync/labels.yaml` 里，写明哪个机器人或人负责打 [k8s-triage] [k8s-labels]。本方案的 `进度/待分诊` 和一处维护的标签清单借的就是这两点。
- **用标签给 AI 代理认领**：多个开源仓库让代理开工前先查 `in progress` 标签和已有 PR、再打标签并评论（代理、分支、下一步）；理由是多个 Claude Code / Codex 会话共用一个账号时 assignee 区分不了；标签和 assignee 没有原子的「比较并设置」，两个代理可能同时认领，所以锁另放，标签只做显示；放弃时摘标签退回 ready，issue 关闭时由工作流清掉 [claim-label]。有一个仓库后来废掉了单独的 `agent:in-progress`，改成触发标签在运行期间一直挂着并按阶段换色 [agent-workflows]。
- **GitHub Copilot 代理**：指派后只在 issue 上加 👀 反应、开 draft PR、做完请求审查，没有状态标签约定 [copilot-issue]。2026-07 的「代理自动化控制」是让代理改标签 / 字段前先给人批准，也不显示谁在做 [agent-controls]。
- **GitHub 原生能力**：issue types（分类）、sub-issues（层级）、labels（灵活筛选）、Projects 的 Status 字段（流程）各管一块 [issues-planning]。issue fields 2026-07 正式版，2026-11 起个人账号仓库也能用，最多 25 个字段，有单选 / 多选，REST、GraphQL、webhook、MCP 都能读写 [fields-ga] [fields-personal]。issue 状态和仓库看板 2026-11-23 预览：值固定，关联 draft PR 自动到 In progress、指派代理自动到 In progress，有 API 和 MCP；没写个人仓库能不能用（未核实）[statuses]。
- **标签即代码**：`crazy-max/ghaction-github-labeler`、`EndBug/label-sync`、`micnncim/action-label-syncer` 都是从 `.github/labels.yml` 建、改、删标签 [labeler] [label-syncer]。

## 来源

- [label-guides] [gh-labels-cli best practices](https://shironex.github.io/gh-labels-cli/guide/best-practices.html)；[Creative Commons repo labels](https://opensource.creativecommons.org/contributing-code/repo-labels/)；[github labels（NMSU）](https://www.cs.nmsu.edu/~jcook/posts/github-labels)；[Mozilla GitHub metadata](https://firefox-source-docs.mozilla.org/bug-mgmt/processes/labels.html)
- [gitlab-labels] [GitLab 开发标签](https://docs.gitlab.com/development/labels/)；[GitLab handbook labels](https://handbook.gitlab.com/handbook/marketing/project-management-guidelines/labels/)
- [k8s-triage] [Kubernetes Issue Triage Guidelines](https://kubernetes.dev/docs/guide/issue-triage)；[KEP-1553](https://github.com/kubernetes/enhancements/blob/master/keps/sig-contributor-experience/1553-issue-triage/README.md)
- [k8s-labels] [test-infra label_sync labels](https://www.github.com/cici37/test-infra/blob/master/label_sync/labels.md)（kubernetes/test-infra 的 fork）
- [claim-label] [unwired-dev/product#768](https://github.com/unwired-dev/product/pull/768)；[cadence-ai-samples#63](https://github.com/cadence-workflow/cadence-ai-samples/issues/63)；[cadence-ai-samples#23](https://github.com/cadence-workflow/cadence-ai-samples/issues/23)；[sdk-python-linear#261](https://github.com/elviskahoro/sdk-python-linear/issues/261)；[charlieanna/autocode#573](https://github.com/charlieanna/autocode/pull/573)
- [agent-workflows] [jeffwlawson/agent-workflows#236](https://github.com/jeffwlawson/agent-workflows/issues/236)
- [copilot-issue] [Using Copilot to work on an issue](https://docs.github.com/en/copilot/using-github-copilot/coding-agent/using-copilot-to-work-on-an-issue)
- [agent-controls] [Agent automation controls in GitHub Issues（2026-07-23）](https://github.blog/changelog/2026-07-23-agent-automation-controls-in-github-issues-in-public-preview)
- [issues-planning] [Planning and tracking work](https://docs.github.com/en/enterprise-server@3.21/issues/tracking-your-work-with-issues/learning-about-issues/planning-and-tracking-work-for-your-team-or-project)；[Evolving GitHub Issues and Projects（2025-04-08）](https://github.blog/changelog/2025-04-08-evolving-github-issues-and-projects/)
- [fields-ga] [Issue fields are now generally available（2026-07-02）](https://github.blog/changelog/2026-07-02-issue-fields-are-now-generally-available)
- [fields-personal] [Issue types and fields for personal accounts（2026-11-11）](https://blog.github.com/changelog/2026-11-11-issue-types-and-fields-are-available-for-personal-accounts/)
- [statuses] [Issue statuses and repository boards（2026-11-23）](https://github.blog/changelog/2026-11-23-issue-statuses-and-repository-boards-are-in-public-preview)
- [labeler] [crazy-max/ghaction-github-labeler](https://github.com/crazy-max/ghaction-github-labeler)；[DrBarnabus/label-sync](https://github.com/DrBarnabus/label-sync)
- [label-syncer] [micnncim/action-label-syncer](https://pkg.go.dev/github.com/micnncim/action-label-syncer)
