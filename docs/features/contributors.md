# 贡献者页

设置 → 关于 → 贡献者 展示帮助浮屿成长的每一位伙伴：写代码的人、在 GitHub 提议题的人，以及在微信群里反馈的人。页面代码在 `src/desktop/ui/features/updater/contributors/`，挂在内置插件 `updater` 的设置分区 `about.contributors`（分类 `aboutContributors`）下，经典、三栏、七入口三种设置布局都能进入，设置搜索支持搜「贡献者 / 致谢 / 鸣谢 / contributors / credits」。

## 四种视图与切换

页面右上角提供 4 种视图分段切换（窄窗口自动收为图标并保留提示），焦点位于页面内时也可用键盘左右方向键循环切换，当前选择保存在 `localStorage` 的 `fuyu-about-contributors-view`：

1. **浮屿群岛**：全部代码贡献者、议题反馈者与群友都作为漂浮小岛出现在海面上，起源 `flyl1u` 与主创 `TixXin` 居中相连，其余成员按贡献分档通过确定性防重叠布局铺开；悬停、聚焦或点击小岛可在下方详情卡查看角色、统计与 GitHub 链接（群友无链接）。
2. **片尾字幕**：按角色分段（含独立「微信群伙伴」分组）匀速向上滚动，支持悬停/滚轮暂停、暂停/继续、倍速（`1×` / `1.7×`）、重播与跳至尾声。
3. **潮汐时间线**：从 `2026-07-04` 第一行代码沿潮汐中轴展示项目里程碑与首次参与的贡献者、反馈者与群友。
4. **致谢卡片墙**：顶部统计数字条 + 线性图标贡献类型筛选 + 分级便当格卡片，含独立「微信群伙伴」分组。

开启系统「减少动画」或省电模式时，自动停掉群岛漂浮动画与片尾自动滚动，切换为静态排版。

## 离线数据与头像更新

贡献者数据与小头像随版本静态打包，应用运行时**不发任何网络请求**：

- 数据文件：`src/desktop/ui/features/updater/contributors/data/contributors.json`
- 打包头像：`src/desktop/ui/features/updater/contributors/data/avatars/`（GitHub 头像为 `gh-<login>.png`，群友头像为 `wx-<id>.jpg`；页面通过 `import.meta.glob` 解析，缺失或加载失败时显示按名字确定性着色的首字母圆）
- 人工备注：`scripts/build/contributors-notes.json`（维护角色、中英文贡献说明、里程碑、社区致谢与机器人信息；无人工说明的成员不显示描述行）

**移除与免提及请求**：群友昵称和头像来自浮汐收集的群反馈，没有逐人征得同意（用户定 2026-12-21 先公开展示）。每个视图底部的说明行写着「不想出现在这里？提个 issue 或在群里说一声，我们会移除」。收到移除请求后把该人的 GitHub 登录名、群友 id 或群昵称加进 `scripts/build/contributors-notes.json` 的 `excluded` 数组，删掉 `data/avatars/` 里对应头像，重跑 `pnpm contributors:update` 后提交（之后每天自动更新也不会再把他加回来）；已发布的旧安装包里仍会留着，下一版起不再显示。若对方愿意保留上榜、仅不想在置顶名册 issue 中被自动 `@` 提醒，把 GitHub 登录名加入 `scripts/build/contributors-notes.json` 的 `noMention` 数组即可。

需要刷新数据时，在仓库根目录运行：

```bash
pnpm contributors:update
```

脚本 `scripts/build/contributors.mjs` 会依次执行：

1. 经 `gh api` 拉取 `TixXin/fuyu` 的代码贡献者（排除机器人）与首次提交日期，以及仓库星标、分叉与官方插件数量。
2. 经 `gh api` 拉取全部议题作者（排除 PR、机器人与维护者自身），统计非维护者的社区议题数与首次议题日期（卡片墙顶部「反馈与议题」将非维护者议题数与微信群友反馈条数相加，并在说明中标清两部分各自数量）。
3. 调用 `fuxi-fb contributors --json --avatars-dir <临时目录>` 导入微信群反馈伙伴与头像；命令不存在、执行失败或输出异常时保留上次的 `groupMembers` 与已有头像并打印警告，不会中断脚本。若 GitHub 接口不可用（未登录或限流），整次刷新中止且不改写文件，以非 0 退出码退出。
4. 下载 GitHub 96px 头像并合并 `scripts/build/contributors-notes.json`，写出不含邮箱与微信号的 `contributors.json`。

## 自动更新

贡献者数据采用「本机每日自动刷新并提交 → autoland 合入 → 官网定时同步 / App 随版打包」的链路：

- **本机自动提交**：每天本地时间 `04:30` 运行一次 `node scripts/build/contributors.mjs --commit`，数据或头像有变化时仅提交 `src/desktop/ui/features/updater/contributors/data/` 下的文件（提交标题 `chore(contributors): refresh contributor data`，正文列出新增成员）；无变化则跳过；若工作区中该目录下已有未提交改动则报错退出，不覆盖他人改动。
- **合入与分发**：本地提交由 `pnpm mq:autoland` 随下一批 PR 自动推入 `main`；官网服务器每 10 分钟从 GitHub `main` 同步一次，数据合入后官网自动更新；桌面端 App 随下一个版本重新打包发布。

