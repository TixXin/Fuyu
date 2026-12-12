# 推 PR 复盘（2026-12-09 ~ 12-10）

只读复盘，Mac 推手会话写。数据来源：`docs/architecture/workflow/land-log.md`、`gh pr list --search head:land/`（#1821–#1890）、`gh run list --workflow ci.yml --created >=2026-12-09`（100 次：成功 63、失败 14、取消 23）及失败 job 日志、`~/.fuyu-dispatch/`（`selfcheck.log`、`autoland.out.log`、`autoland-logs/`）、本会话推 #1886 / #1889 / #1890 的过程。没改代码，没清日志。

## 一、批次与耗时账本

「总耗时」从开 PR（或开始验证）算到合入；12-10 之前的批次 land-log 没记等待时长，写「—」。

| PR | 提交数 | 最早提交等待 | 验证轮数 | 总耗时 | 卡住主因 |
|---|---:|---|---:|---:|---|
| #1821–#1853（12-09 白天 12 个） | 1–13 | — | 0–1 | 0–9 分 | 无，小批直推 |
| #1857 | 3 | — | — | 关闭 | 3 次自动合并被关、强推 1 次，最后被后续 PR 取代 |
| #1860（发版 beta.3） | 16 | — | — | 41 分 | 回归页 `music-lyrics`、`tray-menu`、`mail-reader` 挂（try 分支先挂过一次同样的页） |
| #1864 | 11 | — | 多轮 | **108 分** | 强推 5 次；CI 先后挂 clippy（`island()` 死代码）、AI 指令文档引用断言、`builtins-off` 超时 |
| #1871 | 19 | — | 多轮 | **78 分** | 强推 4 次；TS 类型错（`IslandHeader.tsx`）、clippy `question_mark`、7 页深色快照没更新、`plugin-page` 用量条、官方插件市场检查 |
| #1879 | 9 | — | 1 | 33 分 | 官方插件图标颜色断言没跟上 |
| #1881 | 32 | 3 时 40 分 | 3 | **65 分** | 含目录搬家；断言没跟上 + Vite 缓存差异 + 远程 land-check 卡死 + 整合检查崩 |
| #1886 | 24 | 48 分 | 3 | 33 分 | 8fcd7e158 混进别的会话的懒加载；新检查扫到旧代码 |
| #1887（发版 beta.4） | 2 | — | — | 30 分 | Mac runner 排不到 3 次 |
| #1889 | 13 | 2 时 31 分 | 2 | 47 分 | runner 上 pwsh 崩，job 跑满 30 分钟；`--only ci` 不重跑 |
| #1890 | 6 | 5 分 | 1 | 12 分 | 一页偶发 |

**结论**

- 12-09 白天 1–13 个提交的小批，基本 10 分钟内合入。11 个以上、又夹着大改动的批次（#1864、#1871、#1881）每次 65–108 分钟，都要强推 4–5 次或验 3 轮。
- 慢的主要原因不是提交数，而是**一批里混着几类改动**。#1881 把目录搬家（Vite 配置挪位置）和 30 个功能提交放在一起：回归页 0 checks，先被当成偶发重跑一轮，再一页页排查，才找到是搬家引起的依赖扫描问题。#1871 的 TS、clippy、快照三种错叠在一个 PR 里，修一个强推一次，每次都要重跑整套 CI。
- 等得久的两批（3 时 40 分、2 时 31 分）是凌晨没人推、发版冻结造成的，不是阈值造成的。
- **现在 autoland 的阈值（60 分或 10 个提交，每 30 分钟一轮）**：每 30 分钟才判断一次，所以从第一个提交到开推最长约 90 分钟，这期间别的会话还在往上加提交，13 个那批就是这样攒出来的。建议改成 **45 分或 8 个提交、每 15 分钟一轮**（dry-run 只读本地 git，开销很小）。更关键的是加上「大改动单独推」（见第四节 P1-3）：单靠调阈值，挡不住一个搬家提交拖慢一整批。

