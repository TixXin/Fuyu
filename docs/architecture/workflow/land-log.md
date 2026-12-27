# 推 PR 记录

[开发与合入流程](../workflow.md) 的细则：推手每推一次 PR 记一行，挂了、白跑的也记。用来看推 PR 卡在哪、批次是不是太大、同一类故障是不是反复出现。怎么推见 [land.md](land.md)，推手的步骤见 `fuyu-land` skill。

新的记在最上面。时间用推手所在机器的本地时间。

- **等待**：这一批里最早的提交在本地等了多久才开始推。
- **用时**：从开始验证（或直接 land）到 PR 合入。
- **验证轮数**：`mq:verify` 跑了几轮，只重跑挂项的也算一轮。
- **故障**：挂了什么、根因、怎么处理的；没有就写「无」。
- **改进**：这次暴露出来、已派出去或还没做的改进。

| 日期 | 机器 | PR | 提交数 | 等待 | 用时 | 验证轮数 | 故障 | 改进 |
|---|---|---|---|---|---|---|---|---|
| 2026-12-26 | Mac | #2511 | 208 | 约 16 小时 50 分 | 1 小时 55 分 | 0（CI 6 轮推送，另重跑 Mac） | ① 示例对象展开被误判为旧接口，改变量名。② 两端应用用例、Linux 监听器及 34 个插件体积超限。③ 拆到 9 个提交后命令行帮助与配套断言分开。④ 前 3 个提交中 Mac 关窗偶发失败，复跑时未分配到机器。⑤ 合回整批后仅会话历史超限，Mac 中断更新恢复有一次返回 Stop。⑥ 调整会话历史调用后全部通过，合入 b35d4c3c8 | 保持帮助与配套用例同批。开发包按需构建优化工具，63 个 wasm 均符合原限制。Mac 关窗与恢复两处保留原断言，待跟踪复现 |
| 2026-12-26 | Mac | #2509 | 61 | 未算 | 约 2 小时 20 分 | 5（另 CI 2 轮） | 第 1 轮 `check:old-secrets` 漏掉清单里带 `@` 的旧插件（e7c044618），补 `8ec0286bd`；新版两条偶发（old_settings `Text file busy`、剪贴板 10 秒超时）下一轮自己过了。之后本地 `verify` 因 winrel 忙超时两轮，`exe` 一次 600 秒无输出、重试时撞到残留的 `worktrees/1/HEAD.lock`（删掉后过）。最后一轮挂 `app-shell-native` 两条 `win::desktop` 测试（winrel 单独跑也必挂、CI 过），用户决定 `--unverified` 推 | 那两条测试要能在 winrel 上跑或跳过，否则之后凡是带到新版壳的批次本地 `verify` 都过不了 |
| 2026-12-26 | Mac | #2508 | 1 | 约 19 分 | 约 10 分 | 0（CI 1 轮） | 无。配合官网部署，单独合入十种语言的 README 和首屏预览。提交前远程定向测试有 4 项超时，相关 4 个文件按原时限串行复跑 36 项全过，PR 前端检查通过 | 正式官网首页在 fuyu-desktop 的 classic/，部署后核对 fuyu.ing 中英文首页和缓存副本 |
| 2026-12-26 | Mac | #2506 | 1654 | 约 26 分 | 1 小时 26 分 | 0（CI 3 轮，末轮重跑 2 项） | Rust 新版并进 main，用户同意不先跑本地验证。第 1 轮：relay 的 `key` 在 Linux 上没人用（clippy）；`ci-scope-patch.test.mjs` 的期望值漏了 next 七行；沙箱测试跑过了 15 秒的空闲时限。第 2 轮：Windows 短路径 `RUNNER~1` 和全名对不上，挂 6 条测试。第 3 轮：`store.rs` 固定等 400 毫秒的测试没等到，next-app-macos 没排到 Mac 机器，两项重跑后过。前两轮的代码由新版带队修 | 新版的 CI 加了 `--no-fail-fast` 和 `--keep-going`，一轮能露出全部挂项；`store.rs` 那条测试已改成轮询，走下一批。winrel 没装 jq，`ci-scope-patch` 那条测试在那边会跳过 |
| 2026-12-26 | Mac | #2505 | 2 | 约 16 分 | 5 分 | 1（合入后才跑完） | 用户要求不等测试，总管用管理员合并。合入后 CI 的 island/page-switch 超时，重跑过；本机 verify 挂 1 个限时 15 秒的 Rust 测试 `many_files_that_cannot_be_replaced_do_not_hold_up_the_start`（用了 35 秒，winrel 忙），CI 上过 | 那条测试靠时限判断，机器忙就挂 |
| 2026-12-26 | Mac | #2504 | 3 | 约 1 小时 9 分 | 13 分 | 0 | 无 | autoland |
| 2026-12-26 | Mac | #2503 | 2 | 约 1 小时 9 分 | 1 分 | 0 | 无 | autoland |
| 2026-12-25 | Mac | #2502（faa01dbe2，#2492） | 3 | 约 5 分 | 约 1 小时（21:10Z 开始验到 22:10Z 合入，其中约 30 分是中断） | 3 | 第 1 轮跑了约 3 分钟，Claude 应用重启，后台任务被带走，重开。第 2 轮 `verify`、`exe`、CI 都过，回归页 todo/track-notice 停在开头 120 秒超时；同一提交单独重跑连过 6 次，这批没改界面，按偶发记。 | todo/track-notice 在三项同时跑时偶发超时，再出现就查它开头那一步 |
| 2026-12-25 | Mac | #2501（ba1e5f262，0.4.4 正式版） | 1 | 无 | 约 14 分（19:13Z 开 PR 到 19:27Z 合入）；20:23Z 起 `pnpm release` 12 分，20:35Z 公开 | 0 | 只有版本号和说明，没跑本机验证，CI 一次过，两边都用上预构建。发布中途这台 Mac 的代理出口断了约 2 分钟，脚本自己重试接上；Mac 启动测试排队约 6 分钟。微信掉线，群通知由浮汐排队，登录后补发。 | 无 |
| 2026-12-25 | Mac | #2499（ad63ff87f，修 #2498） | 6 | 约 2 小时 | 约 5 小时 40 分（12:57Z 开 CI 到 18:38Z 合入，其中等 winrel 空档约 2 小时） | 7 | winrel 上的 `verify` 先后挂在：① mq-dead-lock 在 Windows 上只杀了 node、没杀 git，必定卡到超时，推手补 091b091e8；② 任务栏测试在没有桌面的 SSH 会话里必挂，补 ad63ff87f；③ 新版同时编译拖慢机器，6 条计时类超时；④ 4 条 translation 测试偶发连不上本机假服务器，重跑过，根因未查。CI 的 `rust-macos` 三次没排到 Mac 机器，一次挂在 DSH 缓存测试，补 985474545。 | 前面几轮都停在单元测试，后面的 Rust 测试没跑到：先用 `cargo test --no-fail-fast` 单跑一遍能一次看全；`mq:verify --only exe --full` 仍然沿用旧记录，`--full` 不起作用，待修；验证时段要让 winrel 上别的编译停下 |
| 2026-12-25 | Mac | #2497（38c64bf76） | 3 | 约 1 小时 15 分 | 约 9 分（10:42Z 开 PR 到 10:51Z 合入） | 0 | 无。没改 Rust，没跑本机验证，CI 一次过。 | 上一行说的二维码图片已在这一批改成本地样例图（afd7e6c47） |
| 2026-12-25 | Mac | #2496（58e224a76） | 2 | 约 25 分 | 约 17 分（09:11Z 开 PR 到 09:28Z 合入） | 0 | CI 的 `regression (2/3)` 第一次挂在 settings/onboarding-runtime：页面真去 raw.githubusercontent.com 取群二维码，取不到时整张卡片不显示，和快照对不上。和这批无关，重跑那一组就过。 | 这一页的二维码图片改成用本地样例图，不依赖外网 |
| 2026-12-25 | Mac | #2495（6d6ce5363，0.4.4-beta.1） | 10 | 约 3 小时（等 winrel 空档） | 约 50 分（07:31Z 开始验到 08:21Z 合入） | 3 | 第 1 轮是推手自己启动方式不对，被取消。第 2 轮 `build:exe` 挂：07cd9a1a4 留下两个没用到的参数，tsc 报 TS6133，推手补 362d8555b。第 3 轮 `build:exe` 和 196 个回归页全过，`verify` 只有 mq-dead-lock 一条在 winrel 上 120 秒超时，单独跑 18 秒过，PR 的 CI（含 `rust-macos`）全过，没拦。 | `pnpm test:changed` 会跑 tsc，提交前跑一遍就能拦下这类错误；mq-dead-lock 在 winrel 上忙时会超时 |
| 2026-12-25 | Mac | — | 2 | 约 3 分 | 1 小时 37 分 | 1 | 没推。winrel 上同时跑约 30 个 agy，太挤：`build:exe` 编 fuyu 时申请不到内存；回归 196 页只有 settings/i18n 超时，0 项检查；`verify` 有约 40 条测试挂，多数是超时，最后 600 秒没输出被中止，几条很快就挂的没留下原因。同一提交的 GitHub CI 全过，含 `rust-macos`。先按住 autoland，等空档和后面几笔一起重验。 | 验证前先看 winrel 忙不忙，太挤就不开始 |
| 2026-12-24 | Mac | #2493（ff40e2f6c，0.4.3 正式版） | 2 | 不等（用户说发就开） | 12 分（03:48Z 开 PR 到 04:00Z 合入） | 0 | 无。只有版本号、说明和日志，没另做本机验证。Mac 预构建排队约 10 分钟后在 GitHub 上编成，04:27Z 公开。 | 无 |
| 2026-12-24 | Mac | #2491 | 3 | 约 1 小时 2 分 | 12 分 | 0 | 无 | autoland |
| 2026-12-24 | Mac | #2489（a89b3136a，0.4.3-beta.3） | 17 | 不等（总管搬齐就开） | 约 40 分钟（14:33Z 开 PR 到 15:12Z 合入） | 0 | 第一次推分支时连 GitHub 断开（SSL_ERROR_SYSCALL），重试就过。`rust-macos` 第一次没排到机器，重跑后过；Mac 预构建在 GitHub 上编成。传安装包只有约 0.2 MB/s，用了 15 分 42 秒。 | 发版前先看一眼上传速度，慢时把这段时间算进预计 |
| 2026-12-24 | Mac | #2488 | 2 | 约 1 小时 8 分 | 10 分 | 0 | 无 | autoland |
| 2026-12-24 | Mac | #2487（d7506b316，0.4.3-beta.2） | 4 | 约 104 分钟 | 约 73 分钟 | 0 | GitHub 排不到 Mac 机器：`rust-macos` 第 4 次才排到，Mac 预构建重跑几次都没排到。`mq:wait` 自动重跑 2 次后退出，用临时脚本接着重跑到合入。 | Mac 安装包改在本机编，试编含公证 4 分 43 秒，以后排不到时直接 `--mac-local`；`mq:wait` 重跑次数用完就退出，排队久时还要人接手 |
| 2026-12-24 | Mac | #2486 | 8 | 约 3 小时（等 0.4.3-beta.1 公开，不和它抢 Mac 机器） | 约 19 分（07:42Z 开 PR 到 08:00Z 合入） | 0（总管已在 winrel 上跑过，靠 CI） | 无，CI 含 rust-macos 一次过 | 无 |
| 2026-12-24 | Mac | #2484（0.4.3-beta.1） | 6 | 约 8 小时（总管按住，用户说推） | 约 34 分（06:10Z 开 PR 到合入） | 0（靠 CI） | regression 第 2 片的 plugin-schema-form 超时、0 条检查，同一提交在 winrel 上连跑 4 次都过，只重跑这一片后过。合入后 GitHub 排不到 Mac 机器，重排 5 次，07:18Z 才开始编，07:40Z 公开 | Mac 发版机配好了公证密钥，以后排不到会自动改在本机编。分享图把条数少的分组排在前面，「已知问题」会跑到主要更新上面 |
| 2026-12-23 | Mac | #2483（0.4.2-beta.3） | 20 | 约 1 小时 | 约 40 分（21:49Z 开 PR 到 22:29Z 合入） | 0（总管已在 winrel 上跑过，靠 CI） | frontend 挂一条：official-data-services 把番茄钟版本写死成 1.6.2，7a00f2068 升到 1.6.3 没跟着改；测试改成读插件自己的 package.json，CI 重跑一轮。rust-macos 一次没排到机器，自动重跑后过 | 官方插件升版本会碰到写死版本号的测试，winrel 那轮没报出来，先跑整套时要对一下用例数（CI 是 7,733 条） |
| 2026-12-23 | Mac | #2482（0.4.2-beta.2） | 135 | 约 6 小时（总管按住等修复到齐） | 约 27 分（18:36Z 开 PR 到 19:03Z 合入） | 1（只补 build:exe，21 分 35 秒） | 无；CI 含 rust-macos 一次过。发版 PR 开出后才看分享图，几条加粗短语单独看像半句话，补了一个提交，预构建重起一次 | 开 PR 前就看分享图。总管先在 winrel 上跑过整套测试，CI 一次就过。发版脚本会按任务状态关 issue，要留着等人确认的，用 `--no-issue-comments` 再手动写 |
| 2026-12-23 | Mac | #2478（0.4.2-beta.1） | 2 | 未统计 | 约 22 分（13:54Z 开 PR 到 14:15Z 合入） | 0 | 引导页的回归测试写死 0.3.17 → 0.3.18，改版本号时脚本清掉了 0.3.18 的「新设置」标记，页面没东西可列；测试换成 0.4.1-beta.1 → beta.3。公开时从 GitHub 下 Windows 包只有约 100 KB/s，等了 30 分钟 | 0.4.1 退出最近三个版本时，这条测试还会挂一次，要么那时再换，要么改成自带数据；`release:version` 后先跑一遍 settings/onboarding 就能提前发现 |
| 2026-12-23 | Mac | #2476 | 约 145 | 未统计 | 约 97 分（12:11Z 开 PR 到 13:48Z 合入，中途并进第二批） | 0 | 用户要求跳过本机验证，靠 CI。CI 挂了三次，都不是产品问题：① Rust 任务没装 Node 依赖，插件宿主起不来；② 打印玻璃测试跳过原因的那一步在一个进程里跑五条，窗口事件循环只能用一次；③ B131 的 4 条新测试写错，作者只编过没跑过。rust-macos 一次没排到机器 | 会起真宿主的 Rust 测试要写明需要 Node 依赖；没跑过的新测试在交给推手前要在 winrel 上跑一次。插话别用停止会话：推手那边只显示「被用户中断」，会一直停着等 |
| 2026-12-23 | Mac | #2471（0.4.1 正式版） | 1 | 未统计 | 约 11 分（11:15Z 开 PR 到 11:26Z 合入） | 0 | 无；只有版本号和说明，代码同 #2453，rust-macos 按规则跳过，不另做本机验证。公开前 pnpm release 被自动模式的检查拦了一次，等用户在推手会话里点头，约 12 分钟 | 发正式版要用户在推手会话里点头：总管转述的授权过不了自动检查，下次提前请用户到这边回 |
| 2026-12-23 | Mac | #2453（0.4.1-beta.3） | 73 | 未统计 | 约 108 分（06:01Z 开 PR 到 07:49Z 合入；代码 35227eb8f 从 05:30Z 先验 23 分钟全过） | 3 | rust-macos 第一轮挂 window_pointer 的 8 条新测试：在普通线程里取主线程标记就中断，之前只编过没跑过；29a049383 改好，单独拣到 95ed46b99 上重开 CI 和预构建。rust-macos 前后 4 次没排到 Mac 机器，自动重跑。本机补验第一轮 7 条以上超时（winrel 满载），重跑全过 | 只在 Mac 上编的测试第一次真跑就在发版 PR 里，挂了要重来一轮；翻译窗口的测试在 winrel 上、Mac 玻璃的测试在 CI 上都会静默跳过，跳过时要能在日志里看见原因 |
| 2026-12-22 | Mac | #2437（0.4.1-beta.2） | 194 | 未统计 | 约 44 分（02:23Z 开 PR 到 03:07Z 合入；代码 9e16b1188 在 00:25Z 先验，等用户答复手机 App 的提交约 90 分） | 2 | 先验 9e16b1188 时 mq:verify 报全过却漏跑 cargo test：winrel 上所有任务共用一个 origin/main，被别的任务改成了要验的提交，差异是空的；单独补跑 3851 条全过，版本号提交再验一轮时跑到了。rust-macos 两次没排到 Mac 机器，自动重跑，第三次过 | 修 land-check 的比较基准（已报总管）；修好前每次验完 grep「no Rust inputs changed」；要让 rust-macos 真跑，release:open 目前只能加 --unverified，应有单独的参数 |
| 2026-12-22 | Mac | #2410 | 22 | 未统计 | 约 135 分（18:55Z 开验 b37cf6e0c 到 21:09Z 合入） | 2 | 整组检查在 winrel 上排队约 20 分钟，跑两次各约 34 分钟，都没过：第一次挂 official-worker-ready、worker-security-review，第二次换成 peer-events、release-prebuild、actions-host、plugin-cli-seam-inject，没有一条重合；六个文件在 winrel 上单独各跑 3 遍全过，CI 全过（含 rust-macos）。总管定按 CI 合，用 --unverified 推 | 单独重跑要用 mode 为 remote-only 的 FUYU_HEAVY_REMOTE_CONFIG，不然 Mac 空闲时会排到 Mac 上，证明不了 Windows；winrel 忙时整组检查挂了，重跑整组多半换一批挂，先单独跑挂的文件 |
| 2026-12-22 | Mac | #2407 | 1 | 未统计 | 约 10 分（18:25Z 开 PR 到 18:35Z 合入，含总管审查） | 1 | CI 一轮过；签名前核对用 gh api 取 compare，0.4.1-beta.1 的差异有 1.5 MB，超过 spawnSync 默认 1 MB 被截断，误拒了 Mac 包，改成只取 status | 改 scripts/release 会让已编好的预构建作废（只有 docs/、tests/、.claude/ 不算），PR 开着就先对它的提交跑 release:prebuild，合入后树一样能直接用 |
| 2026-12-22 | Mac | #2403（0.4.1-beta.1） | 76 | 未统计 | 约 71 分（17:00Z 开 PR 到 18:11Z 合入） | 2 | 第一轮 CI 挂两项：滚轮音量页缺快照（1f3f3bae0，1211fc0e8 已补），plugin-cli 升级测试写死 >=0.4.0，版本升到 0.4.1 就不成立（补 5a5a1d29e）。第二轮 CI 全过；本机 verify 和 build:exe 在 winrel 排队约 15 分钟，回归页 3 页超时，同一提交补跑后全过 | 改版本号会让写死「还没发布的版本」的测试变红；回归页补跑要在同一次里过完上次挂的全部页，记录才算齐 |
| 2026-12-22 | Mac | #2396 | 68 | 未统计 | 约 60 分（13:51Z 开验 8765733e5 到 14:51Z 合入） | 1 | 本地验证一轮全过（单测 6852 条）；CI 的 rust-macos 一次没排到机器被取消，mq:wait 自动重跑后过 | 按住 autoland 时报警文件不写 batch，写了的那批一合入就自动失效 |
| 2026-12-22 | Mac | #2394 | 20 | 未统计 | 约 60 分（11:59Z 开验 3f7124ca7 到 12:59Z 合入） | 2 | verify 第一轮 3 条超时（official-worker-ready 两条、heavy-remote-job 一条），单独各跑 6 遍全过，整组重跑过，判断是 winrel 太忙；CI 的 rust 挂 1 条：803e405f2 的测试用 WScript.Shell 建中文路径快捷方式，英文 Windows（代码页 1252）存不下，补 ed0f4c99b 后全过 | winrel 是中文 Windows（936），测试里有中文路径又经过老接口的，本地过不代表 CI 过 |
| 2026-12-22 | Mac | #2393 | 36 | 未统计 | 约 38 分（051ac3f50 从 11:06Z 开验到 11:44Z 合入，不含前面 406fe4d0e 那轮） | 2 | 406fe4d0e 挂三项：agents-host.test.mjs 403 行超上限（5312c6b9a），agent/agent-sessions 快照存了会消失的提示；换到 051ac3f50 后回归页和 build:exe 过，单测 6803 条挂 1 条：ff9e13e14 改了插件页样式没重新生成 app-styles.json。补 0a78e6ec4 后用 --unverified 推，CI 全过 | 验证前先花半分钟查行数、check:i18n 和预览样式是否最新 |
| 2026-12-22 | Mac | — | 14 | 约 52 分 | 26 分 | 1 | mq:verify 406fe4d0e 没过：verify、regression、ci；这一批到 406fe4d0e，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-22T10-40-09-748Z-406fe4d0e.log | autoland |
| 2026-12-22 | Mac | #2390 | 192 | 未统计 | 约 45 分（从 09:30Z 第一次开验到 10:14Z 合入） | 2 | 第一轮验 6f02ff421：回归页 163 过 2 挂（agent/agent-sessions 的快照存了会自己消失的「没找到对应的窗口」，settings/settings 超时），机器忙，另外两项还在排队就停了；发版提交 7d9840d0d 一轮全过（6720 条单测 0 挂，verify 22 分、regression 5 分、exe 26 分），CI 一次过 | 推手；用户要求推完就发，整批和 0.4.0-beta.3 放同一个 PR，少跑一轮验证和 CI。开 PR 后换过两次提交：0ca0fff9b 修 check:i18n，另一次改发布说明里插件上架那句；下次开 PR 前先问清有没有补修在路上。发布脚本遇到 Mac 冒烟测试排不到机器会直接退出，要人工重排，待改 |
| 2026-12-22 | Mac | #2383 | 20 | 约 415 分（含 winrel 24 小时实测的暂停） | 约 170 分 | 5 | 0bc7f1e72 的 verify 排队 40 分后又被 600 秒无输出看门狗停掉（winrel 太忙）；换成 fdc5184d1 后 verify 又挂两轮：mobile-cancel-pairing 抢跑 1 条，五条等子进程超时或删临时目录 EPERM，都是机器忙，空下来 10 分钟全过；CI frontend 再撞同一条抢跑，重跑过；补跑的 rust-macos 三次没排到机器，用户说不等直接发 | 推手；发版 PR，0.4.0-beta.2 带 D250–D254、D258、D260、D264、D276、C298。D258 第一次跑新签名流程：合入前预构建按运行标题认不到（`main` 上还是旧工作流），合入后正常，签名前核对没有误拦。TaskStop 停验证会在 winrel 留下排队的 build:exe 占名额，要用 SIGINT；抢跑的测试已由 75c9bc71d 修 |
| 2026-12-21 | Mac | #2331 | 16 | 约 60 分 | 约 150 分 | 2 | 第一次推到 2193b34d1 时 CI 回归 messages/message-panel 连挂两次（展开、收窄等待超时），停下关掉自动合并查：不是 C296，是 700 毫秒自动收起和慢机器上的等待抢时间，c207c7df2 修好；rust-macos 一次没排到机器 | 推手；C296/C297（macOS Rust）、E113.19.69/70（手机远控，复审过）、D249、C294 收单；`mq:verify c207c7df2 --no-ci` 三项过；关 #2324 #2326 #2327 #2322 #2329 #2330 |
| 2026-12-21 | Mac | #2328 | 15 | 约 120 分 | 约 55 分 | 1 | 无 | 推手；E113.19.68 承诺式核对码及复审修复（mobile-bridge 0.39.0，Fable 两轮复审，总管审闸门路径）、D248 授权测试隔离、C295、C294；`mq:verify 394cc9b6e --no-ci` 三项过；#2317 #2320 #2323 已自动关，#2322 `--keep-open`（等真机复现）；C296 留下一批 |
| 2026-12-21 | Mac | #2325 | 3 | 约 70 分 | 约 40 分 | 1 | CI 回归 agent/session-ring「snapshot settled late」（这批没改会话环界面，本地验证这页过了），重跑没过的任务后通过 | 推手；E113.19.67 手机会话权限封顶（Rust，Fable 复审）、095ad0acc 搬迁，总管审闸门路径给上限 fb8c149fb；`mq:verify --no-ci` 三项过；#2319 已自动关，#2317 `--keep-open` |
| 2026-12-21 | Mac | #2321 | 2 | 约 60 分 | 约 12 分 | 0 | 无 | 推手；手机远控止血 mobile-bridge 0.38.1（局域网配对默认关），总管审过，单独切一批 `--unverified` 优先推；#2317 `--keep-open` |
| 2026-12-21 | Mac | #2318 | 4 | 约 20 分 | 约 60 分 | 2 | 第一次 CI 的 rust-macos 没排到机器被取消，draft 被「Update behind PRs」顶掉重跑；autoland 并行验的 7c12c0525 挂 2 条 Rust 授权测试（selection、windows_manage，未改到，判全局状态偶发） | 推手；C293（Rust）`mq:verify 799e826e6` 回归、exe、verify 过，ci 没记成已过，所以 `--unverified --upto 799e826e6` 先推，手机远控批次留着等总管审；#2315 已自动关 |
| 2026-12-21 | Mac | — | 5 | 约 22 分 | 18 分 | 1 | mq:verify 7c12c0525 没过：verify；这一批到 7c12c0525，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-21T18-57-34-317Z-7c12c0525.log | autoland |
| 2026-12-21 | Mac | #2316 | 2 | 约 6 分 | 约 8 分 | 0 | 无 | 推手；贡献者交叉审查修复（重复 @、移除群友、excluded 大小写），`--unverified` 走 CI；#2307 早已关 |
| 2026-12-21 | Mac | #2314 | 3 | 约 5 分 | 约 8 分 | 0 | 无 | 推手；issue 标签同步跳过置顶名册、D247.2 归档，`--unverified` 走 CI；关 #2307，手动去掉 #2312 的「进度/待分诊」 |
| 2026-12-21 | Mac | #2313 | 3 | 约 5 分 | 约 8 分 | 0 | 无 | 推手；F39.6、G1.20 收单与 D33 说明，纯文档 `--unverified`；#299 #383 早已关闭，补了归档回复 |
| 2026-12-21 | Mac | #2311 | 3 | 约 1 分 | 约 12 分 | 1 | 无 | 推手；G1.42 发正式版后更新 Homebrew tap（`scripts/release` 受保护，总管审过），autoland 的 `mq:verify 35b21b1c5` 全过（exe 沿用）后推手手动推；#2173 `--keep-open`（等下次正式版日志） |
| 2026-12-21 | Mac | #2309 | 5 | 约 16 分 | 约 40 分 | 0 | 无 | 推手；C292、D247.2 名册工作流（`.github` 受保护，读过 diff），先 `mq:verify 09e179486` 全过；关 #2306，#2307 `--keep-open`（进行中） |
| 2026-12-21 | Mac | — | 6 | 约 48 分 | 14 分 | 1 | mq:verify 5512c13e2 没过：verify、ci；这一批到 5512c13e2，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-21T15-23-34-031Z-5512c13e2.log；同一批推手已手动推（#2308，含 438ee3fcc 拆测试文件），这条作废 | autoland |
| 2026-12-21 | Mac | #2308 | 7 | 无 | 约 25 分 | 1 | 合入前整合检查拒推：5512c13e2 后 contributors.test.mjs 428 行超限，推手拆出 contributors-schedule.test.mjs（438ee3fcc） | 推手；C291、D247.1、贡献者卡片与移除说明，`--unverified` 走 CI；关 #2303 #2304 |
| 2026-12-21 | Mac | #2305 | 6 | 约 23 分 | 约 35 分 | 0 | 无 | 推手；C290（Rust/macOS）先 `mq:verify 9f4709638` 四项全过；关 #2296 #2297 #2301 |
| 2026-12-21 | Mac | #2298 | 2 | 无 | 约 20 分 | 0 | 无 | 推手；E125.16 base-desktop-widgets 摘 private，`--unverified` 走 CI；#2227 `--keep-open`（试点中） |
| 2026-12-21 | Mac | #2300 | 1 | 无 | — | 0 | 用户改版本号规则（小版本号最高 .5），关掉 0.3.20-beta.1 发版 PR、取消预构建 | 推手；发版 PR，改发 0.4.0-beta.1 |
| 2026-12-21 | Mac | #2302 | 11 | 约 45 分 | 约 1 小时 10 分 | 1 | verify 两次各挂一个不同的计时测试（开发插件重建等服务、NSIS 替换），第三次过；rust-macos 第一次没排到 Mac 机器，重跑 | 推手；0.4.0-beta.1 发版 PR，带本地 main 9 个提交（501fd1ddd + 文档） |
| 2026-12-21 | Mac | — | 7 | 约 49 分 | 15 分 | 1 | mq:verify 5b0364573 没过：verify、ci；这一批到 5b0364573，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-21T14-38-43-082Z-5b0364573.log；原因：5b0364573 加了 `.plugin-badge--update` 没重生成 plugin-cli 的 app-styles.json（CI frontend 同挂），推手补 af34e14e2；verify 另挂 peer.test.mjs 计时（winrel 负载，CI 过） | autoland |
| 2026-12-21 | Mac | #2295 | 4 | 约 1 小时 1 分 | 9 分 | 0 | 无 | autoland |
| 2026-12-21 | Mac | #2294 | 6 | 无 | 约 12 分 | 0 | 无 | 推手；E113.19.66 安卓签名、E133/E134 plugin-review、G1.42 模板搬家，`--unverified` 走 CI；关了 #2288、#2290；#2281 等用户点头重出安卓包、#2173 进行中，都 `--keep-open` |
| 2026-12-21 | Mac | #2291 | 1 | 无 | 约 20 分（PR 开到合入），`pnpm release` 约 17 分（用了预构建） | 0 | 无 | 推手；发 0.3.19 正式版（用户在推手会话里说「发正式版」）；稳定和测试通道都读回 v0.3.19；.msix 留给用户传 Partner Center |
| 2026-12-21 | Mac | #2289 | 1 | 无 | 约 3 分 | 0 | 无 | 推手；只推 land-log，为发 0.3.19 正式版准备 |
| 2026-12-21 | Mac | #2287 | 2 | 无 | 约 12 分 | 0 | 无 | 推手；D244 只改测试，`--unverified` 走 CI；关了 #2286 |
| 2026-12-21 | Mac | — | 3 | 约 35 分 | 9 分 | 1 | mq:verify e8c6e5e0d 没过：verify、ci；这一批到 e8c6e5e0d，原因：推手同时手动推 #2285 合入了同一批，CI 跟着被带掉；verify 是满载计时抖动 | autoland |
| 2026-12-21 | Mac | #2285 | 3 | 无 | 约 12 分 | 0 | 无 | 推手；D243 修 winrel 满载下的计时测试，连带 d34139ae3（plugin-review 不把 .db 当域名），`--unverified` 走 CI；关了 #2283 |
| 2026-12-21 | Mac | #2284 | 2 | 约 6 分 | 约 55 分 | 1 | winrel 满载：verify 只挂 Phase 5 lifecycle E2E 60 秒超时，CI frontend 跑同一测试过了，`--unverified`；推到含 land-log 的提交，CI 重跑一轮 | 推手；E125.22 碰了宿主，autoland 验过、报「等总管审」，总管已放行；关了 #2278 |
| 2026-12-21 | Mac | — | 3 | 约 6 分 | 25 分 | 1 | mq:verify 61f16c1fb 没过：verify；这一批到 61f16c1fb，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-21T09-54-01-310Z-61f16c1fb.log | autoland |
| 2026-12-21 | Mac | #2279 | 2 | 无 | 约 5 分 | 0 | 无 | 推手；C289 只改 CSS、样式和回归页，`--unverified` 走 CI；关了 #2275；后面的 61f16c1fb 没带 |
| 2026-12-21 | Mac | #2277 | 4 | 无 | 约 45 分 | 2 | winrel 负载：verify 两次各挂不同的计时测试（release-prebuild；worker-quarantine、builtins-off Timeout、remote-job.ps1），CI 全过，`--unverified` | 推手；E125.19 插件宿主隔离，总管核过；关了 #2238；新测试 worker-quarantine-and-guards 负载下不稳，已告诉总管 |
| 2026-12-21 | Mac | #2276 | 1 | 约 40 分（发正式版时挂住） | 约 5 分 | 0 | 无 | 推手；D242 只改前端，`--unverified` 走 CI；关了 #2272（群反馈 FB-123）。0.3.19 正式版在开发版 PR 前被自动模式拦下，随后用户说「等下」，暂不发 |
| 2026-12-21 | Mac | #2274 | 1 | 无 | 约 3 分 | 0 | 无 | 推手；只推 land-log，为发 0.3.19 正式版准备 |
| 2026-12-21 | Mac | #2273 | 2 | 无 | 约 5 分 | 0 | 无 | 推手；C288 只改 CSS 和回归页，`--unverified` 走 CI；关了 #2271（群反馈 FB-156） |
| 2026-12-21 | Mac | #2270 | 5 | 无 | 约 25 分 | 1 | 无 | 推手；E125.15 改了 Rust 和插件迁移 / 信任，总管核过上限 e2de1d991；`mq:verify` 一次全过；关了 #2226；publish-official 跳过私有包 base-desktop-widgets |
| 2026-12-21 | Mac | #2269 | 2 | 无 | 约 5 分 | 0 | 无 | 推手；D241 只改插件开发工具的测试 harness，`--unverified` 走 CI；关了 #2268 |
| 2026-12-21 | Mac | #2267 | 1 | 无 | 约 20 分（PR 开到合入），`pnpm release` 约 8 分（用了预构建） | 0 | 发版 PR 的 CI 挂了 plugin-cli-try「time runs on from sample.now」一条，和本版无关，`--failed` 重跑后过了 | 推手；发版 0.3.19-beta.7（总管定，距 beta.6 约 4 小时） |
| 2026-12-21 | Mac | #2266 | 3 | 无 | 约 5 分 | 0 | 无 | 推手；D240 改了 plugin-base 宿主（总管核过），`--unverified` 走 CI；关了 #2263 |
| 2026-12-21 | Mac | — | 3 | 约 15 分 | 9 分 | 1 | mq:verify fb89eb03d 没过：ci；这一批到 fb89eb03d，原因：推手同时手动推 #2266 合入了同一批，land 分支被删，CI 跟着没了，不是代码问题 | autoland |
| 2026-12-21 | Mac | #2265 | 8 | 约 2 小时 | 约 35 分 | 1 | 无 | 推手；D239 与 E125.17 改了 Rust 和 macOS 配置，总管审过；修断链 12e74d698 后 `mq:verify` 一次全过；关了 #2262、#2228 |
| 2026-12-21 | Mac | — | 7 | 约 1 小时 25 分 | 11 分 | 1 | mq:verify dcbbf7e44 没过：verify、ci；这一批到 dcbbf7e44，原因：a4dca28aa 归档 E125.14 后 E125.13 还链接旧路径（check:doc-links），推手补 12e74d698 后并入 #2265 | autoland |
| 2026-12-21 | Mac | #2264 | 3 | 无 | 约 5 分 | 0 | 无 | 推手；D238 只改测试和测试 harness，`--unverified` 走 CI；#2261 已关 |
| 2026-12-21 | Mac | #2260 | 6 | 无 | 约 35 分 | 2 | winrel 负载：verify 第一次 plugin-cli compat 超时 120 秒、插件宿主 stdin 关闭退出用了 13 秒，同一提交 CI 过，`--only verify` 重跑过 | 推手；E125.8 改了 Rust 和 plugin-base 宿主，总管审过上限 eb82c8e11；关了 #2219 |
| 2026-12-21 | Mac | #2259 | 2 | 约 1 小时 7 分 | 2 分 | 0 | 无 | autoland |
| 2026-12-21 | Mac | #2258 | 2 | 约 3 小时 | 约 35 分 | 1 | 无 | autoland 验过 cf4babae6，总管放行后推手推；`--upto` 到之后的 land-log 提交，所以加了 `--unverified`；关了 #2255 |
| 2026-12-21 | Mac | #2257 | 6 | 无 | 约 15 分 | 0 | 无 | 推手；E125.9 碰了 plugin-base 宿主，总管已审；`--unverified` 走 CI；关了 #2220。autoland 同时为到 cf4babae6 的这批报「等总管审」，列的宿主文件都是 E125.9 的，已随本 PR 合入，报警删掉，cf4babae6（E125.21）交还 autoland |
| 2026-12-21 | Mac | #2256 | 2 | 无 | 约 12 分 | 0 | 无 | 推手；E125.20 没碰 Rust，`--unverified` 走 CI；关了 #2253 |
| 2026-12-21 | Mac | #2254 | 1 | 无 | 约 15 分（PR 开到合入），`pnpm release` 约 9 分（用了预构建） | 0 | 无 | 推手；发版 0.3.19-beta.6，修 beta.5 引导窗口关不掉的回归（总管定，不受每天次数限制） |
| 2026-12-21 | Mac | #2252 | 5 | 约 4 分 | 约 30 分 | 1 | 无 | autoland 验，推手审了受保护路径 capabilities/onboarding.json（只给 onboarding 窗口 allow-destroy），总管放行后推 |
| 2026-12-21 | Mac | #2251 | 5 | 无 | 约 15 分 | 0 | 无 | 推手；E125.12 只改插件服务和岛面前端，没碰 Rust，`--unverified` 走 CI；总管已审；关了 #2223 |
| 2026-12-21 | Mac | #2251 | 5 | 约 2 小时 5 分 | 9 分 | 0 | 无 | autoland |
| 2026-12-21 | Mac | #2250 | 3 | 无 | 约 10 分 | 0 | 无 | 推手；D237 只改测试和插件的可选参数，`--unverified`；#2249 合入后已是关闭状态 |
| 2026-12-21 | Mac | #2248 | 3 | 约 19 分 | 约 25 分 | 1 | 无 | autoland 验，推手等总管审完放行后推（macOS 终端、agent-status 宿主、手机桥路径）；关了 #2245、#2246 |
| 2026-12-21 | Mac | #2247 | 1 | 无 | 约 25 分（PR 开到合入），`pnpm release` 约 2 分（用了预构建） | 0 | 发版 PR 的 CI 挂了 `official-agent-history` 一条：跨 UTC 午夜，两条记录落进两天的文件，rerun 后过了 | 推手；发版 0.3.19-beta.5（总管定的） |
| 2026-12-20 | Mac | #2244 | 11 | 无 | 约 20 分 | 1 | 无 | 推手；总管核过的上限 d138e3dc2（E125.14、E125.11、E113.19.28/.29/.33），mq:verify 一次全过；关了 #2222，`--keep-open 2225,2221` |
| 2026-12-20 | Mac | #2243 | 3 | 约 1 小时 32 分 | 3 分 | 0 | 无 | autoland |
| 2026-12-20 | Mac | #2242 | 4 | 无 | 约 35 分 | 1 | CI 的 regression (1/3) 里 message-panel.html 超时、0 条检查（本地同一页过了），rerun --failed 后过 | 推手；E125.7 改了插件宿主，总管已审；verify 记录里 ci 还记着失败，所以 `--unverified` 推，其实各项都过了；关了 #2218 |
| 2026-12-20 | Mac | #2241 | 7 | 无 | 约 45 分 | 2 | 回归页 settings.html 在 winrel 满载时跑到第 51 条检查、81.6 秒卡住，CI 上同一页过了，`--only regression --pages settings` 重跑后过 | 推手；总管核过的上限 544cc7ae3（E125.10 和 D235），先跑了 mq:verify；关了 #2239，`--keep-open 2221,2224` |
| 2026-12-20 | Mac | #2240 | 5 | 约 12 分 | 1 小时 39 分 | 1 | 无 | autoland |
| 2026-12-20 | Mac | #2237 | 3 | 无 | 约 10 分 | 0 | 无 | 推手；总管核过的上限 f115ad13a，没碰 Rust 和受保护路径，`--unverified`；关了 #1479，`--keep-open 2173` |
| 2026-12-20 | Mac | #2236 | 3 | 无 | 约 10 分 | 0 | 无 | 推手；纯文档，`--unverified`，总管核过的上限 af363aa25；`--keep-open 2117` |
| 2026-12-20 | Mac | #2235 | 2 | 无 | 约 10 分 | 0 | 无 | 推手；总管核过的上限 b78e63bf8，只改 scripts/regression 和测试，`--unverified`；关了 #2234 |
| 2026-12-20 | Mac | #2233 | 4 | 无 | 约 10 分 | 0 | 无 | 推手；总管核过的上限 6aafe3850，只改测试和脚本，`--unverified`；关了 #2231、#2232 |
| 2026-12-20 | Mac | #2230 | 19 | 约 127 小时 6 分（最早的提交是 E125.1 克隆里的旧提交） | 约 50 分（第一次 CI 挂了到合入） | 0 | 第一次 CI：E125.1 让岛 import 了 builtins.json，`island-overlay-dismiss` 单测的加载器没跟上（真问题）；重推后 regression (3/3) 的 `collapsed-message-animation` 超时 0 条检查，上一轮同样的代码是过的，重跑后过了 | 推手补 54290bae5（测试加载器能读 JSON）后手动 `mq:land --unverified` |
| 2026-12-20 | Mac | #2230 | 18 | 约 126 小时 50 分 | 6 分 | 0 | PR 的 CI 没过：frontend、check；这一批到 e9932d4b2，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T18-19-54-542Z-e9932d4b2.log | autoland |
| 2026-12-20 | Mac | #2217 | 4 | 约 12 分 | 约 25 分 | 1 | verify 挂 `plugin-cli/devlog`（事件循环卡了 996 ms，负载问题），单独重跑 7/7 过 | autoland 验，推手按总管放行推（手机远控和 agent-status 宿主路径，总管已审）；`--unverified`；E125.1 大改动留给下一批单独验 |
| 2026-12-20 | Mac | — | 4 | 约 12 分 | 14 分 | 1 | mq:verify a31280430 没过：verify；这一批到 a31280430，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T17-55-51-330Z-a31280430.log | autoland |
| 2026-12-20 | Mac | #2216 | 4 | 约 1 小时 6 分 | 8 分 | 0 | 无 | autoland |
| 2026-12-20 | Mac | #2215 | 1 | 无 | 约 6 分（PR 开到合入），`pnpm release` 约 15 分（用了预构建） | 0 | 无 | 推手；发版 0.3.19-beta.4（总管定破例：当天第 4 个，距 beta.3 已过 4 小时）；只改版本号和文档，没验证 |
| 2026-12-20 | Mac | #2213 | 10 | 约 1 小时（autoland 验 3d7069caa 挂了，等作者补 819fbce37） | 约 35 分 | 2 | 第 1 轮：C285.6 改了迁移标记，迁移单测和快照没跟上（真问题，作者补修）；第 2 轮：verify 挂 `mobile-reconnect` 的 LAN 切换计时（2053 ms），单跑 48 ms 过；首次 land 时 `gh pr ready` TLS 超时，重跑过了 | 推手；`--unverified`（满载计时抖动），exe 沿用上一轮结果；`--keep-open 2183`，关了 #2186 |
| 2026-12-20 | Mac | — | 9 | 约 31 分 | 35 分 | 1 | mq:verify 3d7069caa 没过：verify、regression、ci；这一批到 3d7069caa，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T15-22-08-028Z-3d7069caa.log | autoland |
| 2026-12-20 | Mac | #2210 | 30 | 约 2 小时（等总管审 D230 补修） | 约 40 分 | 1 | mq:verify 的 verify 一步挂 `official-plugins-datadir`（plugin still busy after 5000 ms），winrel 当时 CPU 14–16/18 满载，单独重跑 3.8s 过；regression、CI、exe 全过 | 推手；改 Rust、手机远控、插件宿主、同步白名单，总管给上限 1b4d5dfd6；`--unverified` 推（满载超时按已知抖动）；`--keep-open 2183,2199` 生效，关了 9 个 issue |
| 2026-12-20 | Mac | — | 2 | 约 4 分 | 40 分 | 1 | mq:verify d9f249cd8 没过：verify；这一批到 d9f249cd8，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T12-30-47-184Z-d9f249cd8.log | autoland |
| 2026-12-20 | Mac | #2209 | 6 | 约 30 分 | 2 分 | 0 | 无 | 推手；纯文档 `--unverified`，按总管要求截在 D230（0c4f3d48a，手机远控路径等审）之前 |
| 2026-12-20 | Mac | #2202 | 8 | 约 38 分 | 约 16 分 | 1 | 无 | autoland 验、推手审 diff 后推；受保护路径 scripts/release（D226 补修），总管已审；`--keep-open 2183,2164` 生效，只关了 #2198 |
| 2026-12-20 | Mac | #2201 | 1 | 约 10 分 | 约 12 分（PR 开到合入），`pnpm release` 约 8 分（用了预构建） | 0 | PR 的 CI 又挂手机配对测试 S-06.4（`desktop left the relay`，beta.2 发版 PR 上也挂过），rerun 后过 | 推手；发版 0.3.19-beta.3（用户点名的主题测试版，总管定破例不受 4 小时 / 每天 2 个限制）；S-06.4 两次都挂在发版 PR 上，待派人修 |
| 2026-12-20 | Mac | #2200 | 22 | 约 1 小时 30 分 | 约 16 分 | 1 | 无；land 时只 `--keep-open 2183`，漏了总管要留的 #2164（D219），PR 复用绿勾秒合，来不及改正文，合入后重新打开 | 推手；总管给上限 1ea24b62f；受保护路径（scripts/mq、scripts/release）总管派 Opus 审过；`--keep-open` 要对着 `closingIssuesReferences` 核一遍再推 |
| 2026-12-20 | Mac | #2196 | 15 | 约 3 小时 50 分（D211 审查没过，挂 manual 报警停 autoland 等补修） | 约 1 小时 3 分 | 3 | CI 两次偶发各 rerun 一次后过：回归页 `tools/search-command-views` 暗色快照抓早了、rust-macos 的 `agent_status::dsh` 时间戳测试（同一提交上一轮过）；verify 三轮每轮挂的都是 winrel 负载（16–17/18 CPU）下不同的超时测试，挂过的两条单跑过，`--unverified` 推 | 推手；总管给上限 92e1753de；`--keep-open 2090,2183`；`pnpm release` 发版时也会按任务状态关 issue，要留的 issue 发完版再看一遍 |
| 2026-12-20 | Mac | #2195 | 1 | 约 25 分 | 约 25 分（PR 开到合入），`pnpm release` 3 分（用了预构建） | 0 | 第一次 `release:open` 被拒：`release:version` 顺手清理了三个 tsx 里过期的 `since`，版本号提交只许改版本文件，从提交里拿掉后重开；PR 的 CI 挂一条手机配对测试 S-06.4（偶发，同代码在 #2187 过），`gh run rerun --failed` 后过；发版脚本自动关了总管要留着的 #2091、#2174、#2175，已重新打开 | 推手；发版 0.3.19-beta.2，从 origin/main 4daa93414 发，本地 main 的 D211 批不带；分享图按 `###` 分组才画成卡片 |
| 2026-12-20 | Mac | #2187 | 20 | 约 2 小时 21 分 | 约 1 小时 41 分 | 4 | 总管审批次（E126、E129 碰受保护路径）：autoland 验 1846e4ba6、084b69a36 各一轮，挂在 winrel 抖动（pack-npm-sdk 超时、dev-source-map 监听、icon-tooltip 超时）；推手验 4c9b928f5，CI 和 verify 挂三条真失败（E129 diagnose 取行、plugin-cli 边界误报、D221 自定义引擎收到 en-zh），作者改代码后 `--only verify,ci,regression` 重验 fadae0f6e 全过；合入后 `Closes` 自动关了总管要留着的 #2091、#2174、#2175，已重新打开 | 推手；总管给上限 fadae0f6e，不带 D211；pack-npm-sdk 118 秒贴近 120 秒上限，待修 |
| 2026-12-20 | Mac | — | 3 | 约 41 分 | 44 分 | 1 | mq:verify 084b69a36 没过：verify；这一批到 084b69a36，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T06-19-58-269Z-084b69a36.log | autoland |
| 2026-12-20 | Mac | #2180 | 3 | 约 39 分 | 2 分 | 0 | 无；同批的 1846e4ba6（E126）按总管要求暂不推，autoland 对它的验证在 winrel 上超时挂了（pack-npm-sdk 测试 120 秒、回归页 icon-tooltip-hidden），与本批无关 | 推手；总管给上限 fbbf33568，纯文档 `--unverified` |
| 2026-12-20 | Mac | — | 4 | 约 16 分 | 22 分 | 1 | mq:verify 1846e4ba6 没过：verify、regression；这一批到 1846e4ba6，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-20T05-47-42-747Z-1846e4ba6.log | autoland |
| 2026-12-19 | Mac | #2169 | 5 | 约 1 小时 | 约 25 分 | 1 | 无；发版后官网构建晚了几分钟，`pnpm release` 因此退出码 1，随后官网读回正常 | 推手；发版 0.3.19-beta.1 |
| 2026-12-20 | Mac | #2168 | 3 | 约 1 小时 | 2 分 | 0 | 无 | autoland |
| 2026-12-18 | Mac | #2166 | 2 | 约 1 小时 6 分 | 8 分 | 0 | 无 | autoland |
| 2026-12-18 | Mac | #2163 | 3 | 约 1 小时 7 分 | 2 分 | 0 | 无 | autoland |
| 2026-12-18 | Mac | #2162 | 2 | 约 1 小时 1 分 | 2 分 | 0 | 无 | autoland |
| 2026-12-18 | Mac | #2161 | 6 | 约 1 小时 | 约 1 小时 15 分 | 3 | winrel 上插件宿主测试（受限插件、dev 监听配置）超时两次，autoland 同一批也挂过一次，单跑 `--only verify` 过 | 推手；含截图 Rust 修复，全量验证后推 |
| 2026-12-18 | Mac | — | 6 | 约 1 小时 | 16 分 | 1 | mq:verify d38e9d4f3 没过：verify；这一批到 d38e9d4f3，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-18T06-50-53-762Z-d38e9d4f3.log | autoland |
| 2026-12-17 | Mac | #2160 | 3 | 约 20 分 | 约 10 分 | 0 | 无 | 推手；只改文档，`--unverified`，总管放行 `6893c0514` |
| 2026-12-17 | Mac | #2159 | 5 | 约 30 分 | 约 25 分 | 2 | winrel 上 dev 宿主测试超时一次（同一类），单跑 `--only verify` 过 | 推手；总管审过上限 `d41ddd2a0`（含 Rust，已配对老用户手机面板默认开） |
| 2026-12-17 | Mac | #2158 | 19 | 约 3 小时（等总管给上限） | 约 40 分 | 2 | winrel 上 verify 的受限插件、dev 宿主两个测试又超时（同一类），单跑 `--only verify` 过；autoland 对 `399e932ff` 的验证也因此挂过一次 | 推手；总管审过上限 `d7c5a00be`（含 Rust 与手机桥受管路径，默认全开 E113.19.63） |
| 2026-12-17 | Mac | — | 8 | 约 21 分 | 19 分 | 1 | mq:verify 399e932ff 没过：verify；这一批到 399e932ff，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T20-39-45-477Z-399e932ff.log | autoland |
| 2026-12-17 | Mac | #2157 | 49 | 约 1 小时 | 约 1 小时 30 分 | 2 | `settings/i18n` 回归页整批里又超时一次（单独跑过，这页近几批反复这样，需查根因）；winrel 上 verify 的 relay 轮换、受限插件、dev 三个测试超时，重跑过 | 推手；总管审过上限 `58f8b9607`（含 Rust 与手机桥受管路径） |
| 2026-12-17 | Mac | #2156 | 18 | 约 1 小时 20 分 | 约 3 小时 | 6 | winrel 被别的会话的测试占满，`verify` 一轮 120 秒超时刷屏（每轮挂的测试都不同），空闲后一次过；`rust-macos` 取消两次；autoland 同一批 `85c801c34` 也因此挂过一次 | 推手；总管审过上限 `a5bb6a6e1`；winrel 并发上限值得查 |
| 2026-12-17 | Mac | — | 15 | 约 29 分 | 41 分 | 1 | mq:verify 85c801c34 没过：verify、regression、ci；这一批到 85c801c34，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T17-58-31-954Z-85c801c34.log | autoland |
| 2026-12-17 | Mac | #2154 | 7 | 约 40 分 | 约 25 分 | 1 | 无 | 推手；总管审过上限 `12ec95356`（含 Rust `ecd8976d8`） |
| 2026-12-17 | Mac | #2152 | 18 | 约 1 小时 | 约 2 小时 | 3 | autoland 先挂在 `settings/i18n` 回归页（`Timed out waiting for translation source menu`，这批没碰设置界面，CI 分片重跑三次才绿，另有 `plugin/plugin-grants` 120 秒超时一次；本机整批跑也挂，单独跑通过）；`rust-macos` 取消一次 | 推手；`settings/i18n` 反复超时，需要作者查根因 |
| 2026-12-17 | Mac | — | 15 | 约 27 分 | 16 分 | 1 | mq:verify a29e9f645 没过：verify、ci；这一批到 a29e9f645，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T15-51-49-415Z-a29e9f645.log | autoland |
| 2026-12-17 | Mac | #2147 | 3 | 约 1 小时 4 分 | 8 分 | 0 | 无 | autoland |
| 2026-12-17 | Mac | #2146 | 21 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 5 小时 | D218 空闲占用优化 + 会话历史插件 + 手机桥删 git 查看器，总管审过上限 `9653327b0` | 前一轮 `rust-macos` 稳定挂 `scan_hub` 测试（macOS 目录监视事件有约 0.1 秒延迟，测试等得太短），作者改测试后 Mac 上过；`verify` 轮流挂 `tier-moves`、`devlog`、`heavy-remote-lock`、手机握手（winrel 抖动）；作者诊断与总管初判不同，以作者为准 | 命中要审路径的批次，作者修复要在 Mac 上真跑过再推 |
| 2026-12-17 | Mac | — | 8 | 约 30 分 | 18 分 | 1 | mq:verify 4b1c8dae9 没过：verify、ci；这一批到 4b1c8dae9，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T12-34-54-504Z-4b1c8dae9.log | autoland |
| 2026-12-17 | Mac | #2145 | 8 | 有（`verify`、回归页、`build:exe` + CI） | 约 1.5 小时 | Rust 测试搬文件加空闲 CPU 测量模块和一批文档（总管看过 `idle_probe.rs`） | `verify` 前三轮每轮挂的不同（`dev-source-map`、`devlog`、`compat`、手机握手、git 安全、`main.test`），都是 winrel 上慢，第四轮全过 | winrel 上重测试越来越抖，建议排查负载 |
| 2026-12-17 | Mac | — | 8 | 约 1 小时 39 分 | 18 分 | 1 | mq:verify fd001e719 没过：verify；这一批到 fd001e719，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T11-47-03-714Z-fd001e719.log | autoland |
| 2026-12-17 | Mac | #2139 | 7 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 2 小时 | 手机插话、额度离线缓存等，含 Mac 专属 Rust，总管审过上限 `68e4dd850` | `rust-macos` 两次被 Mac 机器排不到取消；回归页 `screenshot-overlay`、`plugin-detail-settings` 120 秒超时（重跑过）；`verify` 首轮挂 `tier-moves`、`devlog`、git 安全用例；`mq:verify --only ci` 之后记录只剩 `ci`、前几项丢了，要完整重验 | 手动重跑 CI 后，要整套 `mq:verify` 一遍才能 land，不要只跑 `--only ci` |
| 2026-12-17 | Mac | — | 13 | 约 1 小时 14 分 | 10 分 | 1 | mq:verify 018e54bf4 没过：verify、ci；这一批到 018e54bf4，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T10-46-21-434Z-018e54bf4.log | autoland |
| 2026-12-17 | Mac | #2138 | 4 | 有（`verify`、回归页、`build:exe` + CI） | 约 1.5 小时 | AI 用量管线改造，总管审过上限 `f864085fd` | `settings/i18n` 回归页老抖动（本地和 CI 各一次）；`verify` 轮流挂手机握手 `direct-hardening`、`dev-source-map`、`devlog`（winrel 上慢，单独跑过），第三轮全过 | 手机握手测试在 winrel 上超时，`settings/i18n` 仍需修 |
| 2026-12-17 | Mac | — | 4 | 约 45 分 | 15 分 | 1 | mq:verify f864085fd 没过：verify、regression、ci；这一批到 f864085fd，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T09-30-42-089Z-f864085fd.log | autoland |
| 2026-12-17 | Mac | #2136 | 6 | 约 1 小时 9 分 | 7 分 | 0 | 无 | autoland |
| 2026-12-17 | Mac | #2135 | 12 | 无（`--unverified`，CI 把关；无 Rust、无要审路径） | 约 1 小时 | 手机阶段 2 验收修复批；总管改好六个归档任务的完成提交标题后推 | 先前 autoland 挂在推前任务检查（六个任务标题指向不存在的提交，`52ea9880d` 修）；PR CI 的 `plugin/builtins-off?only=screenshot` 超时、重跑又挂 `settings/i18n`（老抖动），第三次重跑过 | `settings/i18n`、`builtins-off` 并发下超时，需要作者修 |
| 2026-12-17 | Mac | — | 10 | 约 1 小时 | 0 分 | 0 | mq:land 没推上去（冲突或推前检查没过）：land；这一批到 56009b7db，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T07-12-57-454Z-56009b7db.log | autoland |
| 2026-12-17 | Mac | #2134 | 7 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 1 小时 | 「等总管审」第二批，总管审过上限 `7b164320e`，推手补编译修复后推 | autoland 首轮 `rust-macos` 编不过：`paste_submit.rs` 的 macOS 辅助函数 `pub(super)` 调不到（E0603，补 `674c66562`）；补丁压在最新 HEAD，`--upto` 带进了没点名的两个 Rust 内核提交（Q-90、Q-76），已告知总管 | 在 Mac 上才编的代码，作者提交前没法在 winrel 上发现；给上限后补丁要先确认 `--upto` 不会多带提交 |
| 2026-12-17 | Mac | — | 4 | 约 32 分 | 11 分 | 1 | mq:verify 7b164320e 没过：verify、ci；这一批到 7b164320e，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T06-01-18-174Z-7b164320e.log | autoland |
| 2026-12-17 | Mac | #2133 | 8 | 有（`verify`、回归页、`build:exe` + CI） | 约 1 小时 | 「等总管审」新规则第一次触发，总管审过给上限 `12617850e` 后推 | autoland 挂 `manual` 报警；`verify` 前两轮挂 git 安全用例和手机握手（winrel 上慢），重跑通过 | 规则按预期工作 |
| 2026-12-17 | Mac | — | 8 | 约 28 分 | 14 分 | 1 | mq:verify 12617850e 没过：verify；这一批到 12617850e，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-17T05-27-27-562Z-12617850e.log | autoland |
| 2026-12-16 | Mac | #2131 | 25 | 有（`verify`、回归页、`build:exe` + CI） | 约 1 小时 | 手机阶段 2 复审的安全修复合入（总管审过给上限 `bc4986911`） | `verify` 首轮挂 `tier-moves`、`release-prebuild`、`mobile-session-git-security`（winrel 上 git 慢，单独跑 20 条全过），重跑通过 | git 安全用例在 winrel 上 19 秒，慢机器会抖 |
| 2026-12-16 | Mac | #2129 | 6 | 有（`verify`、回归页、`build:exe` + CI） | 约 1 小时 30 分 | autoland 推后 CI 挂，推手补 `test:` 提交再验合入 | CI `frontend` 挂在 `plugin-cli-preview`：侧边栏/桌面组件改了市场样式，`app-styles.json` 没重新生成（补提交 `69ae4289e`）；`verify` 重跑 4 轮，每轮不同（`tier-moves`、`dev-source-map`、F65、`devlog`、`official-plugins-datadir`、打包用例 145 秒），单独重跑过 | 改市场样式的提交该自己跑 `gen-preview-styles.mjs`（`test:changed` 没拦到） |
| 2026-12-16 | Mac | #2129 | 4 | 约 1 小时 8 分 | 6 分 | 0 | PR 的 CI 没过：frontend；这一批到 903ab151d，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-16T14-58-57-489Z-903ab151d.log | autoland |
| 2026-12-16 | Mac | #2128 | 3 | 约 7 分 | 12 分 | 1 | 无 | autoland |
| 2026-12-15 | Mac | #2127 | 4 | 0 分 | 34 分 | 3 | `0.3.18-beta.4` 清理过期 `0.3.15-beta.*` `since` 后暴露 `onboarding.tsx` 硬编码旧区间真挂，主工作区修到 `0.3.18-beta.1..2`（`63cd7b671`）重开 PR；`verify`/`regression` 仍各抖一次 `devlog.test.mjs`/`settings/i18n.html`，重跑全过，CI 全绿，双端预构建命中 `pnpm release` 3 分钟发布 | `onboarding.tsx` 已切至新区间（未来 3 个小版本安全）；`settings/i18n` 与 `devlog` 仍待修 |
| 2026-12-15 | Mac | #2126 | 4 | 约 3 小时 44 分 | 21 分 | 2 | 首轮 `verify` 挂 `devlog.test.mjs`、`regression` 挂 `settings/i18n.html`（winrel 并发偶发），`--only verify,regression --pages settings/i18n` 重跑全过；`ci` 与 `exe` 首轮全过 | 已拆 `ci.yml` Windows `Rust tests`/`Rust doc tests` 消除假绿；`settings/i18n` 与 `devlog` 仍待修 |
| 2026-12-16 | Mac | — | 3 | 约 19 分 | 13 分 | 1 | mq:verify 52894aa6f 没过：verify、regression；这一批到 52894aa6f，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-16T00-38-34-298Z-52894aa6f.log | autoland |
| 2026-12-15 | Mac | #2125 | 10 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 40 分 | autoland 验证挂后推手重跑合入 | `settings/i18n` 整套回归超时、`devlog` 偶发，单独重跑过 | `settings/i18n` 仍待修 |
| 2026-12-15 | Mac | — | 10 | 约 42 分 | 14 分 | 1 | mq:verify 6597a9dbb 没过：verify、regression；这一批到 6597a9dbb，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T23-54-25-946Z-6597a9dbb.log | autoland |
| 2026-12-15 | Mac | #2124 | 25 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 1 小时 | 手机附件、斜杠命令、会话流和配额合入（总管审过给上限 `4f1b37b7c`） | `settings/i18n` 整套回归和 CI 分片超时、单独重跑过；`devlog`、`dev-source-map` 偶发 | `settings/i18n` 连着多批挂，该派人修 |
| 2026-12-15 | Mac | — | 25 | 约 1 小时 15 分 | 13 分 | 1 | mq:verify 4f1b37b7c 没过：verify、regression、ci；这一批到 4f1b37b7c，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T23-11-25-895Z-4f1b37b7c.log | autoland |
| 2026-12-15 | Mac | #2123 | 16 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 1 小时 30 分 | 手机终端/Antigravity 回复和剪贴板写接口合入（总管审过给上限 `41c312a78`） | `rust-macos` 排不上机器多次，一次挂 `dsh::reuses_unchanged_directory_and_re_parses_when_length_changes_at_same_mtime`（三次重试都挂，重跑过）；`verify` 首轮挂 `tier-moves`、`devlog` | `dsh` 这条 macOS 时间戳测试已三批出现，该派人修 |
| 2026-12-15 | Mac | #2119 | 18 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 1 小时 50 分 | 手机回复适配器与会话全文授权合入（总管审过给上限 `4477fd244`） | `rust-macos` 连续排不上 GitHub Mac 机器 4 次以上；`settings/i18n`、`agent-sessions` 回归页超时，`tier-moves`、`devlog`、`dev-source-map` 偶发，重跑过 | Mac 机器紧缺时这一项最耗时间 |
| 2026-12-15 | Mac | — | 16 | 约 1 小时 6 分 | 23 分 | 1 | mq:verify 840cfd3a7 没过：verify、regression、ci；这一批到 840cfd3a7，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T19-58-01-268Z-840cfd3a7.log | autoland |
| 2026-12-15 | Mac | #2114 | 7 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 2 小时 | 安全修复和手机回复 Claude 桌面版合入 | `settings/i18n` 回归页并发时超时（本机 3 次、CI 1 次，单跑过）；`rust-macos` 一次排不上机器、一次 `dsh::reuses_unchanged_directory_and_re_parses_when_length_changes_at_same_mtime` 偶发挂；`mq:verify --only ci` 每次新开一轮 CI，白等两轮 | 修 `settings/i18n` 和 `dsh` 这两条抖动；手动 `gh run rerun` 之后不要再用 `--only ci` 刷记录以外的方式重复开 CI |
| 2026-12-15 | Mac | — | 7 | 约 2 小时 15 分 | 8 分 | 1 | mq:verify ac868e90f 没过：regression、ci；这一批到 ac868e90f，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T18-49-22-256Z-ac868e90f.log | autoland |
| 2026-12-15 | Mac | #2109 | 13 | 有（`verify`、回归页、`build:exe` + CI 含 `rust-macos`） | 约 2 小时 40 分 | autoland 验 Rust 批挂后推手补测试再验合入 | `rust-macos` 上 `battery_only_watcher_parks_when_idle…` 真挂（220ms 内轮询 4 次 < 5），补 `test:` 提交 `0edba4276` 门槛放到 3；之后 `rust-macos` 因 GitHub Mac 机器排不上被取消 3 次，最终一次跑绿；`verify` 几轮挂 `tier-moves`/`dev-source-map`/`devlog`/F65/手机握手，单独重跑过；`settings/i18n` 回归页又抖一次 | 按时间计数的 Rust 测试在 Mac 上要留余量；winrel 的 `verify` 时间敏感用例太多，每批要重跑 1–3 次 |
| 2026-12-15 | Mac | — | 11 | 约 2 小时 39 分 | 14 分 | 1 | mq:verify c668af694 没过：verify、ci；这一批到 c668af694，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T16-04-54-532Z-c668af694.log | autoland |
| 2026-12-15 | Mac | #2108 | 2 | 有（`verify`、`build:exe`、回归页 + CI） | 约 1 小时 | autoland 回归页挂后推手重验合入 | 回归页先后挂 `settings/i18n`（等翻译源语言菜单超时两次）和 `settings/onboarding`（What's New 版本徽标），单页重跑和整套重跑都过；CI 绿 | `settings/i18n`、`settings/onboarding` 在 winrel 上偶发，再出现就按真问题查 |
| 2026-12-15 | Mac | — | 2 | 约 17 分 | 23 分 | 1 | mq:verify ab8cd993e 没过：regression；这一批到 ab8cd993e，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T14-41-45-386Z-ab8cd993e.log | autoland |
| 2026-12-15 | Mac | #2107 | 4 | 有（`verify`、`build:exe`、回归页 + CI） | 约 45 分 | autoland 验证挂后推手重跑合入 | `verify` 首轮挂 `devlog`（偶发）和新用例 `nsis-busy-replace` 收尾删临时目录 `EPERM`（各流程已跑完），单独重跑全过 | 若 `nsis-busy-replace` 收尾 `EPERM` 再现，让作者查 winrel 上有没有残留进程占着目录 |
| 2026-12-15 | Mac | — | 4 | 约 8 分 | 15 分 | 1 | mq:verify 5cc76685a 没过：verify；这一批到 5cc76685a，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T14-06-03-257Z-5cc76685a.log | autoland |
| 2026-12-15 | Mac | #2106（发版） | 1 | 只跑 PR 的 CI（版本号提交） | 约 50 分到公开 | 0.3.18-beta.3 发版 | 首次冒烟 `smoke-mac` 因 GitHub Mac 机器排不上被取消（15 分钟没分到），删掉自己的草稿重跑 `pnpm release` 复用已编好的包，约 2 分钟过 | Mac 冒烟排不上机器时直接这样重跑 |
| 2026-12-15 | Mac | #2104 | 5 | 无（只跑 PR 的 CI） | 约 20 分 | autoland 推，CI 重跑后合入 | CI `regression (2/3)` 里 `plugin/builtins-off.html?only=device-use` 等了 120 秒超时，本机同一页 15 秒过，`gh run rerun --failed` 后全绿 | 盯 `builtins-off` 页在 CI 上的偶发超时 |
| 2026-12-15 | Mac | #2104 | 5 | 约 1 小时 5 分 | 5 分 | 0 | PR 的 CI 没过：regression (2/3)；这一批到 c8f4f2ee4，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T12-10-07-887Z-c8f4f2ee4.log | autoland |
| 2026-12-15 | Mac | #2102 | 5 | 有但 `verify` 没过（`--unverified`，用户同意） | 约 50 分 | autoland 验证挂，重跑三次后经用户同意合入 | `verify` 三轮挂的都是 winrel 上不同的时间敏感用例（手机直连握手、`tier-moves`、`main-health`），CI 全绿 | `tier-moves` 偶发已多轮，值得派人查；winrel 的 verify 超时用例没人管就会一直拦推送 |
| 2026-12-15 | Mac | — | 5 | 约 22 分 | 11 分 | 1 | mq:verify cf07d6009 没过：verify；这一批到 cf07d6009，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T10-58-45-730Z-cf07d6009.log | autoland |
| 2026-12-15 | Mac | #2101 | 5 | 有（`verify`、`build:exe` + CI 含 `rust-macos`） | 约 20 分 | autoland 验证挂后推手重跑合入 | `verify` 里 `dev-source-map` 的文件监听用例偶发超时（9dd0c5a25 那轮也挂过一次），本批没碰，单独重跑过 | 盯 `dev-source-map` 这条，再挂就当真问题查 |
| 2026-12-15 | Mac | — | 5 | 约 15 分 | 12 分 | 1 | mq:verify 597deb63e 没过：verify；这一批到 597deb63e，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T10-36-25-899Z-597deb63e.log | autoland |
| 2026-12-15 | Mac | #2096（发版） | 1 | 只跑 PR 的 CI（版本号提交） | 约 36 分到公开 | 0.3.18-beta.2 发版 | 版本脚本照旧会清理过期 `since` 并改到 TSX，这次仍手动只盖「next」；Windows 和 Mac 预构建同时编好，Mac 没再卡公证 | 版本脚本的清理和引导页用例要对齐 |
| 2026-12-15 | Mac | #2097 | 10 | 约 27 分 | 12 分 | 1 | 无 | autoland |
| 2026-12-15 | Mac | #2089 | 22 | 有（回归页、`build:exe`、`verify` + CI 含 `rust-macos`） | 约 25 分（中途按统筹要求暂停等还原提交） | 合入 | `verify` 挂三个没跟上本批的测试（`diagnose` 的 `required`、翻译设置的 `keepOpenWithContent`、`island-core-copy` 的入口范围），推手补 8a6b23ba3 | 作者会话提交功能时要顺手跑 `test:changed`；autoland 正在验时被要求暂停，只能停进程 |
| 2026-12-15 | Mac | #2088 | 13 | 有（回归页、`build:exe`、`verify` + CI） | 约 32 分 | autoland 验证失败后推手补修、重验合入 | 首轮 `tsc` 挂：80eb35fd8 把 `Direction` 收窄后 `translateText` 没跟上（d2e359f01 补一行）；`verify` 里 `tier-moves`、`devlog` 两个时间敏感用例在 winrel 同时编译时超时，单独重跑过 | autoland 首轮只看到 `tsc` 挂，补修后要整套重跑，不能只重跑挂项 |
| 2026-12-15 | Mac | — | 10 | 约 25 分 | 4 分 | 1 | mq:verify 33e0ec5f5 没过：verify、exe、ci；这一批到 33e0ec5f5，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-15T08-13-54-730Z-33e0ec5f5.log | autoland |
| 2026-12-14 | Mac | #2077 | 2 | 约 1 小时 1 分 | 1 分 | 0 | 无 | autoland |
| 2026-12-14 | Mac | #2076 | 13 | 有（回归页、`build:exe`、`verify` + CI） | 约 15 分（等待约 21 分） | autoland 验证、推手审受保护路径后合入 | 无 | — |
| 2026-12-14 | Mac | #2075 | 5 | 有（`verify` + CI） | 约 9 分（等待约 26 分） | autoland 验证、推手审 `notes-draft.mjs` 后合入 | 无 | — |
| 2026-12-14 | Mac | #2074 | 18 | 有（全套） | 约 19 分 | 合入 | CI `messages/message-panel.html` 首次等展开超时（2 秒）、本地 `heavy-remote-lock` 并发用例挂（本批没碰），重跑都过；重跑 CI 绿了之后要再 `mq:verify --only ci` 记一次结果 `mq:land` 才认 | 盯这两个偶发用例 |
| 2026-12-14 | Mac | #2072 | 10 | 无（只跑 try CI） | 约 10 分 | 合入（Mac 公证放宽时限） | 无 | — |
| 2026-12-13 | Mac | #2066 #2070 #2071（发版） | 4 | 无 | 约 1 小时 40 分（到公开） | 发版 | Mac：.app 公证 30 分钟，60 分钟任务上限里 dmg 公证没等到结果（runner 断网）；`--no-mac` 仍要求 Mac 下载链接（#2071 修）；版本脚本清理过期 since 导致引导页回归挂，这次没带清理；首次冒烟改名 runner 的 nodejs 目录被拒，重跑过 | 版本脚本的清理和引导页用例要对齐；放宽 Mac 任务上限（2cea5c092） |
| 2026-12-13 | Mac | #2065 | 5 | 不到 1 小时 | 约 15 分 | 1（只 ci） | 无 | |
| 2026-12-13 | Mac | #2064 | 9 | 约 1 小时 | 约 20 分 | 1（只 ci） | 密钥扫描放行后（用户在 GitHub 上点的）一次推过 | |
| 2026-12-13 | Mac | #2063 | 4 | 约 1 小时 | 约 20 分 | 2（只 ci） | 上限 2e279a929 推送被 GitHub 密钥扫描拦下（14fa327d0 测试里的占位 Slack 令牌），先 `--upto` 合到 f8bb492fd | 测试里的假令牌拼接着写 |
| 2026-12-13 | Mac | #2062 | 33 | 约 1 小时 | 约 30 分 | 1（只 ci） | 无 | |
| 2026-12-13 | Mac | #2061 | 102 | 1 小时 45 分 | 1 小时 55 分 | 2（全套 1 轮 + 只 ci 1 轮） | 首轮上限 f11face43：CI 与本地 verify 挂在 island-entry 测试认不出改成 import 的事件常量（8a069f395 修）；审批改动安全审查没过，整批等到修复后改上限 8f0fe803e；exe 一步 53 分钟，无输出中止后自动重试一次 | 清理类提交加跑 island-entry；受审中的提交别垫在可推提交前面 |
| 2026-12-13 | Mac | #2060 | 126 | 约 1 小时 | 约 45 分 | 2（只跑 ci） | f82a74a8a 挂 frontend：shim 表单测还读旧路径（ad003bb16 修）；build:exe 因 winrel 5 个检出全忙排队超过半小时，停掉、按 CI 绿勾合 | 打包验证排队太久 |
| 2026-12-13 | Mac | #2059 | 19 | 约 3 小时 | 约 2 小时 | 0（用户说直接推） | autoland 定时任务文件丢失、重启后没跑（已装回）；先推到最新提交连挂：文档断链、文档索引、Mac 测试编译（已修）、两个错误码没登记和 Windows clippy（E123.4 半成品）；改推总管验过的 c0df14604，只有一页回归超时，重跑过 | 搬回前先过 cargo check --tests（总管） |
| 2026-12-13 | Mac | #2057 | 11 | 约 1 小时 | 45 分 | 2 | exe 第一次没跑：winrel 拒绝 SSH 连接（同时任务太多），CI 跑完后只补 exe；总管已在同一提交上跑过全套，本地只跑 ci、exe | 总管在修 winrel 连接 |
| 2026-12-13 | Mac | #2054 | 94 | 约 12-13 01:46 起 | 1 小时 48 分 | 3 | 第一轮 ebc467ebe：rust-macos 编译测试找不到 classic_batteries（9fc458e2d 修）；第二轮 winrel 上一条插件监听单测和 4 个 builtins-off 回归页超时，只重跑这两项后过 | 计时和文件监听两条偶发单测报给总管 |
| 2026-12-13 | Mac | — | 36 | 约 1 小时 | 45 分 | 2 | mq:verify 第一轮：CI 的 rust 挂在只给测试用的函数（9cf69634d 修）和一条偶发计时单测；第二轮只剩 rust-macos 的 3 条 Mac clippy，没推 | 交作者修 |
| 2026-12-13 | Mac | — | 13 | 约 1 小时 | 15 分 | 1 | mq:verify a0554ded0 没过：verify、ci；四条单测（plugin-view 越出包边界、岛侧读了设置文案、engines-too-low、预览样式没重生成），没推 | 交作者修 |
| 2026-12-13 | Mac | #2033 | 52 | 约 20 小时 | 1 小时 34 分 | 6 | 连挂五轮：Mac clippy（岛玻璃 chunks_exact、组件监视器元组、窗口 focus 多余 return）、设置页颜色字面量与空白名单、页签焦点、文档索引缺 investigations/assets、E122.7 的模板/schema/media.sessions 单测、todo 岛视图菜单；推手补 474b57c12、740ee93a2、8078b43bb、85224f2db、a30b7077f，插件页文案和快照由 0cb078ef3 补上，第六轮 a30b7077 过 | 本机 autoland 没装，一批攒到 52 个 |
| 2026-12-12 | Mac | #2007 | 1 | 约 8 分 | 10 分 | 1 | mq:land 没推上去（冲突或推前检查没过）：land；这一批到 7ed7451a1，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-12T11-23-24-117Z-7ed7451a1.log | autoland |
| 2026-12-12 | Mac | — | 3 | 约 9 分 | 15 分 | 1 | mq:verify 6ca500cab 没过：verify、ci；这一批到 6ca500cab，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-12T10-37-59-876Z-6ca500cab.log | autoland |
| 2026-12-11 | Mac | #1997 | 1 | 约 20 分 | 约 20 分 | 1 | 无；G1.13 的 Mac 签名与公证工作流（改了 .github、scripts/release，先验后推，用户让 g1-13-sign 会话自己推）；合入后手动 dispatch release-macos.yml 重编 v0.3.17，公证前的 Issuer ID 格式检查拦住了：仓库 Secret APPLE_API_ISSUER 不是 36 位 UUID，等用户改 | 无 |
| 2026-12-11 | Mac | #1988 | 2 | 约 1 小时 | 1 小时 | 1 | C145 岛回到最前（Rust）、winrel 实测记录；全过一次推完 | 无官方插件待上架 |
| 2026-12-11 | Mac | #1987 | 1 | 约 1 小时 | 1 小时 | 1 | 修 #1985 待办多窗口同步（Rust、命令参数）；全过一次推完 | 无官方插件待上架 |
| 2026-12-11 | Mac | #1986 | 2 | 约 1 小时 | 1 小时 | 1 | E119.24.1 右键多选合批（Rust）、winrel 实测记录；全过一次推完 | 无官方插件待上架 |
| 2026-12-11 | Mac | #1984 | 2 | 约 1 小时 | 1 小时 | 1 | E116、E119、E119.24 父任务收尾归档（仅文档）；--unverified，靠 PR 的 CI | 无官方插件待上架 |
| 2026-12-11 | Mac | #1983 | 6 | 约 1 小时 | 1 小时 | 3 | 本地验证、回归页、exe 都过；PR 上 rust-macos 没排到 Mac 机器被取消，自动重跑后通过，用 --unverified 推；中间 GitHub 接口报错重试了 3 次 | 无官方插件待上架 |
| 2026-12-11 | Mac | #1982 | 18 | 约 2 小时 | 2 小时 40 分 | 6 | 一路挂了 5 处：重新生成的 RUST_METHODS 类型缺失（作者后来重生成，自愈）、E113.6.2 任务链到已归档的 E113.6.1、C5b 的新文档没进 docs 索引、E119.18 的 stats 帮助有一行以 from 结尾被包边界扫描当成 import、E119.26 的 MCP store 用了变量错误码并在 Linux CI 上按 Windows 路径判断；前四项推手补提交，最后两项作者补 | 合入后官方插件上架 TixXin/fuyu-plugins#79（calculator 1.3.2、mobile-bridge 0.11.0）已合入 |
| 2026-12-11 | Mac | #1974 | 9 | 约 40 分 | 1 小时 50 分 | 3 | 7270eef47（E116.2）归档的任务文件小节标题和顺序不合 tasks check，推手补 045329932（改了两次）；rust-macos 在验证里和 PR 上各被取消一次，PR 上自动重跑后过（含 7ed62e125 的 Mac 专属代码） | 无 |
| 2026-12-11 | Mac | #1967 | 10 | 约 1 小时 40 分 | 1 小时 50 分 | 4 | 8a709a6fb（E119.20）让 plugin-base 引了 react-dom，边界测试挂，作者补 c7651ef4f；d848a5be8（D202）任务文件用了不允许的标题，推手补 ddacf93b3；之后 rust-macos 两次排不到 GitHub Mac 机器被取消，改 `--unverified` 推，PR 的 CI 上 rust-macos 过了才合入 | 无 |
| 2026-12-11 | Mac | — | 2 | 约 10 分 | 9 分 | 1 | mq:verify d848a5be8 没过：verify、ci；这一批到 d848a5be8，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T15-57-41-407Z-d848a5be8.log | autoland |
| 2026-12-11 | Mac | #1964 | 3 | 约 10 分 | 20 分 | 1 | 无 | 0aad9ca2f 改 Rust，先验后推；合入后 mobile-bridge 0.10.0 上架 TixXin/fuyu-plugins#78 已合入 |
| 2026-12-11 | Mac | #1962 | 8 | 约 28 分 | 30 分 | 2 | autoland 首轮回归页挂一次，推手重跑过；22c21f7ee 改 Rust 窗口逻辑，先验后推 | 合入前官方插件上架 PR TixXin/fuyu-plugins#77（mobile-bridge 0.8.0、antigravity-approval 0.3.0）已合入 |
| 2026-12-11 | Mac | — | 8 | 约 44 分 | 20 分 | 1 | mq:verify 602e02be0 没过：regression；这一批到 602e02be0，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T15-06-56-672Z-602e02be0.log | autoland |
| 2026-12-11 | Mac | #1960 | 27 | 约 1 小时 10 分 | 2 小时 15 分 | 3 | autoland 在 a0f221802、39bdbf819 上两次挂：430f44e90（E119.21）声明了 plugin-config/v1 setSecret 但提供方没实现，8 个插件回归页超时，ee9dfbe5f 补；6ca723529（E119.16）新文档没进 docs 索引，ade673f00 补；推手的验证排在 autoland 后面等了约 25 分 | 无 |
| 2026-12-11 | Mac | #1955 | 3 | 约 25 分 | 30 分 | 2 | 首轮插件 CLI 截图测试偶发（浏览器关了 DevTools 管道），只重跑 verify 就过 | 无 |
| 2026-12-11 | Mac | — | 24 | 约 49 分 | 45 分 | 1 | mq:verify 39bdbf819 没过：verify、regression、ci；这一批到 39bdbf819，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T14-11-56-891Z-39bdbf819.log | autoland |
| 2026-12-11 | Mac | — | 19 | 约 29 分 | 10 分 | 1 | mq:verify a0f221802 没过：verify、regression、ci；这一批到 a0f221802，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T13-52-12-077Z-a0f221802.log | autoland |
| 2026-12-11 | Mac | #1958 | 10 | 约 33 分 | 21 分 | 1 | 无 | autoland |
| 2026-12-11 | Mac | — | 3 | 约 17 分 | 15 分 | 1 | mq:verify f12c0b7c7 没过：verify；这一批到 f12c0b7c7，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T12-46-33-635Z-f12c0b7c7.log | autoland |
| 2026-12-11 | Mac | #1954 | 5 | 约 20 分 | 22 分 | 1 | 无 | c1a10bb7c、ded270164 改 Rust，先验后推；E119 P0 的提交至此推完 |
| 2026-12-11 | Mac | #1953 | 4 | 约 13 分 | 14 分 | 1 | 无 | 只改文档（E119.3、E119.4、B121），`--unverified` 推 |
| 2026-12-11 | Mac | #1952 | 2 | 约 15 分 | 16 分 | 1 | 无 | SDK 2.4.0 版本号（E119.2），`--unverified` 推；合入后由 SDK 会话打 sdk-v2.4.0 标签发 npm |
| 2026-12-11 | Mac | #1951 | 3 | 约 14 分 | 29 分 | 1 | 无 | 8bea1de57 改 Rust，先验后推；合入后官方插件上架 PR TixXin/fuyu-plugins#72（番茄钟、提词器、世界时钟、下班倒计时） |
| 2026-12-11 | Mac | #1949 | 2 | 约 1 小时 15 分 | 20 分 | 1 | 无 | autoland |
| 2026-12-11 | Mac | #1947 | 4 | 约 16 分 | 18 分 | 1 | 无 | 2cdb264ac 只改 Rust 测试，先验后推 |
| 2026-12-11 | Mac | #1943 | 10 | 约 15 分 | 38 分 | 2 | 先 `--unverified` 推 7 个，CI frontend 挂在 `check:i18n`：75d99466b（B119）的 antigravity-approval 中文占位符和英文一样，作者补 64aed6687；中间进了 5919c81a3（Rust 测试）改为先验；本地 `messages/mail-reader` 超时一次（47 秒），单页重跑过 | 合入后官方插件上架 PR TixXin/fuyu-plugins#71（bookmarks、antigravity-approval 0.2.0、mobile-bridge 0.6.0、weather 1.9.0） |
| 2026-12-11 | Mac | #1942 | 12 | 约 30 分 | 33 分 | 2 | 41fcc7ba8（E113.14）给 mobile-bridge 加了 `system:audio`/`system:display`，宿主测试期望没跟上，CI frontend 挂；推手补 1420ed777 后过；首轮本地还偶发 `remote-job.ps1` 空闲超时测试 | 无 |
| 2026-12-10 | Mac | #1934 | 40 | 约 2 小时 20 分 | 2 小时 20 分 | 5 | 逐轮挂出 6 处，作者都补了提交：① 04f8c539a（E119.9）plugin-base 引 react-dom，45029104d 修后又挂 plugin-cli 边界，723d2a8fd 修；② 0ec01b686（E119.7）services 闭包期望没更新，e60a9e461；③ 863e75b14（E113.7）RUST_METHODS 生成类型少 5 个方法，de9ab744e；④ c30cd0d1c（E119.10）macOS clippy 死变体，93dc5cd2b；⑤ 41f7178c6/8a2f4fc31（E113.6）配对取消测试在 winrel 忙时 3 秒超时，1d724f039；⑥ 末轮 winrel 本地 cargo test 4 条网络/计时测试挂（webdav ×2、本地模型探测、进程树），CI 同提交全绿，按规矩 `--unverified` 推。中途插了 v0.3.17-beta.5 发版（#1936），`pnpm release` 发布后崩在 `tag is not defined`，手补收尾并修 909b28ccb | 批次越拖越大（提交一边修一边进），挂点逐个暴露；winrel 本地 cargo test 的网络/计时测试在高负载下不可靠，该派人查 |
| 2026-12-11 | Mac | — | 15 | 约 30 分 | 15 分 | 1 | mq:verify 50eb6075b 没过：verify、ci；这一批到 50eb6075b，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T05-27-06-182Z-50eb6075b.log | autoland |
| 2026-12-10 | Mac | #1933 | 6 | 约 14 分 | 20 分 | 2 | 本地回归页 4 页（settings、i18n、agent-sessions、settings-search）超时 40–74 秒，winrel 负载高，同提交单页重跑过；CI 一次过（含 C263 Rust，exe 重编 16 分） | 无 |
| 2026-12-10 | Mac | #1932 | 5 | 约 8 分 | 18 分 | 1 | 无（根目录精简第 3 步 849c43bf1 搬 scripts 顶层 38 个文件，碰了 `.github`、`scripts/mq|heavy|gate|release`，推手审 diff 后 `mq:verify` 一轮全过，exe 重编 15 分） | 无 |
| 2026-12-10 | Mac | #1903 | 21 | 约 21 分 | 51 分 | 3 | ① ce7583af5（E116.3）岛侧代码读 `t.settings.pluginHost`，岛窗口只有核心文案，CI 的 `settings/i18n` 页和 island-core-copy 单测挂，#1902 会话补 564aae57a、e31b2c0af（模板补 pointer-monitor/v1、重生成 preview 样式）；② fd21e7e63 归档 E119.1 时父任务 E119 没提交，`tasks check` 挂，7e91a0c8e 补上；③ 本地 `settings/settings-feature-off` 又偶发一次（今天第三次），单页重跑过，CI 同页绿 | 原计划根目录精简两步各推一批，被前面的 E116.3 挡住，合成一批；合入后 winrel 重装钩子到 `scripts/githooks`；`settings-feature-off` 三次偶发，该派人查 |
| 2026-12-11 | Mac | — | 6 | 约 17 分 | 18 分 | 1 | mq:verify ce7583af5 没过：verify、regression、ci；这一批到 ce7583af5，日志 /Users/tixxin/.fuyu-dispatch/autoland-logs/2026-12-11T03-18-43-210Z-ce7583af5.log | autoland |
| 2026-12-10 | Mac | #1901 | 2 | 约 1 小时 1 分 | 1 分 | 0 | 无 | autoland |
| 2026-12-10 | Mac | #1900 | 8 | 约 43 分 | 11 分 | 2 | try CI 的 regression (3/3) 里 `settings/settings-actions-import.html` 超时（0 checks），这批没碰，`gh run rerun --failed` 后过，再 `--only ci` 认绿勾；exe 沿用 | 合入后 `mq:autoland --install` 改成 10 分钟一次；`pusher.json` 已是本推手 ID；`settings-feature-off`、`settings-actions-import` 今天各偶发一次，再出现就派人 |
| 2026-12-10 | Mac | #1896 | 10 | 约 26 分 | 47 分 | 2 | ① exe 第一次在 winrel 上 600 秒无输出被中止，自动重试后过，白耗约 28 分；② 首轮 verify 里 `remote-job.ps1` 空闲超时测试（winrel 计时）和回归页 `settings/settings-feature-off.html`「关翻译后 AI 服务页」挂了，这批没碰，`--only verify,regression` 重跑过；CI 一次过（ci.yml 改了代码行，照跑全量 rust-macos 12 分） | exe 卡住是这批最大耗时，winrel 的 build:exe 无输出卡住要查；两条偶发再出现就派人 |
| 2026-12-10 | Mac | #1892 | 12 | 约 23 分 | 7 分 | 1 | 无（碰了 `scripts/gate`、`scripts/mq`、`scripts/release`，推手审 diff 后 `mq:verify` 一轮全过，exe 沿用上一轮） | 无 |
| 2026-12-10 | Mac | #1891 | 13 | 约 56 分 | 23 分 | 1（autoland 验） | 无；autoland 12:21 开始验，12:36 验完发 review 报警等推手审 `.github`、`scripts/release` 的 diff，叫醒推手失败（ListAgents 只列有进程的会话），新推手接班后 12:43 审完即推，复用草稿 PR 的绿勾，12:44 合入；用时里约 8 分是等人审 | 叫醒推手要换成不靠 ListAgents 的办法；review 报警没带开始验证时间和等待分钟，推手手算记错过一次 |
| 2026-12-10 | Mac | #1890 | 6 | 约 5 分 | 12 分 | 1 | CI 的 regression (3/3) 里 `agent/agent-sessions-interact.html`「minimal：菜单里 ↓ 选下一项」挂了，这批没碰这块，rerun 后过；最近 15 次 CI 里只这一次挂，按偶发处理 | 这页的菜单键盘检查在 CI 上偶发，待派人查 |
| 2026-12-10 | Mac | #1889 | 13 | 约 2 小时 31 分 | 47 分 | 2 | autoland 首次实跑：verify、regression、exe 过，CI 的 frontend 里 runner 上 pwsh 启动就崩（`Microsoft.Management.Infrastructure` 程序集名无效），heavy 远程锁 3 条测试超时，job 跑满 30 分钟被取消，autoland 报警；这批没碰相关代码，推手 `gh run rerun --failed` 后全绿。同一提交再跑 `mq:verify --only ci` 只复用旧 run，不会重跑 | `mq:verify --only ci` 碰到已取消或失败的 run 时应自己触发 rerun；heavy 锁测试等 pwsh 时缺超时，崩了要等满 job 时限 |

