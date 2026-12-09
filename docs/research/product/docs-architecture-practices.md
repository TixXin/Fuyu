# 文档架构与仓库卫生实践

> 日期：2026-12-08。问题：大型长期、多人加 AI agent 协作的仓库，文档架构和仓库体积怎么管（含 linguist 占比、快照存储、预览页）。范围：WebSearch 标准模式加少量 WebFetch，来源多为博客和二手资料，已逐条标注；「未验证」处需上游确认。相关体检：[docs-cleanup-audit-2026-12](../../investigations/meta/docs-cleanup-audit-2026-12.md)

调研方式：WebSearch(standard) + 少量 WebFetch。多数来源是博客/镜像，已标注；"未验证"处需上游确认。

## A) 文档分类、ADR、docs-as-code

- Diátaxis 四象限（教程/操作指南/参考/解释）：官方称已被数百个项目采用，Canonical、Cloudflare、Gatsby 等重组过文档。https://diataxis.fr/ ；https://canonical.com/blog/diataxis-a-new-foundation-for-canonical-documentation
- 作者强调四类不必是四个顶层目录，可在任意层级混合；CPython 采用进展缓慢（社区帖）。https://discuss.python.org/t/current-use-of-diataxis-framework-in-building-python-documentation/92478
- ADR：Fowler 建议决策记录放在对应代码仓库内（常见 doc/adr）。https://www.martinfowler.com/bliki/ArchitectureDecisionRecord.html
- MADR（Markdown 决策记录模板，4.0 于 2024-09，有简/详两版，自身放 docs/decisions）。https://adr.github.io ；https://github.com/adr/madr
- arc42 是整套架构文档模板，C4 是分层图模型，ADR 只记单个决策、不是完整方法；比较文章建议 C4(图) + ADR(决策史)，arc42 太重时可只取其第 9 节思路。https://dev.to/adityasatrio/comparing-software-architecture-documentation-models-and-when-to-use-them-495n （博客，二手）
- 链接检查：lychee 在 PR 上查改动文档，外链放定时任务；OpenTelemetry 把外链结果缓存提交入库减少重跑。https://opentelemetry.io/site/build/link-checking/ ；https://www.mintlify.com/library/documentation-linting
- 过期检测：front matter 放 last_reviewed/last_verified + owner，CI 脚本标出超龄页并开 stale-docs issue；没有通用 schema，需自定。https://microsoft.github.io/hve-core/docs/contributing/documentation-maintenance ；https://technology.blog.gov.uk/2020/09/25/keeping-tech-docs-up-to-date-with-daniel-the-manual-spaniel/

## B) 文档生命周期

- Kubernetes KEP 状态：provisional / implementable / implemented / deferred / rejected / withdrawn / replaced，放在 metadata 的 status 字段，撤回后仍留库作历史。https://kubernetes.dev/resources/keps/ ；https://git.k8s.io/sig-release/releases/release_phases.md
- Python PEP：Draft → Accepted → Final（实现完成才 Final），另有 Deferred/Rejected/Superseded/Withdrawn，目录不动、靠状态字段与 PEP 0 索引区分。https://peps.python.org/pep-0001/ ；https://peps.python.org/pep-0000/
- Rust RFC：合入即 active，合入时必须开 tracking issue 并写回链接，实现进度在 issue 而非文档；文件留在 text/。https://forge.rust-lang.org/lang/rfc-merge-procedure.html ；https://rust-lang.github.io/rfcs/
- React RFC：本次搜索未取到，未验证（它和 Rust 类似，提案在独立 rfcs 仓库，不放主仓库）。
- 共性要点：(1) 提案/计划文档要有 status 字段并由索引页生成；(2) 提案放独立目录或独立仓库，主仓库只留"现行说明"；(3) 进度跟踪放 issue/tracking issue，不靠文档里的勾选框；(4) 完成的计划要么标 implemented/Final 并只保留"为什么"，要么删除（git 历史可查）。
- 任务/issue 文件是否入库：上述项目都把进度放 issue 跟踪器，仓库只存设计文本。提示：这条是由各项目做法归纳，没有专门文献。

## C) AGENTS.md / CLAUDE.md

- 官方站 agents.md：开放格式，无 schema、无校验。https://agents.md/ ；https://github.com/agentsmd/agents.md
- 离被编辑文件最近的 AGENTS.md 优先，子目录只在约定确有不同时才加，不要重复根文件。https://dev.to/mcsee/ai-coding-tip-014-use-nested-agentsmd-files-3iec ；https://raw.githubusercontent.com/Taiizor/agents-md-cookbook/790e0ba0d9c7fc9b96992bd68f08e9bfcb4c217e/docs/best-practices.md
- 体量：二手资料称 Anthropic 建议 CLAUDE.md 单文件 <200 行（未找到官方原文）；社区主张根文件 50-150 行；@import 的文件同样占上下文，不省预算。https://dev.to/davekurian/your-claudemd-is-too-long-the-200-line-ceiling-that-actually-works-1fb0
- 不写文件游览/目录清单，只写任务相关指针，细节放单独文档按需读。https://sergiusavva.github.io/ai-context-docs-lifecycle/guides/agents-md-best-practices
- 一项研究（单一数据点）称自动生成的 AGENTS.md 反而降低成功率约 3%、增加成本 20%+；人写的仅小幅提升。https://aaif.io/blog/writing-an-effective-agents-md 及同组搜索结果（未核原文）
- 常见做法：AGENTS.md 为唯一真源，CLAUDE.md 引用它。