## 二、故障根因分类与高频卡点

损失按「多出来的验证轮次或 CI 轮次 × 单轮用时」粗估。

### A. 工作区与提交纪律（损失最大，约 3 小时）

| 现象 | PR / 提交 | 损失 |
|---|---|---|
| 干活会话顺带提交了别的会话的懒加载改动，测试修正没一起带 | #1886 / 8fcd7e158（修正在 1e1820d35） | 1 轮验证 + 1 轮 CI，约 15 分 |
| 新加的「提示收进信息图标」检查没在全部页面上跑过，CI 扫到关于页旧代码 | #1886 / 8fcd7e158，推手补 267042ec0 | 1 轮，约 10 分 |
| 断言没跟上：权限枚举、`ci.yml` 的 job 列表 | #1881，推手补 f554b9f3e | 1 轮，约 20 分 |
| **TS 类型错误进了 main**（`test:changed` 不跑 tsc） | #1871（`IslandHeader.tsx` TS2345 / TS18046） | 1–2 次强推，约 20 分 |
| **clippy 错误进了 main**（`test:changed` 只跑 `cargo test`，不跑 clippy） | #1864（死代码 `island()`，2 次）、#1871（`question_mark`）、try 分支 3 次（`while_let_loop`、`cloned_ref_to_slice_refs`） | 每次约 15 分，共约 1 小时 |
| 深色快照没随样式改动更新（7 页） | #1871 | 1 轮，约 15 分 |
| 官方插件的图标颜色、市场检查断言没跟上 | #1871、#1879 | 2 轮，约 30 分 |

### B. 本地 / winrel 和 CI 的环境差异（约 1 小时）

| 现象 | PR / 提交 | 状态 |
|---|---|---|
| Vite 配置挪位置后，依赖扫描漏了回归页入口；winrel 有旧的 `node_modules/.vite` 缓存所以一直过，CI 全新检出时页面中途重载（0 checks 或超时） | #1881 | 已修：078c988c4（`optimizeDeps.entries`）、f27ffd319（verify 的回归页改为冷缓存跑） |
| winrel runner 上的 `origin/main` 停在 11-26，`tasks landing` 要比较 1781 个提交，卡了 10 分钟以上 | #1881 | 已修：07825977b |
| 关于页二维码说明在 winrel 上过、在 CI 上挂（依赖二维码图片有没有加载出来） | #1886 | 已绕过：267042ec0 |

### C. CI / runner / 测试稳定性（约 1 小时 20 分）

| 现象 | PR / run | 状态 |
|---|---|---|
| runner 上 pwsh 一启动就崩，heavy 锁的 3 条测试没有超时，job 跑满 30 分钟 | #1889 / run 48614894906 | 已修：9589bffcb（探测限时 20 秒） |
| 回归页浏览器 60 秒没起来 | #1886 / run 48581750805 | 没修，偶发 |
| `agent-sessions-interact.html`「菜单里 ↓ 选下一项」：`tests/regression/agent/agent-sessions-interact.tsx:107` 按键后**同步断言**焦点，没用 `until()` | #1890 / run 48625570992 | 待修（P0-2） |
| 本地 `cargo test` 里 grok 测试共用全局缓存 | #1881 | 已修：01f30f6be |
| winrel 上插件宿主 stdin 关闭测试超时（5 秒 / 35 秒） | #1886 的 verify | 没修，复跑过了 |
| 发版时 Mac runner 排不到 | #1887 | 已知问题（见 `ci-flakes.md`），没修 |

### D. 推手工具链与脚本（约 1 小时）