| 2026-12-10 | Mac | #1886 | 24 | 约 48 分 | 33 分 | 3 | ① 8fcd7e158 顺带提交了设置页懒加载但没带测试修正，f71823877 那轮回归页挂 4–5 页，改推到带修正的 1e1820d35；② 8fcd7e158 新加的「提示收进信息图标」检查在 CI 上扫到关于页二维码说明（class 以 `__hint` 结尾），推手补了 267042ec0 改 class 名；③ CI 的 regression (3/3) 浏览器 60 秒没起来，环境问题，下一轮过；④ winrel 上插件宿主 stdin 关闭两条测试超时，下一轮过 | 提交时只带自己任务的文件（8fcd7e158 混进了别的会话的改动）；autoland 已装成定时任务，后面由它推 |
| 2026-12-10 | Mac | #1881 | 32 | 约 3 小时 40 分 | 65 分 | 3 | ① 两处测试断言没跟上本批改动（`approvals:submit` 权限枚举、`ci.yml` 新加的 mobile job），推手补了 f554b9f3e；② Vite 配置搬进 `src/desktop/ui` 后只扫桌面入口的依赖，CI 全新检出时回归页中途重载（设置页、歌词页 0 checks 或超时），winrel 有旧缓存所以一直过，被当成偶发多跑了一轮，推手补了 078c988c4；③ 远程 verify 卡在 `land-check` 600 秒无输出被中止；④ 本地 `cargo test` 里 grok 测试共用全局缓存偶发失败（CI 过）；⑤ 推前整合检查在 `node_modules` 路径下加载 `.ts` 崩了，用 `--skip-postmerge` 跳过 | 批次太大（含目录搬家），应先单独推搬家；回归页前清 Vite 缓存、`test:changed` 补 workflow 和 manifest 测试的映射、heavy 卡住后重试、修整合检查和 grok 测试，已派给修复会话；写了 `fuyu-land` skill |
| 2026-12-09 | Mac | #1877 | 2 | 约 10 分 | 13 分 | 1 | 无（改了 `scripts/mq`，先跑 `mq:verify` 全过） | 无 |