常用命令：

```bash
pnpm contributors:update --dry-run
pnpm contributors:update --commit
pnpm contributors:schedule --install | --uninstall | --status
```

- `pnpm contributors:update --dry-run`：仅打印新增或移除的成员及统计数字变化，不写任何文件。
- `pnpm contributors:update --commit`：刷新数据并在有变化时自动提交 `src/desktop/ui/features/updater/contributors/data/`。
- `pnpm contributors:schedule --install | --uninstall | --status`：管理每日 `04:30` 定时任务（脚本在 `scripts/build/contributorsSchedule.mjs`）：
  - **macOS**：launchd 用户代理 `~/Library/LaunchAgents/com.tixxin.fuyu.contributors.plist`（标签 `com.tixxin.fuyu.contributors`，`StartCalendarInterval` 为每日 04:30）。
  - **Windows**：计划任务 `FuyuContributors`（`schtasks /SC DAILY /ST 04:30`）。
  - **运行日志**：`~/.fuyu-dispatch/contributors.out.log`。
  - **只在推手那台装**：两台机器都装会各自生成数据、头像和横幅再分别推，后推的那边冲突。
  - **失败后自愈与报警**（D260）：提交碰到别的会话拿着 `index.lock` 时等 5 秒重试，最多 6 次。本任务把写出的文件和内容摘要记在 `~/.fuyu-dispatch/contributors-state.json`；下次开头发现的未提交改动正好是自己上次留下、内容没被动过的，就接着跑并一起提交，别的改动照旧拒绝。连续失败 2 次写 `~/.fuyu-dispatch/contributors-alert.json`，同时记 `selfcheck.log`、发系统通知、叫醒推手（叫不醒时的重试和 Bark 规则见 [land.md](../architecture/workflow/land.md)「脚本自动推」第 7 步），不写 `land-alert.json`、不挡 autoland；跑成功一次就删掉报警文件、清零计数。
  - **`generatedAt`** 用运行机器的本地日期。

## 置顶名册 issue

仓库维护一条带标签 `contributors-showcase` 的长期置顶锁定 issue（维护者与 Actions 仍可评论），以中英双语展示完整贡献者名册，并在 GitHub 贡献者第一次上榜时发欢迎评论 `@` 提醒：

- **群岛横幅 SVG**：`docs/assets/contributors/isles-dark.svg`（深海夜空）与 `docs/assets/contributors/isles-light.svg`（晴天浅海），由 `scripts/build/contributorsBanner.mjs` 随本机 `pnpm contributors:update` 一并生成并提交（头像缩放内嵌为 base64，单张控制在 1 MB 内，正文通过 `<picture>` 按系统深浅主题切换并附内容哈希 `?v=<hash>` 刷新缓存；Actions 不提交代码）。
- **正文结构**：由 `scripts/build/contributorsIssueRender.mjs` 生成，包含深浅横幅、统计数字条、起源与主创三张大卡、代码贡献者网格、GitHub 议题作者网格、微信群伙伴网格（仅昵称、头像与反馈数，不含微信号）、插件仓库（`TixXin/fuyu-plugins` 等）作者、最近 30 天新面孔、折叠里程碑时间线、参与与退出说明，以及页脚隐藏标记 `<!-- fuyu-contributors:v1 {...} -->`。正文内人名全部使用链接而非 `@`，避免日常更新正文时重复打扰。
- **首次 `@` 提醒**：由 `scripts/build/contributorsIssueMentions.mjs` 对比代码贡献者、议题作者与插件仓库作者和隐藏标记中的 `mentioned` 名单，自动排除维护者（`TixXin`）、机器人、`notes.excluded` 与 `notes.noMention` 名单；新人按每条评论最多 10 人分批发出欢迎评论，评论成功后再写回隐藏标记。
- **自动同步工作流**：`.github/workflows/contributors-issue.yml` 在 `main` 上贡献者数据、横幅或相关脚本变更时触发，并每天北京时间 `05:30`（UTC `21:30`）兜底运行一次；支持手动 `workflow_dispatch`（默认 `dry_run: true` 仅预演）；权限仅申请 `contents: read` 与 `issues: write`。

常用命令：

```bash
pnpm contributors:issue --preview <目录>
pnpm contributors:issue --dry-run
pnpm contributors:issue --apply
pnpm contributors:issue --apply --create
```

- `--preview <目录>`：调用 `gh api markdown` 以 GFM 渲染正文并替换横幅与群友头像为本地副本，生成带深浅主题切换的本地 `index.html` 供目检。
- `--dry-run`：仅只读查询现有置顶 issue，打印计划更新的正文板块、排除统计与待 `@` 分批清单，不修改 GitHub。
- `--apply`：查找 `contributors-showcase` issue，分批发送首次欢迎评论并更新正文；issue 还不存在时什么都不做（不新建、不 @ 任何人），工作流跑的就是这一条。
- `--apply --create`：首次发布时在本机手动执行，issue 不存在就新建、置顶并锁定，再发第一批欢迎评论。首次发布会 @ 现有的全部 GitHub 贡献者，执行前先用 `--preview` 和 `--dry-run` 给维护者确认（用户定 2026-12-21：首发 @ 要先确认）。