| 现象 | PR | 状态 |
|---|---|---|
| 推前整合检查在 `node_modules` 下加载 `.ts` 崩溃，只能 `--skip-postmerge` | #1881 | 已修：5bb6835e4 |
| 远程 verify 卡 600 秒没输出被中止，整轮白跑 | #1881 | 已修：07825977b（同步 `origin/main`，无输出中止后自动重试一次） |
| `--only verify ci` 空格分隔报错 | #1881 | 已修：f71823877 |
| `mq:verify --only ci` 碰到已取消的 run 只复用、不重跑 | #1889 | 已修：2ae66d053 |
| 手动 `gh run rerun` 之后 land 不认，要再跑一次 `--only ci` 才记下绿勾 | #1889 | 没修，小问题 |
| autoland 在发版期间可能抢推 | #1887 前后 | 已修：59a0147a5 |
| **一个受保护提交卡住整批**：13 个提交只有 1 个改了 `scripts/gate/rules.mjs`，整批都要等人审 | #1889 | 待修（P1-1） |

## 三、`mq:autoland` 和人工推手怎么配合

autoland 12-10 07:25 上线，到写这份报告为止只开过 1 批（3101f31e9 / #1889），另外 3 轮判断「还没到门槛」或因发版暂停。样本少，以下是这几次的观察。

**确实需要推手的**

- 审受保护路径的 diff（#1889、#1890 都碰了 `scripts/mq|heavy|release|gate`）。这是用户定的，应该保留。
- 真正的代码错误：定位是哪个提交、通知作者，必要时 `--upto` 截断。#1886 的混入提交属于这类。

**本该自动处理的（多数已修）**

- CI 被取消或 runner 崩溃：2ae66d053 已经会自动 rerun 一次，#1889 这种情况以后不会再报警。
- 已知偶发页挂一次：`scripts/mq/flaky.mjs` 已经能根据最近的 main / land 运行判断「偶发」，但 verify 的 ci 步骤还没用上它。建议偶发页挂了自动 rerun 一次，再挂才报警（P1-2）。
- 受保护提交卡住整批：应该自动 `--upto` 到第一个受保护提交之前，把前面干净的提交先推上去，只为受保护的那一段报警审核（P1-1）。#1889 本可以先合 12 个手机端提交。
- PR 卡住超过半小时：skill 规定要 `--upto` 截断，autoland 现在是直接报警停下。等挂点能定位到具体提交时（verify 有 `suggestBisect`），可以半自动：报警里直接附上「建议 `--upto <挂点前一个提交>`」，推手确认即可。

**协作上的小问题**

- autoland 把故障行写进 land-log 但不提交，推手要手动改成最终那一行。可以接受，在 skill 里写清楚。
- 推手手动推的时候 autoland 也在跑：靠 land 锁互斥，这次没撞上，但 autoland 日志里会出现「6 个提交、没到门槛」这种和推手实际进度对不上的记录。不用改。

## 四、整改清单

### 已修 / 已派

| 项 | 提交 |
|---|---|
| 推前整合检查挪出 `node_modules` | 5bb6835e4 |
| grok 测试独立缓存 | 01f30f6be |
| verify 的回归页用冷 Vite 缓存；Vite 依赖扫描入口 | f27ffd319、078c988c4 |
| `test:changed` 跟随工作区包导入和测试读取的目录 | 1d02a6030 |
| heavy 同步 winrel 的 `origin/main`，无输出中止后重试 | 07825977b |
| `--only` 空格分隔；取消的 CI 自动 rerun | f71823877、2ae66d053 |
| pwsh 测试探测限时 | 9589bffcb |
| 发版期间 autoland 不推；`pnpm release` 参数白名单 | 59a0147a5、fa57972ad |

### 待建任务（等你确认再派）

**P0 立刻止血**

1. **`test:changed` 补上 tsc 和 clippy**：改 `scripts/test-changed.mjs` 的 `runPlan`。
   - 改了 `.ts` / `.tsx` 时跑对应项目的 `tsc --noEmit`，桌面端和 `tests/tsconfig.json` 都要跑。
   - 改了 Rust 时，在 `cargo test` 之外经 heavy 跑 `cargo clippy --lib --tests -- -D warnings`。
   - 顺带跑 `check-file-size`（记忆里也提到 test:changed 不查行数）。
   - 预期：#1864、#1871 和 try 分支那 5 次 TS / clippy 挂，在提交前就能拦下。