## D) 语言统计与体积卫生

- Linguist 覆盖（官方 overrides.md）：generated 不计入统计且 diff 默认折叠；documentation、vendored 不计入统计；detectable 强制把 data/prose 类型计入统计。https://github.com/github-linguist/linguist/blob/main/docs/overrides.md
- 坑：vendored 先于 generated 判定，被算作 vendored 的文件不会再当 generated，需要显式 unvendor。https://github.com/github-linguist/linguist/discussions/5308 （搜索摘要，未逐条核对）
- 因此把快照/预览 HTML 排出 Languages：`tests/regression/**/*.html linguist-generated` 或 `linguist-documentation`（二选一，generated 还能折叠 diff）；也可 `linguist-language=...` 重分类。
- Vitest 快照：默认 `__snapshots__/*.snap`（转义引号、无高亮）；`toMatchFileSnapshot` 可存任意扩展名文件，更适合大块 HTML；CI 里不写快照，缺失/过期快照直接失败；快照应随代码提交并评审，过期条目要清理。https://vitest.dev/guide/snapshot
- 存储取舍（均为博客/厂商，数据为轶事）：普通 blob 在规模上最差（一例 18GB 仓库中 17.6GB 是截图）；LFS 可显著减小克隆体积但 CI 多一次网络拉取易抖；CI artifact 适合失败报告而非基线；只存 hash 能省空间但无 diff 可审、可能漏检。https://dev.to/omachala/your-screenshot-automation-is-bloating-your-git-repo-3lgc ；https://hackernoon.com/the-18gb-to-19kb-problem-why-i-stopped-storing-golden-images-for-visual-testing ；https://wellarchitected.github.com/library/architecture/recommendations/scaling-git-repositories/when-to-use-git-lfs
- 设计预览/HTML mockup：常见做法是 PR 预览部署（gh-pages 子目录 + PR 评论链接，如 rossjrw/pr-preview-action，或 Netlify/Cloudflare Pages 的 Deploy Preview），而非提交进主分支；注意主站部署可能清掉预览目录，需 clean-exclude。https://github.com/rossjrw/pr-preview-action ；https://netlify.com/products/deploy-previews 。Storybook/Chromatic、独立 design 仓库本次未检索到资料，未验证。
- 大二进制：GitHub 拒绝 >100 MiB 文件，须用 LFS；分发大文件推荐 Release assets，不限总大小，单文件受 LFS 上限；可用 git-sizer 分析仓库健康；外部依赖用包管理器。https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-large-files-on-github

## 取舍建议（Tauri+React，~1800 md、~240 回归 HTML 快照），按收益排序

1. `.gitattributes` 给快照与预览页加 `linguist-generated=true`（同时折叠 diff）；预览目录再加 `linguist-documentation`，先在 vendored 判定里确认无冲突。收益最大、零风险。
2. 回归快照改用带明确扩展名的文件快照（如 `.snap.html`）集中放一个目录，CI 中缺失/过期快照直接失败，并加"孤儿快照清理"检查。
3. 每个 md 加 front matter：`status`(draft/active/done/archived)、`owner`、`last_reviewed`；由脚本生成总索引页，目录结构本身不再手写清单。
4. 计划/方案类文档完成后：要么标 done 并压成"为什么"摘要，要么直接删（git 历史可查）；设固定期限（如 90 天未更新的 draft 由 CI 开 stale 提醒或自动归档）。
5. 进度跟踪放 issue/tracking issue（Rust、K8s 做法），仓库里只留设计文本；任务清单文件若保留，须 done 即归档并保证链接检查不断链。
6. CI 门禁：lychee 内部链接每 PR 跑，外链定时跑；断链、缺 front matter、超龄 active 文档为失败或告警。
7. 引入轻量 ADR（MADR 简版，docs/decisions/，一决策一文件，只增不改、被取代标 superseded）；C4 只画一张上下文/容器图，不上完整 arc42。
8. Diátaxis 只作为目录内的"类型标签"（front matter 的 type 字段），不强制重排目录。
9. 设计预览/mockup 不入主仓库：改走 PR 预览部署（gh-pages 子目录或 Cloudflare/Netlify），PR 评论放链接；现有预览页迁出并从历史外不必重写。
10. 根 AGENTS.md 控制在 ~150 行内，只留规则与指针；目录清单改指向脚本生成的索引；子目录文件只写与根不同的约定；CLAUDE.md 引用 AGENTS.md。
11. 视频/音频/动图用 Release asset 或 LFS，仓库内只留链接；用 git-sizer 定期量一次仓库健康。
12. 若快照总量继续增长：基线留 git（保证可审 diff），失败差异报告只作 CI artifact 上传；不要只存 hash（无法评审）。

注：本调研未触及 React RFC、Storybook/Chromatic、arc42 一手资料，相关结论已标"未验证"。