2. **修 `agent-sessions-interact` 偶发**：`tests/regression/agent/agent-sessions-interact.tsx:107` 改成 `check(await until(() => document.activeElement === menuItem("在文件夹中显示")), …)`，同文件里其他按键后同步断言焦点的地方一起查（第 255 行附近）。预期：#1890 那次偶发不再出现。

**P1 本周补齐**

1. **autoland 遇到受保护路径时分段推**：改 `scripts/mq/autolandPlan.mjs`（`batchKind`）和 `autoland.mjs`。找出第一个碰受保护路径的提交，把它之前的部分按常规 `--upto` 先推，只为后面那段报 review。预期：#1889 那 12 个手机端提交不用陪着等审核。
2. **已知偶发页自动重跑一次**：改 `scripts/mq/verifyCi.mjs`，失败的回归页如果 `flaky.mjs` 判定为偶发，就 `rerun --failed` 一次，再挂才算失败。预期：#1890 这类不再需要人工。
3. **大改动单独成批**：autoland 和 `mq:pending` 认出以下提交，提示或自动把它单独 `--upto` 先推。
   - 搬目录：`git diff -M` 的重命名超过 20 个文件。
   - 改构建配置：`vite.config.*`、`tsconfig*.json`、`package.json` 的 scripts、`pnpm-lock.yaml`、`.github/workflows/`。

   涉及 `scripts/mq/autolandPlan.mjs`、`scripts/mq/pending` 的输出。预期：#1881 那种「搬家加 30 个功能提交」不会再出现。
4. **提交时拦截混入别人的改动**：`scripts/mq/checkCommit.mjs`（pre-commit）对照 `pnpm tasks dirty` 和认领的 `--scope`，提交里的文件不在自己范围、又在别人认领范围里时警告并要求 `--allow-foreign`。预期：8fcd7e158 那种混入在提交时就被发现。
5. **新检查上线前先在全部页面跑一遍**：写进 `fuyu-testing` skill。新加一类全局检查（比如 flat-hint）时，要在全部回归页跑过，不能只靠 `test:changed` 选中的那几页。预期：避免 267042ec0 这种推手临时补丁。
6. **样式改动映射到快照页**：查 #1871 那 7 页深色快照为什么没被 `test:changed` 选中（CSS 改动的 import 关系没覆盖到快照页），在 `scripts/test-changed.mjs` 里补 CSS → 页面的映射。
7. **调整 autoland 阈值**：`scripts/mq/autolandPlan.mjs` 的默认值改为 45 分或 8 个提交，`autolandSchedule.mjs` 改成每 15 分钟一轮。

**P2 持续治理**

1. `tests/scripts/mq/heavy-remote-lock.test.mjs` 依赖 CI 上真实的 pwsh，改成用假进程，Windows 上另外保留一条冒烟测试。
2. 手动 `gh run rerun` 之后，`mq:land` 应该能直接认出同一个 run 的新结果，不用再跑一次 `--only ci`（`scripts/mq/verifyCi.mjs`）。
3. 发版的 Mac runner 排不到：`pnpm release` 碰到 `not acquired by Runner` 时自动重排，最多 3 次。
4. 每周看一次 land-log 和 `ci-flakes.md`，同一页一周内偶发两次以上就建任务。

### 给总管和干活会话的拆批规则（建议写进 `land.md` 和 `fuyu-land` skill）

- 搬目录、改构建配置、改 CI workflow 的提交**单独成批先推**，合入后再推功能提交。
- 改设置页公共组件（`components/settings/`、`windows/settings/`）这类热点文件的会话，提交前先看 `git status`，只 `git add` 自己的文件；同一文件里有别人的改动时用 `pnpm mq:commit-part`。
- 新加全局检查或断言的提交，同一个提交里要修好检查扫出来的旧代码，不能留给推手。
- 改受保护路径的提交尽量单独成批，或放在批次末尾，方便 autoland 先推前面的部分。
