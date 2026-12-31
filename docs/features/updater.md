# 应用内更新

小岛在「设置 → 关于 → 概览」里检查新版本，发现更新后可以在应用内下载、安装并自动重启。更新的状态和偏好都在这一页；旧的「更新」页已并入关于页（页面 id `updates` 是 `about` 的别名，旧链接仍能打开）。

- **自动检查**（默认开）：岛屿启动 20 秒后检查一次，之后按「检查频率」（每 1 / 6 / 12 / 24 小时，默认 1；D18 之前默认 6，已保存的值不变）检查，从上次**成功**检查起算；退出期间错过的检查在下次启动 20 秒后补上。检查失败时按 1、5、15 分钟重试，再回到常规频率。只有主窗口调度（`features/updater/useBackgroundUpdateCheck.ts`，下次时间由 `checkSchedule.ts` 算出），离线时暂停，回到在线或窗口获得焦点时重算。发现新版本时，折叠条上出现一个黄色的"↑"角标，展开态右上角的设置按钮也出现小圆点，点任意一个都直接打开「关于 → 概览」。跳过的版本两处都不再提示。岛上这几样都由 updater 内置插件的 runner（`features/updater/plugin/runners.tsx`）挂上：后台检查、空闲安装，再贡献 `update.reminder` 提示和设置按钮的 `badge`，外壳只读贡献表。
- **跳过这个版本**：跳过后岛上不再提醒这个版本，「关于 → 概览」里仍可手动安装；更新的版本照常提醒。
- 打开「关于 → 概览」时也会检查一次；版本卡片下方显示上次成功检查的时间，以及下次检查、重试、离线、暂停（下载安装中）等状态。
- **更新提醒方式**：「仅岛上标记」（默认）或「岛上标记与系统通知」。系统通知是额外的提醒，岛上标记照常显示；同一通道的同一版本只通知一次（记在 `lastNotifiedKey`，切换通道后同一版本会再通知一次）。点通知打开关于页。没有正式安装的程序 Windows 可能不显示通知，这时关于页会说明，岛上标记不受影响。
- **自动更新**（D18）：「只提醒」「自动下载，手动安装」（默认）「自动下载，空闲时安装」。自动下载时主窗口在发现新版本后立刻下载（`updater_download`，下载时校验签名），按流量计费、漫游或超出流量上限的网络不下载，跳过的版本不下载，下载失败的版本这次运行里不再重试、仍可手动安装。下载好的安装包只在内存里，重启岛屿后要重新下载。下载好后关于页显示「已下载」和「立即安装」，点了直接安装，不再等进度条。
- **空闲时安装**：每 30 秒看一次，同时满足才安装：锁屏或 10 分钟没有键鼠操作；岛屿没有展开；没有 Agent 会话在运行或等你（安装会让岛屿重启，审批端口和提醒会中断）；前台没有全屏程序（`features/updater/useIslandAutoUpdate.ts`）。Windows 上安装器装完会重新打开岛屿；Mac 上 updater 只替换 .app，`updater_install` 装好后稍等 1.5 秒自己重启（G1.25）。关于页停在「正在重启」超过 15 秒（重启没发生）时改成「更新已装好，但小岛没有自动重启」，给「立即重启」按钮（`useRestartStalled.ts`，调 `restart_island`）。
- **诊断信息**：关于页的链接区先预览、再复制一段白名单文本（应用版本、系统版本与架构、更新通道、自动检查与频率、上次成功检查、更新状态），用于反馈问题；不含路径、账号等信息。
- 以上偏好存在 `fuyu-update-preferences`。
实现基于 Tauri 2 的 `tauri-plugin-updater`，所有更新包都用 minisign 签名，App 内置公钥校验，签名不符的包不会被安装。

## 更新通道

「关于 → 概览」的「更新通道」可选**稳定版**或**测试版（beta）**，保存在 `fuyu-update-channel`，只存本机：不随跨设备同步、设置备份和配置包走；界面按某个通道检查成功后（切换通道就是这样生效的），`updater_check` 把它记进本机的 `settings.json`，后台自动检查和下载按那里的值走；窗口打开时 `localStorage` 里明确存着通道的，也用 `updater_keep_channel` 对一次，不同才写，`settings.json` 缺失或损坏时过 5 秒（页面那时已重建它）再试一次（没选过的不发，不会被写死成某个通道；回退停写期间不发）（D254 起；之前是同步里默认关闭的可选组 `updateChannel`，旧配置里留着它时读入时丢掉）。没选过时，beta 版本的程序默认测试版（是用户特意装的），其他版本默认稳定版，所以**不主动选测试版的用户永远收不到 beta**：

- **稳定版**读 `plugins.updater.endpoints`：官网 `https://fuyu.tix.xin/api/update/stable/latest.json`（D63，2026-11-20 起）和 GitHub 直连的 `releases/latest/download/latest.json`，两边同时查、取版本高的；配置里那两个加速前缀的清单端点从 D254 起不再读（见下面「清单只认官方来源」）（见下面「检查与安装流程」）。GitHub 的 latest 永远不会是 Pre-release，而 beta 版都发成 Pre-release。0.3.0 及更早的客户端没有通道设置，也只读这里；0.3.12-beta.1 及更早的客户端只读 GitHub 的三个端点。
- **测试版**读官网的 `https://fuyu.tix.xin/api/update/beta/latest.json`（正式版和测试版里版本号最新的那个）和 GitHub 直连的 `releases/download/beta-channel/latest.json`（都由 `src/desktop/tauri/crates/fuyu-kernel/src/system/update/channel.rs` 从稳定端点换算：官网把结尾的 `/api/update/stable/latest.json` 换成 `/api/update/beta/latest.json`），全部取不到时再退回稳定版端点，所以 beta 清单缺失或下载失败时，测试版用户仍能收到正式版。`beta-channel` 是一个固定的 Pre-release，只放这份清单，**不要删除**。
- 每次 `pnpm release`（正式版和 beta 版都算）发布后会刷新 `beta-channel` 上的清单，除非它已经指向更新的版本。所以测试版用户也会收到正式版；从测试版切回稳定版不会降级，要等稳定版追上当前版本才收到更新。
- 官网的两份清单由官网数据库生成，`pnpm release` 在刷新 `beta-channel` 之后调官网仓库（默认 `../fuyu-desktop`，`FUYU_SITE_DIR` 可改）的 `pnpm releases:import <tag>`，从 GitHub 下载这一版、核对 SHA-256 后导入，再读回两个通道（`scripts/release/site-import.mjs`）。导入在公开后马上开始，和换本机程序、刷新 `beta-channel`、读回通道、issue 留言、分享图同时跑，最后才等它（D121.8）。失败时重试 3 次，仍不行就在最后报错、退出码 1，并给出手动导入的命令；`--no-site` 跳过。0.3.12-beta.3 及更早的客户端先读官网、读到就不再看 GitHub，漏导入时它们收不到这一版（0.3.12-beta.2、beta.3 就是这样漏的）；之后的客户端两边都查，官网落后时仍从 GitHub 拿到新版，但官网用户多、下载快，照样要导入。

版本号带 `-`（如 `0.3.1-beta.1`）就算 beta：`release.mjs` 会把它发成 Pre-release、不设为 latest，判断与比较在 `scripts/release/channel.mjs`。

## 更新日志（D54，2026-11-15 起）

关于页「版本」组下面有一组「更新日志」，列出不比当前版本新的各个版本，点开一行看那一版的更新说明，跟随界面语言（只显示「更新内容」/ What's New，开头的「关于这个版本」和下载部分不显示）。比当前版本新的由上面的「版本」组检查和显示。

- **说明从哪来**：构建时把仓库里的 `docs/releases/v*.md` 打包进前端（`features/updater/bundledReleases.ts`，`import.meta.glob` 原文导入，每份说明一个小文件，点开时才读），不联网，离线也能看；`docs/releases/README.md` 和草稿不算版本。所以发版时写好的说明随这一版一起装进去，以后改 GitHub Release 的正文不会反映到已安装的版本里。
- **日期**：构建时由 Vite 插件 `scripts/vite/release-dates.mjs` 写进虚拟模块 `virtual:fuyu-release-dates`：有 `vX.Y.Z` 标签的用标签日期，没有的（比如正在构建、还没打标签的这一版）用说明文件加进仓库的日期；浅克隆或没有 git 时不显示日期，所以发版用的 `release-windows.yml`、`release-macos.yml` 的 checkout 带 `fetch-depth: 0`（拉全部历史和标签）；本机构建在主工作区里编，本来就有完整历史。
- **测试版**：同一版本号的测试版收在正式版那一行里（「含 N 个测试版」），点开后上面一排按钮切换正式版和各测试版的说明；正式版还没发的测试版单独一行，标「测试版」。当前运行的版本标「当前」。先显示最近 5 个版本，「显示更早的 N 个版本」展开全部。
- 排序和分组在 `features/updater/releaseHistory.ts`（单测 `tests/unit/release/release-history.test.mjs`），界面在 `VersionHistory.tsx`，回归页 `tests/regression/release/version-history.html`。
- 注意：`src/desktop/ui/` 下如果有 `tsc -b` 留下的 `vite.config.js`，不带 `--config` 直接起 Vite 时会用它而不是 `vite.config.ts`，插件不生效，打开关于页会报 `virtual:fuyu-release-dates` 找不到；删掉它（已在 `.gitignore` 里）。

## 检查与安装流程

1. 设置页调用 `updater_check`（按通道选端点，`src/desktop/tauri/src/system/update_channel.rs`），端点分成官网和 GitHub 两组同时查：每组内按顺序尝试，第一个能取到清单的代表这一组（D254 起 GitHub 组只有直连）；两组都有结果时取版本高的，版本相同取官网的；一组连不上不算失败，两组都连不上才报错（`source_groups`、`pick_newest`）。
2. 清单里的 `version` 高于当前版本、并且通道收得下（稳定版通道不收带预发布段的版本号，如 `0.4.0-beta.1`）时，界面显示「发现新版本 vX.Y.Z」（`crates/fuyu-kernel/src/system/update/policy.rs` 的 `offered_on_channel`，作为 updater 插件的 `version_comparator`）。下载和安装前再核对一次版本比当前新；回到旧版只能走下面带确认的「版本回退」。
3. 点「下载并安装」后，先看签名的受信注释：升级时必须带 `version:` 且和清单的 `version` 一致（D254 起由代码强制，不看 `requireSignedVersion` 配置；发布时 `tauri signer sign` 要带 `--app-version`），不一致就不下载；再把安装包下载到本地临时目录，边下边用清单里的 `signature` 校验。安装包超过 300 MiB（`Content-Length` 或实际累计，`staged.rs` 的 `MAX_PACKAGE_BYTES`）就中止并删掉临时文件。
4. Windows 走 NSIS 安装模式 `passive`：显示安装进度条，装完由安装器拉起新版本，旧进程自动退出；macOS 由 updater 直接替换当前 `.app` 包（需对 `.app` 所在目录有写入权限，例如放在「应用程序」文件夹下），装完由 `updater_install` 稍等 1.5 秒后自动重启。从已公证的 Developer ID 版本继续更新时，辅助功能、屏幕录制、自动化等系统权限会跨版本保留。

便携版（`fuyu.exe` 旁边有 `fuyu-portable.txt`，见 [家目录](/docs/features/data-home.md)「便携模式」）照常检查（2026-12-03 起，D139），但不下载、不安装：更新包是安装程序，会装到别处、用回 `~\.fuyu`。发现新版本时按钮换成「下载便携版」，打开那个版本的 Release 页，下面写着退出浮屿、把新压缩包里的文件覆盖到程序文件夹；「自动下载或安装」那一项不显示。`updater_download`、`updater_install` 在便携版里直接拒绝，前端（`updaterController.ts` 的 `portable`）也不会调用。

检查与下载的状态由原生进程统一保存（`src/desktop/tauri/src/system/update_runtime.rs`），每次变化广播 `updater-state-changed`，岛屿和设置窗口看到的是同一份：设置窗口关掉不会中断检查或下载，两个窗口不会同时检查（后来的那个收到 `updater.busy`，界面不当作错误显示）。安装时带上界面当时显示的版本和通道，候选版本在此期间变了就拒绝（`updater.targetChanged`）。切换到 beta 通道时，只有检查成功才保存新通道。前端 `features/updater/updaterController.ts` 只镜像这份状态，按 `revision` 丢弃迟到的旧快照。

相关代码：

- `src/desktop/tauri/tauri.conf.json`：`plugins.updater`（端点、安装模式）
- `src/desktop/tauri/capabilities/default.json`：`updater:default` 权限
- `src/desktop/ui/features/updater/updaterController.ts`：检查 / 下载 / 安装状态机，跨页面存活
- `src/desktop/ui/features/updater/UpdatePanel.tsx`：设置页里的检查更新面板，只负责渲染
- `scripts/release/prepare-release-config.mjs`：构建发布包时写入公钥与签名开关
- `scripts/release/make-latest-json.mjs`：根据构建产物生成 `latest.json`
- `scripts/release/release.mjs`：一键构建 + 签名 + 生成清单 + 上传 Release
- `scripts/release/release-signing.mjs`：优先使用显式环境变量，否则读取本机签名配置，Windows 上通过 DPAPI、Mac 上从钥匙串解锁密码

## 升级前的备份（D58，2026-11-15 起）

`installUpdate`（设置里点「安装」和岛上空闲时自动安装都走它）在调 `updater_install` 之前先调 `update_backup_create`：前端交上 `localStorage` 里全部 `fuyu-*` key（去掉几个一次性的跨窗口请求，见 `lib/settings-backup/localSnapshot.ts`），原生侧连同家目录里的设置和数据文件拷到 `<家目录>/backups/pre-update-<当前版本>-<时间>/`，每个文件写完回读核对 sha256，全部对上才把临时目录改成正式名字，再删掉最旧的，只留 3 份；正等着恢复的，和版本回退选中的那一份不删（见下面「版本回退」）。拷哪些文件见 [data-storage.md](../architecture/data-storage.md)「升级前的备份」一行；凭据管理器 / 钥匙串从不读取。

- 后台自动安装和第一次同步前的备份从 `settings.json` 取设置。文件缺失、损坏或里面一个设置都没有时，备份里不放设置和它的改动时间（记在 `skipped`），恢复时设置保持当时的样子；文件在但读不出（被占住超过 0.3 秒）就算备份失败，不做一份空的顶替。
- 备份失败就不装，`commandError` 是 `updateBackup.failed`（带原因）。设置 → 关于的更新面板下面出现「不备份，仍然安装」；自动安装对这个版本不再重试，等用户手动处理。
- 设置 → 通用 → 「升级前的备份」列出每一份（从哪个版本升到哪个、时间、大小、文件数），点「恢复…」确认后：`update_backup_restore` 再核对一遍 sha256，把和现在不同的文件先写进 `backups/.tmp-restore/ready/` 并落盘（2026-12-22 起），磁盘写不下就报要多少空间、什么都不改，再在 `backups/restore-pending.json` 记下要恢复哪一份，把 `localStorage` 快照交回前端；前端写回快照（快照里没有的 `fuyu-*` key 删掉，一次性请求 key 不动；后台自动安装和第一次同步前做的备份只有设置，没有 `fuyu-settings-file-synced`，这时只换设置，每日小组件、迁移标记这些别的 key 留着；一个设置都没有的（做备份时 `settings.json` 缺失或损坏）连设置也留着，`lib/settings-backup/wholePage.ts`，2026-12-22 起，版本回退也一样），然后 `restart_island`；写回前先写 `fuyu-rollback-started`，到重启后都不存设置，做法同下面「版本回退」（2026-12-22 起），没能重启就把原来的放回去、取消这次恢复。写回前的那份页面数据同时存进 `backups/rollback-local-storage.json`，要换上去的那份存进 `backups/rollback-put-in-place.json`，见下面「页面数据跟着文件走」。新进程在 `setup` 一开始、各服务启动前把文件放回家目录（`system::update_backup::apply_pending_restore`，`update_backup/restore.rs`）：先补齐 `ready/` 里缺的，缺一个都不开始换；再逐个改名换上，改名不占新空间，所以磁盘写满时现有文件一个都没动。全部换完再删标记和 `.tmp-restore`。换第一个文件之前另写 `backups/restored.json`，跨设备同步见到它就先清掉各类别的底稿再同步，免得把旧内容当成新修改推出去，本机的功能开关不受影响（恢复中途失败也一样）。备份里没有的文件不删。
- 成对的一起换：换 `settings.json` 时先把 `settings-sync-meta.json` 挪到 `.tmp-restore/aside/`，换 `clipboard-history.db` 时先挪走 `-wal`，没换成就挪回来。
- **页面数据跟着文件走**（D284，2026-12-22 起）：重启后文件没恢复成时，`settings.json` 还是现在的，就把待恢复标记改名成 `backups/rollback-unfinished.json`，第一个打开的窗口用存下的那份换回页面数据，做法同「版本回退」；`settings.json` 已经是备份里的（别的文件没换成），页面也留在备份的样子。标记写下以后、重启之前打开的窗口照样不存设置。
- 有文件没换成时，把别的都换完后再统一试一遍；断电后续换时，重写某一份失败（不是磁盘满）不影响后面几份。
- 恢复到一半断电：标记还在，下次启动接着换，已经是备份内容的跳过（`backups/restore-progress.json` 记着试了几次、放完没有），已经开始换的（`.tmp-restore/begun`），这时磁盘又满也先把备齐的换完，再报缺哪几个；连着 3 次都没放完就放弃。放完了但标记删不掉时，靠这份记录不会再放第二遍。某个文件被别的程序占着换不了，跳过它把别的换完，岛上（或系统通知）提示「备份没有恢复完」并列出没换成的（最多三个名字）；磁盘空间不够、备份缺了或损坏也有提示。都不自动重试，用户可以在设置里再恢复一次。待恢复标记启动时读不出（被别的程序占住超过 0.3 秒），这次就算没恢复成，也不会等下次启动再恢复，免得盖掉中间的改动。Windows 上只有不允许删除共享的程序会占住文件，正常读文件的不会；Mac 上不会。
- 恢复只换数据，不换程序；需要连同程序一起退回旧版本时，用下面「版本回退」。
- 「升级后数据读不出」的提示：有备份、并且 `fuyu-settings` 解析不出对象，或者家目录里有比最新备份还新的 `plugins.broken-*.json` 时，「升级前的备份」那一组顶上提示可以恢复。别的数据文件（待办、剪贴板）读不出时各自怎么处理不变，这里还不提示。

## 版本回退

在「设置 → 关于 → 概览」的「更新设置」里，以及「关于 → 更新日志」中展开的近期旧版本说明里，可以把程序回退到旧版本：

- **可回退范围**：目标版本必须严格低于当前版本，且不低于 `0.3.11`（涵盖升级前备份恢复与插件平台第 3 版的兼容底线）。概览页优先识别最近一次升级前的备份并给出「一键回退到 vX.Y.Z」，也可切换选择最近 5 个构建或最近 2 个正式版；更新日志里对这些范围内的旧版本提供「回退到 vX.Y.Z」入口。
- **下载与验签**：由 `src/desktop/tauri/src/system/update_rollback.rs`（`updater_rollback_prepare`、`updater_rollback_install`）从 `releases/download/v<目标版本>/latest.json` 读取该版本的签名清单，走现有的 GitHub 下载镜像池与系统代理，通过 `tauri-plugin-updater` 的 `version_comparator` 精确匹配目标版本与当前平台包，并用同一内置公钥校验 minisign 签名。旧版本的签名里没有版本号，所以回退不要求签名带版本（带了就必须和目标一致）；回退的清单仍可走镜像，因为目标版本是用户自己选、确认过的，且受上面的范围限制。与升级共用 `update_runtime.rs` 的状态锁（`operation: "rollback"`）。清单逐个源读：一个源连不上、返回的不是清单或版本对不上，就换下一个；「没有这个版本」只听 GitHub 自己的回答，镜像说没有不算（C339）。
- **执行顺序与防反复升级**：先为当前版本打一份保护性数据备份，再下载并验签目标安装包；只有安装包验签通过后，才把当前版本自动写入 `skippedVersion`（避免重启后立刻被自动更新升回去，后续发布更新版本仍照常推送），如果用户勾选了「同时恢复升级前的数据备份」则把 `skippedVersion`（以及从测试版退回正式版时勾选的切回稳定版通道）合并进恢复快照后落盘 `restore-pending.json`，最后安装并重启。安装这一步失败时（比如磁盘满了写不出安装程序），把 `localStorage` 写回改动前的样子，并用 `update_backup_cancel_restore` 去掉待恢复标记，当前版本照原样继续用。待恢复标记去不掉时（重试约 0.3 秒后仍被占用），界面显示 `updateBackup.cancelFailed`。没勾恢复备份的回退，安装前也先去一次上次留下的标记，去不掉就停下；勾了切回稳定版的，同时用 `updater_keep_channel` 把 `settings.json` 里的通道改成稳定版，不然旧版的后台仍下载测试版，安装失败时改回原来的值（写不进去只记日志，不拦回退）。勾了恢复备份的，`settings.json` 会被备份整份换掉，改了没用，要等带这次修改的版本启动时对那一次；目标版本没有这次修改、备份里又存着测试版的，后台仍按测试版走，要在关于页再切一次。
- **先说清哪些设置会变**：确认框列出正在用、而旧版不认识的设置。退到 0.4.0 或更早时：截图历史「不保留」变回 7 天，发到聊天的「只推标题」不起作用，样式预设只显示前 6 个（0.3.x 一打开设置、0.4.0 测试版改动预设后，其余的就删掉）；退到 0.4.1-beta.1 或更早时，「AI 服务」里选的插件翻译引擎变回 DeepSeek；退到 0.4.1-beta.2 或更早时，还有「不当全屏」名单：升回来能补的写「不起作用」，补不回的（退到 0.4.1-beta.2，或 0.3.17 及更早）写明「会丢失」、要重新添加（B131，0.4.2-beta.1 起）；退到 0.4.2-beta.1 以前时，贴边隐藏里指定的软件不管开关和时机，一到前台就收起。没用到的不列；升回来会自动补回（B128），框里也写明，但勾了恢复旧备份、退到 0.3.18 以前或退到 0.4.1-beta.2 及以后的补不回，就不写（0.4.1-beta.2 起的版本保存设置时会重写副本，丢掉自己不认识的项）。只列着贴边隐藏这一项时例外：它有自己的副本，退到 0.4.1 也补得回。判断在 `features/updater/olderVersionSettings.ts`；以后加了旧版会改坏的设置，在这里补一条。
- **选中的备份不会被挤掉**：备份满 3 份时选最旧的一份回退，回退前的保护备份会让总数变成 4 份。选中的那份记在保护备份清单的 `keeps` 里，断电、取消安装后再试都还在，恢复成功后才清回 3 份。
- **跳过刚退掉的版本**：空闲自动安装前做的备份只有 `settings.json` 里的设置，没有 `fuyu-settings-file-synced`。回退时按这份设置补上它，旧版启动后才会保留 `localStorage` 里的 `skippedVersion`，不然会以备份里的 `settings.json` 为准，又自己升回去。指纹按目标版本当时的键清单算（0.4.0-beta.1 及更早还算 `fuyu-update-channel`）；以后从 `BACKUP_KEYS` 删键，要在 `features/updater/rollback.ts` 里补上从哪个版本起不算。
- **回退期间所有窗口都不存设置**：换上旧快照之前在 `localStorage` 写 `fuyu-rollback-started`，每个窗口的 `settingsClient` 看到它就不提交、也不写回，删掉以后以 `settings.json` 为准重新对一遍。不然岛窗口收到旧快照后补上默认值写回 `localStorage`，会把旧设置存进 `settings.json`、同步出去。
- **安装程序启动之后才失败**：Windows 上安装程序一拉起浮屿就退出，之后的失败页面收不到。所以待恢复标记里带着目标版本，启动时版本对不上就只删标记、不换数据，岛上（或系统通知）提示「没有回退到 X」，并把标记改名成 `backups/rollback-unfinished.json`（改名不占新空间，磁盘满时也记得住）；窗口打开时看到 `fuyu-rollback-started` 还在，就问 `update_backup_rollback_state`，用 `backups/rollback-local-storage.json`（换上旧快照前那一刻的 `localStorage`）换回来。发现没回退成的那次启动一定换回；之后再启动，版本不是当时那个，或者离点回退已过 24 小时的，记录改名成 `backups/rollback-outdated.json`，由第一个打开的窗口比一次（`lib/settings-backup/pageUntouched.ts`）：页面数据还是换上去的旧快照，说明没人用过，照样换回；不一样就过 0.3 秒再看一次（可能是别的窗口正在换回），还不一样就不动，提示可以从「升级前的备份」恢复；换上去的只有设置时，别的数据本来就没动过，不提示。拿来比的是 `rollback-put-in-place.json`，那份备份被清掉也能比。存下的页面数据读不出时，同样提示。比的时候不看设置（以 `settings.json` 为准）和浮屿自己记的（电量曲线、迁移标记这类）。安装在浮屿还开着时失败的，发事件 `update-rollback-failed`：设置窗口还在，由它自己写回；已经关掉的（关掉又重新打开的也算），还开着的窗口这样收尾并重新载入，岛等 1 秒、别的窗口等 3 秒，截图和贴图窗口不参加，免得丢了没保存的内容，同时提示「没有回退到 X」；一个窗口都没开，由下一个打开的窗口收尾。旧版本只读标记里的 `id`，照常恢复。
- **不恢复备份的回退没成时换回通道**：安装前 `updater_rollback_switch` 把原来的通道和跳过的版本记进 `backups/rollback-switched.json`，再改 `settings.json`。安装失败时当场换回；安装程序拉起后才取消的，下次启动、后台检查更新之前换回（`system/update_switched.rs`），不用开窗口。页面自己存的那份，由加载了更新模块的页面（岛、关于页）用 `updater_rollback_undo` 取来换回，写完用 `updater_rollback_undone` 确认才删记录，中间升级了也还在；记录当时删不掉的，用户改通道或跳过版本时再删一次，免得下次启动又换回去；`settings.json` 当时写不进去的，下次启动再试。启动时版本比原来的旧，或 `settings.json` 里的检查时间变了（说明旧版用过），就当回退成功，只删记录；版本更新、检查时间没变的，是取消安装后直接装了新版，也换回（2026-12-22 起）。旧版期间一次都没检查过更新、又装回原来那个版本或更新版本的，分不出来，会换回原来的通道。
- **受限形态**：便携版不自动覆盖，改为给出对应版本 Release 页的便携包下载链接；开发版照常展示回退入口以便预览，点击开始回退时提示开发版不支持应用内回退；商店版（MSIX）不显示应用内回退入口。

## 退回旧版再升回来（B128，2026-12-22 起）

旧版把设置按自己认识的内容整理后存回，不认识的值就没了。`settings.json` 顶层的 `newerValues` 存一份这样的值，升回来启动时补一次（`settings_file/newer_values.rs`，排在恢复备份之后、内核和窗口起来之前）。

| 值 | 旧版怎么丢的 | 补回的条件 |
|---|---|---|
| 截图历史「不保留」 | 岛一启动就改成 7 天 | 现在正好是 7 天，或没有这个字段 |
| 推送「只推标题」 | 打开通知中心设置就没了 | 现在没有这个字段 |
| 桌面卡片的 iOS 样式 | 开关一次桌面组件就没了 | 同一张卡还在、没有样式，材质、透明度、模糊都没动过 |
| 第 7 个以后的外观方案，和被新存的挤掉的第 6 个 | 删、改名、新存任一个时被裁掉 | 旧版留下的里没有它们，剩下的不多于 6 个；接在后面，保持原来的先后 |
| 「不当全屏」名单（`fuyu-settings` 的 `notFullscreenApps`） | 0.4.1-beta.1 和更早的版本不认识这个字段，改任何一项岛屿设置就没了 | `fuyu-settings` 还在，但没有这个字段；字段在就不动，空名单也算 |
| 贴边隐藏里指定的软件的开关（`appAutoTuck`）、每个软件的「只在全屏、最大化时」（`onlyWhenFilled`）、选「从不」前的场景（`tuckScenesKept`） | 0.4.2-beta.1 以前的版本不认识这些字段，改任何一项岛屿设置就没了 | 字段不在才补；软件按进程名对，名单里没有了的不加回去，场景补了不提醒 |
| 翻译用的插件引擎（`fuyu-translation-settings` 的 `provider`），插件引擎的模型和停用 | 0.4.1-beta.1 和更早的版本不认识插件引擎的 id，打开翻译窗口、岛内翻译页或「AI 服务」设置就改成 DeepSeek；停用着的 DeepSeek 也跟着启用 | `provider` 现在正好是 DeepSeek；模型和停用只把没了的加回去。装着并开着的插件里没有一个提供翻译引擎时，都不补。「按用途指定」里翻译选的插件引擎旧版不动，问答与改写、看图本来就不能选插件引擎 |

- **贴边隐藏的选择另存一份**（D292）：`newerTuckChoices` 和 `newerValues` 并排放在顶层，各记各的 `exportedAt`，各自判断旧版写过没有，也各记各的 `putBack`（B131）；补回、确认、留到下次再补的规则和 `newerValues` 一样。0.4.1-beta.2 起的版本会重写 `newerValues`，放在那里面退到 0.4.1 就没了；以后再加旧版会丢的字段，也要另放一个顶层字段。
- **怎么认出旧版写过**：新版每次写都让 `newerValues.exportedAt` 等于文件的 `exportedAt`；旧版写时只改后者、别的顶层字段原样留着（0.3.19 到 0.4.1-beta.1 都是）。后者更晚才补。拿设置备份或旧版的 `settings.json` 覆盖时没有这个字段，手动改文件时时间没变，都不补。
- **只补这台电脑丢的**：开着同步时看是谁改的，别的电脑改的 7 天、删的方案（改动时间里的设备不是本机）不补，由同步那一层判断；删除记录过了 90 天已经清掉的也不补。没开同步时不看。开没开同步看应用数据目录的 `sync-config.json`，不在家目录里。
- **上次跑的是不是旧版**：升级前的自动备份记着从哪个版本升到哪个版本。副本之后的备份里有升到当前版本的一份、而且一个旧版都没有时，说明只跑过 0.4.1-beta.1 及以后的版本，那里的改动是用户自己选的，不补。手动装安装包没有这份备份，分不清，照旧版处理；手动装旧版、再手动装 0.4.1-beta.1、最后用应用内更新升上来时看不到旧版，丢的不补。「不当全屏」名单和插件引擎不看这一条：0.4.1-beta.1 也会改掉它们，认识它们的版本保存时会一起更新副本。
- **分不清的**：在旧版里真的选了 7 天，仍改回「不保留」；在旧版里删掉第 6 个方案又新存一个、或全删后又存满 6 个，删掉的第 6 个会回来；在旧版里恢复过默认设置，「不当全屏」名单也会回来；在旧版里真的选了 DeepSeek，仍改回插件引擎。
- **和同步一致**：方案用 `sync/older_versions.rs` 的同一个判断；补回的改动时间是旧版那次改动的下一格（「只推标题」用原来的时间），和别的电脑回写的一样，不会来回改，别处更晚的改动照样赢。补回的方案内容是退回前的，`settings-sync-meta.json` 的 `records.fuyu-setting-presets.putBack` 记着它原来的时间；同步时别处有更晚的内容（例如改过名）就用那份，本机再改过后不再看它。插件引擎没有这一步：本机退回旧版期间，别的电脑换成了另一个插件引擎，之后本机的旧版又改成 DeepSeek，升回来补的是退回前的那个，会盖掉别的电脑换的；模型和停用也一样。
- **插件还在不在**：看 `plugins-v3/plugins.yml` 里开着的插件，清单或宿主代码里提到 `translator.engines` / `translatorEngines` 的算提供翻译引擎（`settings_file/engine_plugins.rs`）。引擎属于哪个插件要插件跑起来才知道，所以还装着别的翻译插件时分不清，仍会改回；名单读不懂、开发版插件放在别处时也照补。
- **副本里还没有的项**：新版本多存了一项时，升级后第一次启动就把副本补全，不等下次改设置。
- **补不成**（磁盘满、只读）时照常启动、不提醒，副本留着，下次启动再试。
- **先补、后确认**（B131，0.4.2-beta.1 起）：启动时写回值，副本原样留着，另在里面记 `putBack`（这次补了哪几项）。第一个窗口对齐完 `settings.json`、把启动时的改动也存好后，调 `update_backup_confirm_put_back` 核对：都还在，副本才按现在的设置重写，并发提醒；不在的不提醒，副本留着，下次启动再补（这时名单是空的、「只推标题」是关的也算丢了）。确认之前用户看到补回的值又自己去掉、或别的电脑同步来更晚的改动，就从副本里去掉那一项，不再补。没有窗口打开时一直等到有窗口打开。
- **页面补齐的默认值不算改动**（B131）：岛先用页面存的旧设置显示、再读文件，页面读到缺字段的设置会补上默认值整份存回。提交时用 `tidied` 标出这些字段（`lib/settings-backup/settingTidying.ts` 登记每个键怎么补齐），文件里已经是别的值时不采用。之前没有这一步，刚补回的名单约 4 秒后被空名单盖掉。登记了 `fuyu-settings`、`fuyu-agent-push`、`fuyu-screenshot-settings`、`fuyu-translation-settings`；以后往副本里加别的键的字段，也要登记。
- **提醒**：确认留住了才说一次，写明改回了什么。改回了插件引擎时加一句：翻译已换回原来的引擎，想用别的去「设置 › AI 服务」改。补了「不保留」时按钮「清理旧截图」（岛上和系统通知一样）打开截图设置并问要不要删旧截图（设置定位 `screenshotHistory`），不自动删。
- **补不了的**：从 0.4.1-beta.1 直接退回旧版（它没有副本）；换掉插件引擎后先升到 0.4.1-beta.2、再升到以后的版本，引擎留在 DeepSeek，也不提醒（beta.2 存设置时把副本里的 `pluginEngines` 去掉）；退回到 0.4.1-beta.2 再改过设置，副本被它重写，「不当全屏」名单补不回（退回确认框写明会丢失）；退回到 0.3.11 到 0.3.17（那时由页面写整份文件，不认识的字段不保留）；退回时恢复了没有副本的旧备份，或 `settings.json` 坏了重建。恢复的备份里带着副本、又是旧版写的，照样会补。
- 副本让文件超过 4 MB 时不存副本，设置照常存。导出的设置备份、配置包和跨设备同步都只取 `keys`，不带副本；升级前的备份带整个文件。

## 网络、代理与镜像

GitHub 的 `github.com` 在国内经常连不上（`api.github.com` 往往还能通），所以检查更新做了两层兜底：

- **多端点**：`tauri.conf.json` 里先配官网 `fuyu.tix.xin` 的接口（D63），再配 GitHub 直连和两个公共加速前缀，官网和 GitHub 两组同时查、取版本高的，组内按顺序尝试、任一成功即代表这一组。
- **清单只认官方来源**（D254）：清单决定装哪个版本，所以只从官网和 GitHub 直连读；配置里带加速前缀的端点去掉前缀、和直连合并（`policy.rs` 的 `manifest_endpoints`），用户的镜像设置也不用于清单。镜像只用于下载安装包，下回来照样验签。GitHub 直连不通时由官网兜底；两边都不通就报检查失败。**不白等**（C338，`channel.rs` 的 `newest_answer`）：官网给出新版本后，GitHub 最多再等 3 秒；其他情况都等两边答完或到原来的时限（20 秒），手动和后台检查一样，所以「已是最新」不会在 GitHub 还没答时就说出来。两边都答了取版本高的，版本相同取官网的。一边报错不缩短另一边的时间。**已下好的更新不轻易丢**（`runtime.rs` 的 `complete_check`）：有一边没答或报错时，查到「已是最新」或更低的版本都保留同一通道里已经下好的安装包，仍显示「已下载」；两边都答了，或查到更高的版本，才换掉。官网清单和 GitHub 上的 `latest.json` 格式相同，安装包地址是 `https://fuyu.tix.xin/files/<哈希>/<文件名>`，签名和 GitHub 上的是同一份。面板失败时会显示「原因：…」方便判断是网络问题还是清单缺失。
- **安装包换源**（D57）：清单里的安装包地址只有一个（默认 GitHub 直连）。下载失败时（连不上、超时、返回错误状态或签名对不上），`system/update_channel.rs` 把地址依次套上镜像池里的前缀（`system/download_mirrors/config.rs` 的 `MIRROR_PREFIXES`，有测试保证 `tauri.conf.json` 里的镜像都在池里）重下，默认顺序是「直连 → gh-proxy.org → gh-proxy.com → hk.gh-proxy.org → ghproxy.net」。官网清单里的安装包在 `fuyu.tix.xin` 上，只直连、不套前缀，下载源显示为 `fuyu.tix.xin`；它下载失败就报错，不会再换到 GitHub（清单是哪个端点给的，安装包就从哪里下）。**没动静就同时试**（C338，`download_mirrors/race.rs`）：2 秒没有响应头也没有新数据就再问下一个源，同时最多 3 个；谁先给满 64 KB 就只从谁下载，其余中止，所以不会同时下两份，也只有这一个源写临时文件、报进度。它中途断了或验签不过，再从剩下的源接着试；被中止的 GitHub 直连每次都会再轮到，镜像只再试一次。不满 64 KB 就结束的内容先在内存里验签，通过了才算抢到，镜像给的错误网页挤不掉正在连的 GitHub。写盘失败就停，不换源。**选定的源太慢会换**（C344）：每 15 秒算一次平均速度，低于 100 KB/秒、又还有没试过的源就放弃它，被挤掉的 GitHub 排最前，这时多等到 6 秒没动静才再问别的；没试过的都试过或连不上，就回到量到最快的那个下完，之后不再因为慢换源。算速度时最近 5 秒一点数据都没来的，当作断网、不算慢：不换源，网回来接着下，满 30 秒没数据才按读超时处理。还没满 64 KB 时，头 2 秒以后平均不到 100 KB/秒的零星数据也算没动静。换源（包括中途断开）时已写进临时文件的部分留着，下一个源用 `Range` 接着下；它不支持就从头传，已有的那段跳过不写。接上的整包验签不过，就删掉、从同一个源重下一次。数值怎么量的见任务 C344。设置里固定了源或关了加速时不同时试，还是一个失败了再换下一个。语音模型和 InfLink-rs 用同一套规则（InfLink-rs 收在内存里、不能接着下，所以选定源后不因为慢换）。每个源下回来的都是同一个文件，都用内置公钥验同一份 minisign 签名，换源不放松校验。每个源连接超时 10 秒、30 秒没收到数据算卡住（`configure_client` 设到 updater 插件的 HTTP 客户端上），每个源从开始请求起最多 10 分钟，换源后重新算。正在用 / 最后成功的源写进更新状态快照的 `downloadSource`（如 `"GitHub"`、`"gh-proxy.org"`），关于页的更新面板在下载中、待安装、安装中和装完时显示「本次下载源」。
- **InfLink-rs 和插件市场**：网易云插件 InfLink-rs 的一键安装（`lyrics/inflink.rs`，D53）和第 3 版插件市场的索引、插件包共用同一组国内加速镜像（`system/download_mirrors.rs`）；主题列表没有签名，不走这些镜像，只从 GitHub 官方地址读（C340），两个都连不上时读官网 `https://fuyu.tix.xin/lists/themes.json`（C345）。GitHub 地址（`github.com`、`raw.githubusercontent.com` 等）按同样顺序重试，它们有签名或 SHA-256，没动静时同时试（C338）；sha256 / 签名校验不变，镜像返回的文件对不上就换下一个源。`api.github.com` 不走前缀（公共前缀不代理它），InfLink-rs 查最新版本失败时直接报「连不上 GitHub（api.github.com）」。
- **系统代理**：`updater_check` 每次检查时在 Rust 里读代理（`src/desktop/tauri/src/system/updater.rs` 的 `get_updater_proxy`），先看「设置 → 通用 → 网络代理」里的模式；默认「跟随系统」时依次读 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` 环境变量和系统代理（Windows 走 WinHTTP / `Internet Settings\ProxyServer`，macOS 走 `/usr/sbin/scutil --proxy`，支持手动代理、PAC / WPAD 与例外列表），设到这次检查上，下载和安装沿用。开了 Clash 之类的系统代理时，更新自动走代理。代理地址里可能写着账号密码，所以只在 Rust 里用，不交给窗口（E36.3.13，2026-11-15 起；之前前端启动时取一次再传回 `updater_check`）；地址解析不了时报 `net.proxy`，错误里也不带地址。歌词、日历、cc-connect 和换源下载用同一个代理（`reqwest_proxy()`），报错方式一样。

清单同时提供 Windows（`windows-x86_64-nsis` 与 `windows-x86_64-msi`，通用 `windows-x86_64` 入口保留为 NSIS 回退）与 macOS（`darwin-aarch64` 与 `darwin-aarch64-app`，指向 Apple 芯片的 `.app.tar.gz`），客户端按当前平台和安装格式选择对应包。

清单里的下载地址由 `scripts/release/make-latest-json.mjs --base-url` 决定：

```powershell
# 默认：直连 GitHub，海外用户最稳
node scripts/release/make-latest-json.mjs

# 国内分发：安装包也走加速前缀（清单里额外的那两个端点会返回同一份清单）
node scripts/release/make-latest-json.mjs --base-url "https://gh-proxy.org/https://github.com/<owner>/<repo>/releases/download/v0.2.12"
```

公共加速前缀是第三方服务，可用性不由本项目保证，所以官网 `fuyu.tix.xin` 另放了一份（D63，见下面「官网镜像」）；要换成别的对象存储或 CDN，把地址填进 `--base-url` 即可，代码无需改动。
镜像或自建分发要改清单地址时，也可以用环境变量 `TAURI_UPDATER_ENDPOINTS`（逗号或换行分隔）在构建时整组替换端点。

### 官网镜像（D63）

- **地址**：清单是 `https://fuyu.tix.xin/api/update/stable/latest.json` 和 `/api/update/beta/latest.json`，安装包是 `https://fuyu.tix.xin/files/<内容哈希>/<文件名>`。文件按内容哈希放、永不覆盖，响应带 `cache-control: public, immutable, max-age=31536000`。
- **怎么传上去**：不是从本机上传安装包。`pnpm release` 公开 GitHub Release 后，调官网仓库（默认 `../fuyu-desktop`，`FUYU_SITE_DIR` 可改）的 `pnpm releases:import <tag>`：从 GitHub 下载这一版、核对 SHA-256，经 SSH 放到服务器再由 `fuyu-site-api` 容器导入数据库，清单随之更新（流程见上面「更新通道」和 `fuyu-desktop/scripts/import-release.mjs`，需要它的 `.env.deploy`）。导入失败重试 3 次，仍失败只在最后报错并给出手动命令，不影响 GitHub 那边已发好的版本；漏了就手动跑那条命令补，再读一次两个通道的清单确认。
- **服务器和带宽**：源站是机房服务器上的 `fuyu-site` 容器（1Panel / OpenResty，数据在 `/data/fuyu-site/files/`），前面是腾讯云 EdgeOne CDN。安装包第一次被下载后由 CDN 缓存，之后的请求不回源（响应头 `eo-cache-status: HIT`），所以源站上行带宽只在新版刚发布、各节点首次回源时用到。2026-11-25 在国内家宽实测：14.5 MB 的 Windows 安装包命中 CDN 时约 1.8 MB/s，8 秒下完。源站的上行带宽没有单独测，新版发布后短时间大量回源时可能变慢；客户端同时查 GitHub 组，官网慢不会让人收不到更新，但已经选了官网清单的那次下载不会换到 GitHub。

## 签名密钥

更新包必须用私钥签名，App 用内置的公钥验证。**私钥不进仓库**，只在持有它的人的电脑上：仓库管理员 TixXin 的 Windows 和 Mac，以及协作者 ShengLin1001（2026-11-15 起，用户定）。持有私钥的人都能发版，发版前互相说一声。

`tauri.conf.json` 的 `plugins.updater.pubkey` 里直接写着本仓库（TixXin/fuyu）的更新公钥。公钥本身不是秘密，写进仓库后，本地 `pnpm tauri build`、`pnpm tauri dev` 出来的程序也能检查和安装本仓库发布的更新。这个字段在插件配置里是必填项（没有默认值），删掉整个键会让应用在启动阶段报 `missing field \`pubkey\`` 并直接退出；改成空串不会影响启动，面板会显示「这里不能应用内更新」并禁用更新入口。别人 fork 本仓库做自己的发布线时，应把它换成自己的公钥或清空。

发布构建仍通过 `TAURI_UPDATER_PUBKEY` 传入公钥，`prepare-release-config.mjs` 会核对它和 `tauri.conf.json` 里的公钥一致，不一致就中止：用别的私钥签名的更新包，已装的 App 都会拒绝安装。

```powershell
# 只需在第一次启用应用内更新前生成一次
pnpm tauri signer generate -w $env:USERPROFILE\.tauri\fuyu\updater.key
```

生成后同目录会有 `updater.key`（私钥）和 `updater.key.pub`（公钥）：

- 私钥：自己保管，放在密码管理器或发布机器的 `%USERPROFILE%\.tauri\fuyu\` 下，不要提交、不要外传。
- 公钥：写进 `tauri.conf.json` 的 `plugins.updater.pubkey`，发布构建时也通过 `TAURI_UPDATER_PUBKEY` 传入并核对。

**私钥一旦丢失，已装上的旧版本就收不到更新**，只能让用户手动重装；换新密钥同样会让旧客户端拒绝新包。所以第一条发布线尽量只生成一次密钥，换机器时把私钥文件拷过去，不要重新生成。

普通 `pnpm tauri build` 带着公钥、能检查更新，但不产出签名包，任何机器都能直接编出来自测；只有发布构建（`pnpm release`）才要求私钥。

### Windows 本机自动读取

已配置的发布机器运行 `pnpm release` 即可，无需每次复制密钥内容或设置环境变量。本机配置路径为 `%USERPROFILE%\.tauri\fuyu\release.json`（这个目录不存在时读改名前的旧目录，两个插件签名私钥也一样，见 [改名兼容](../architecture/contracts.md#改名兼容d17)），格式如下（路径应为实际绝对路径）：

```json
{
  "schemaVersion": 1,
  "privateKeyPath": "C:\\Users\\<user>\\.tauri\\fuyu\\updater.key",
  "publicKeyPath": "C:\\Users\\<user>\\.tauri\\fuyu\\updater.key.pub",
  "passwordFile": "C:\\Users\\<user>\\.tauri\\fuyu\\password.dpapi"
}
```

私钥本身带密码；`password.dpapi` 是通过 `ConvertFrom-SecureString` 生成的 Windows 当前用户加密密码。密钥目录应只授予维护者账号访问。文件均位于仓库外，不能提交到 Git。可用 `FUYU_SIGNING_CONFIG` 指定其他本机配置路径（改名前的旧变量名也认）。把改名前的旧目录整个改名成 `fuyu` 时，同时改 `release.json` 里的三个路径；`password.dpapi` 只认 Windows 账户，不认路径，挪过去照样能解开。

更换 Windows 用户或重装系统后，原 DPAPI 密码文件无法解密。恢复时使用受保护备份中的私钥及恢复密码重新创建 DPAPI 密码文件；同一条发布线继续使用原密钥，不重新生成。恢复密码与私钥都属于敏感文件。

### Mac 本机自动读取

Mac 上的 `~/.tauri/fuyu/release.json` 不写 `passwordFile`，改写 `keychainService`，密码放在登录钥匙串里，`pnpm release` 用 `security find-generic-password -s <服务名> -w` 读出：

```json
{
  "schemaVersion": 1,
  "privateKeyPath": "/Users/<user>/.tauri/fuyu/updater.key",
  "publicKeyPath": "/Users/<user>/.tauri/fuyu/updater.key.pub",
  "keychainService": "fuyu-updater-signing"
}
```

从 Windows 那台拷私钥过来时，私钥和公钥文件放进 `~/.tauri/fuyu/`（私钥 `chmod 600`），密码用 `security add-generic-password -U -a fuyu-release -s fuyu-updater-signing -w` 存进钥匙串，不留明文文件。2026-11-14 在 Mac 上配好后，用这套配置走 `signUpdate` 签过一个测试文件，签名的 key id 和 `tauri.conf.json` 里的公钥一致。

显式提供公钥或私钥时，脚本不会混入本机的另一套密钥，CI 仍需完整提供下面三项环境变量。

## 发布一个可自动更新的版本

1. 改版本号并起草发布说明，在主工作区运行：

   ```powershell
   pnpm release:version 0.3.4          # 测试版写 0.3.4-beta.1
   ```

   它一次改好四处版本号（`package.json`、`src/desktop/tauri/tauri.conf.json`、`src/desktop/tauri/Cargo.toml`，以及 `src/desktop/tauri/Cargo.lock` 里岛屿自己那一项），先确认新版本号比已发布的都新，并把 `searchIndex.json` / `whatsNewIndex.json` 中的 `since: "next"` 盖成当前版本号、清理索引中过期的旧 `since`（不改 `.tsx` 等源码文件，避免与 `pnpm release:open` 禁止版本号提交改代码文件的规则冲突；若源码里还有显式 `since="next"` 会直接报错退出不改文件，由发版人在发版目录先跑 `pnpm settings:prune-since <版本号>` 并单独提交 `chore(settings): stamp since="<版本号>"` 后再重跑 `release:version`；源码里只剩过期旧版本 `since` 时不拦发版，可在普通提交里带版本号清理）。`docs/releases/v<版本号>.md` 还不存在时，它会写一份草稿：测试版或正式版固定的开头和下载说明，再加上一条注释，列出上一个版本以来面向用户的 feat / fix / perf 提交。测试版从上一个任意版本算起，正式版从上一个正式版算起，所以正式版的说明会包含它之前的几个测试版。不要再手动改版本号。这样的提交 land 时只跑 `pnpm check`：Rust 那几个文件除了岛屿版本号没有别的变化时，`land-check.mjs` 不跑 `cargo test`。
2. 把草稿改写成面向用户的中英文说明（写法见 [docs/releases/README.md](/docs/releases/README.md)），删掉开头的 `<!-- release-notes-draft -->` 标记和提交列表。标记还在时 `pnpm release` 会拒绝发布。发布说明会成为 `latest.json` 里的 `notes`，同时作为 Release 正文。
3. Windows 发布机器配置一次上述本机凭据即可；其他机器或 CI 设置发布环境变量：

   ```powershell
   $env:TAURI_UPDATER_PUBKEY = Get-Content -Raw $env:USERPROFILE\.tauri\fuyu\updater.key.pub
   $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw $env:USERPROFILE\.tauri\fuyu\updater.key
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
   ```

   私钥设了密码时把真实密码填进 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`；没设密码也必须显式给空字符串，否则构建会停在 "Decrypting updater signing key" 等交互输入。

4. 一键发布：

   ```powershell
   pnpm release
   ```

   脚本会依次：

   - 每完成一步（下面每行 `✓`）、出错和结束时各推一条 Bark 到手机（D121.5）：地址和设备 Key 放在本机的 `~/.tauri/fuyu/bark.json`（`{ "endpoint": "https://…", "deviceKeys": ["…"] }`，只本机可读，不进仓库），也可以用环境变量 `FUYU_BARK_ENDPOINT`、`FUYU_BARK_KEYS`（逗号分隔）覆盖，`FUYU_BARK=0` 关掉。没配时只打一行提示，照常发布；推送失败不影响发布；
   - 校验四处版本号一致、`docs/releases/v<版本号>.md` 存在且不是草稿、版本号和发布说明没有未提交改动、当前提交已在 GitHub 上、`gh` 已登录，并先读一次官网的 `/api/update/stable/latest.json`：读不到时立刻提示并推到手机（官网接口挂了，最后的导入会失败），发布照常继续，可以先修官网，或加 `--no-site` 之后补导入。工作区里别的文件有改动不要紧：安装包不在本机工作区里编（F35）；
   - 触发 `.github/workflows/release-windows.yml` 和 `release-macos.yml`，在 GitHub 的 runner 上按当前提交编 Windows 的 NSIS、MSI 和 Mac 的 dmg（两边同时跑，构建时不碰任何 Secrets 里的 updater 私钥），本机等它们跑完，下载到主工作区的 `src/desktop/tauri/target/publish/release`，再用本机的 updater 私钥签出各自的 `.sig`。设计和密钥的取舍见 [release-ci.md](/docs/architecture/release-ci.md)；
   - 断点续跑（v0.3.17-beta.4 复盘 #7）：Windows 或 Mac 的构建在 GitHub 上一跑成功，就把运行编号记进 `target/publish/prebuild.json`（`built` 列出成功的平台），下载签好后再把文件和 SHA-256 清单拷进 `target/publish/prebuilt/`。这一版后面哪一步失败，再跑 `pnpm release` 时同一版本、同样文件的平台直接拿这次的结果，日志里每个平台一行 `Reusing the … build that already succeeded`，只重新编没成功的那个；没成功的运行从记录里删掉，下次重新开始编。`--no-prebuild` 不用这些记录，两边都重编；发布成功后记录删掉；
   - 加 `--local` 时不用 GitHub Actions 编（「发版 本地」「发 beta 本地」就是它）。在 Mac 上跑：Windows 版交给 `pnpm heavy` 的 Windows 远程机器（`~/.config/fuyu-heavy/remote.json`，即 winrel）编，Mac 版在本机编（等于同时加了 `--mac-local`，见下面「在本机编 Mac 版」），细节见「Mac 上的 `--local`」。在 Windows 上跑：生成 `src/desktop/tauri/tauri.release.conf.json`（公钥 + `createUpdaterArtifacts`，该文件已被 git 忽略），`tauri build --config` 出带签名的 NSIS、MSI 安装包与各自 `.sig`，这时要求整个工作区没有未提交改动。GitHub Actions 不可用时用它兜底。构建统一落在主工作区的 `src/desktop/tauri/target/publish`（D24，`scripts/build/build-dirs.mjs`），每次都是增量编译；同一台机器上已有一份 `pnpm release` 在跑（`target/publish/.release.lock`，进程还活着）时，后启动的直接报错退出，不排队，免得同一版本发两次（D121.5）。`pnpm prune:target` 也清理这个目录；
   - 生成 `latest.json`；
   - 生成两种安装包的 `SHA256SUMS.txt`；
   - 创建指向当前提交的 Release 草稿，上传安装包、`.sig`、`latest.json` 与校验文件；
   - 比较 GitHub 上每个文件的 SHA-256 与本地产物；
   - 冒烟测试（D26）：触发 `.github/workflows/release-smoke.yml`，在干净的 Windows runner 上下载草稿里的 NSIS 安装包，静默安装，像新用户一样启动，确认进程活着、有可见窗口，再卸载（`scripts/release/smoke-test.ps1`），`pnpm release` 等它跑完。用了预构建时，后台下载在 Windows 构建一编完就用这次构建的安装包（`build_run`）开始冒烟测试，和下载、上传同时跑；`pnpm release` 直接等这一次的结果，它一直分不到 runner 时取消，改测草稿（D121.7）。本机做不了：release 构建和你自己的岛屿用同一个应用标识、数据目录和单实例锁。没通过时 Release 留在草稿，不会公开。约 2–4 分钟，加 `--no-smoke-test` 跳过；
   - 以上都通过才公开并设为最新版本；已存在的版本会被拒绝，避免覆盖用户正在下载的更新包；
   - 把刚发布的 `fuyu.exe` 复制到主工作区的 `src/desktop/tauri/target/release`（和 `pnpm build:exe` 一样：正在运行的旧 exe 先改名挪开，等它的构建锁）；不改桌面快捷方式，设了 `FUYU_SYNC_SHORTCUT=1` 才改。本机跑的就是用户拿到的那一份，不用再花几分钟重编；复制失败只打印提示，不影响发布；
   - 刷新 beta 通道的清单；
   - 用 `gh` 读回两个通道的 `latest.json`（直接用 curl 访问下载地址，GitHub 有时返回 504），确认正式版两个通道都是新版本，测试版只有 beta 通道是新版本、稳定通道不是。GitHub 切换 Latest 可能要几秒，读不对时隔 5 秒重试，最多 4 次，还不对就报错并指向下面的「撤回有问题的版本」；
   - 找出这次发布的提交范围里完成的任务（任务文件的 `issue` 字段和「提交」列表），在对应的 GitHub issue 下留言「已随 vX.Y.Z 发布」，附 Release 地址和任务文档。每个 issue 每个版本只留一次（留言里有标记），所以重跑不会重复。留言之后，如果这个 issue 关联的任务都已完成（或不做）、均未标 `keep-open` 而 issue 还开着，就把它关掉（作为合入漏关的兜底；标了 `keep-open` 的跳过不关）。不想留言或关闭时加 `--no-issue-comments`。
   - 生成这一版的分享图（`pnpm release:share <版本号>`，见 [docs/releases/README.md](../releases/README.md)「分享图」）：中英文各一张，写到主工作区的 `src/desktop/tauri/target/release-share/v<版本号>/`，中文那张复制进剪贴板并打开文件夹。画图失败只打印提示，不影响发布；不想要时加 `--no-share-image`。

   只出包不上传用 `pnpm release --no-upload`；安装包走镜像分发用 `pnpm release --base-url "https://..."`。

5. 发布后已装「带更新功能」版本的用户点「检查更新」就能收到。更早的版本（v0.2.11 及以前）没有这段逻辑，需要手动下载安装一次。
6. 本机主工作区的 release 程序已由 `pnpm release` 换成新版本，不用再跑 `pnpm build:exe`；输出里提示复制失败时才手动跑一次。两个通道的清单已由 `pnpm release` 核对过，不用再手动检查；需要时也可以手动看：

   ```powershell
   gh release download --repo TixXin/fuyu --pattern latest.json --dir $env:TEMP\stable --clobber
   gh release download beta-channel --repo TixXin/fuyu --pattern latest.json --dir $env:TEMP\beta --clobber
   ```

版本号和发布说明在发版目录 `../Fuyu-release`（主仓库的 detached worktree）里改和提交，别的会话没提交的文件不会混进这一版。版本号提交接在要带上的那批提交后面（主工作区 `pnpm mq:verify` 验过的提交；不带就是 `origin/main`），`pnpm release:open --body <文件>` 合上最新的 `origin/main`、推到 `land/TixXin/release-<版本号>`、开 PR、开始预构建（D121.6），再在验证目录用 `pnpm mq:verify --no-ci` 验这个提交，过了才开自动合并（2026-11-23 起：以前先 `mq:verify` 连 try 分支的 CI 一起验完才开 PR，CI 要跑两轮，预构建也要等开 PR 才开始）；在 Mac 上开的 PR 带 `mac-verified` 标签，CI 不跑 `rust-macos`。这批代码和版本号只走一轮 CI，CI 构建和 PR 的检查同时跑（只改了四处版本号和 Markdown 时，CI 只核对版本号一致并跑任务检查，D25）；合入后在发版目录 checkout 合并提交、运行 `pnpm release`，它看到代码树和预构建一样就直接用（F37，见 [release-ci.md](/docs/architecture/release-ci.md)「提速」）；代码树不一样、但两个提交之间只差不进安装包的文件时也照用：`docs/`（`docs/releases/` 和 `docs/assets/logo/` 除外，版本历史页和关于页把它们打包进去）、`tests/`、`.claude/`（`prebuild.mjs` 的 `shipsInInstaller`，`git diff --no-renames` 两端都算；有测试扫一遍界面和 Rust 引用的文件，打包进去的路径都得算「进安装包」）。v0.3.17-beta.4 那次只是 `docs/assets/community/` 换了群二维码（运行时从 GitHub raw 读，不打包）就让预构建作废了，装到本机的程序仍放在主工作区。具体步骤见 `.claude/skills/fuyu-release/SKILL.md`。

### Mac 版（G1.13）

`pnpm release` 默认同时出 Mac 版（决定 M11、M12）：

- 检查完版本号后，触发 `.github/workflows/release-macos.yml`，在 GitHub 的 macOS runner 上按当前提交编 Apple 芯片的 `.app` 和 dmg（发布提交必须已经在 GitHub 上）；Windows 构建同时进行。
- **签名与公证（G1.12 账号就绪后，2026-12-11）**：runner 用 Developer ID Application 证书签名（`MACOS_CERTIFICATE`、`MACOS_CERTIFICATE_PASSWORD`、`MACOS_SIGNING_IDENTITY`，身份名以 `Developer ID Application:` 开头），Tauri 在 `tauri build` 里公证并 staple `.app`（要 `APPLE_API_KEY_P8`（`.p8` 的 base64）、`APPLE_API_KEY`（Key ID）、`APPLE_API_ISSUER`（Issuer ID，36 位带横线的 UUID）；工作流把 `.p8` 写成 `$RUNNER_TEMP` 下的临时文件、设 `APPLE_API_KEY_PATH`，最后一步删掉）；dmg 由工作流单独 `codesign`、`xcrun notarytool submit`，再每分钟用 `notarytool info` 查一次（最多 90 分钟，查询断网不算失败），通过后 `stapler staple`。整个 job 上限 150 分钟：2026-12-14 苹果一次公证约 30 分钟，app 和 dmg 两次加编译超过了原来的 60 分钟。随后核对 `stapler validate`（app、dmg、`.app.tar.gz` 解开的 app）、`spctl -a -vv -t exec`、hardened runtime，并启动 15 秒看会不会退出。身份名不是 Developer ID 时跳过公证并警告；是 Developer ID 而缺公证三项或 Issuer ID 格式不对时直接失败，不会悄悄发出没公证的包。
- **Secrets 放哪里**：六项现在是仓库级的，Environment `release` 里没有（2026-12-14 核对）。建议放 Environment `release`（只允许 `main` 上的 workflow 读，F35），要用户本人重新填。Environment 里的同名 Secret 优先于仓库级的，所以不要对它跑 `scripts/macos/self-signed-cert.mjs --upload`，那会把签名换回自签名；脚本看到仓库里有 `APPLE_API_*` 就拒绝。旧的自签名证书文件（`~/.tauri/fuyu/macos/`）保留，不再用于发布。
- **用户侧的一次性影响**：Developer ID 的指定要求和自签名证书不同，从自签名版本更新到第一个正式签名版本后，辅助功能、屏幕录制、自动化授权要重新勾一次，之后跨版本保留（只要继续用这张证书）。换成 Developer ID 后不要吊销证书；到期前申请新证书即可。
- **Intel 实验版**（D302）：同一个 `release-macos.yml` 带 `arch=x64` 再跑一次（`macos-15-intel`），产物是 `Fuyu_<版本>_x64.dmg` 和 `.app.tar.gz`，`latest.json` 加 `darwin-x86_64` 和 `darwin-x86_64-app`，说明里自动加上 Intel 的下载链接。它总在 GitHub 上编：用了 `--local`、`--mac-local`，或者 Mac 版因为排不到机器改在本机编，都照样有。`release:prebuild` 会提前开始编，`pnpm release` 按标题认领同一提交已有的运行。发布不等它：公开前编好了就一起发；没编好就先公开，收尾时等它编完再补进这一版（排不到机器会自动重跑），补不上会报错、推 Bark，并给出补的命令。`--no-intel` 跳过。Homebrew cask 仍只有 Apple 芯片。
- 本机等 runner 跑完，下载 `Fuyu_<版本>_aarch64.app.tar.gz` 和 dmg，用本机的 updater 私钥签出 `.sig`（私钥不上传到 GitHub），`latest.json` 加 `darwin-aarch64` 和 `darwin-aarch64-app` 两个键，和 Windows 的产物一起上传、核对 SHA-256，`SHA256SUMS.txt` 包含 dmg。
- GitHub 排不到 macOS 机器、把任务取消（注释里是 `not acquired by Runner`）时，`pnpm release` 自动重跑这次运行，直到从开始等构建算起满 90 分钟（`ci-build.mjs` 的 `SHORTAGE_LIMIT_MS`；它和后台下载共用同一个截止时间，经环境变量 `FUYU_RELEASE_GIVE_UP_AT` 传过去）才放弃，不再是重跑 2 次就停（v0.3.17-beta.4 复盘 #1）。Windows 那份按上面的「断点续跑」留着，Mac 放弃后再跑 `pnpm release` 直接拿它，不重编 Windows。
- Mac 构建失败时什么都不发布；要先只发 Windows 版，加 `--no-mac`（那样 Mac 用户检查更新会看不到 darwin 条目，之后按下面「补 Mac 包」补上）。`--no-upload` 时不出 Mac 版。
- 打包时框架靠 `src/desktop/tauri/tauri.bundle-macos.conf.json` 加进去，工作流和 `pnpm build:exe` 都带了这个配置。
- 冒烟测试：`release-smoke.yml` 加了 macOS 的 job（`platform=macos`，要 `tag`），`pnpm release` 在 Windows 冒烟通过后再触发它：下载草稿里的 dmg，`stapler validate`、`spctl -a -t open`，挂载后拷出 `Fuyu.app`，再验 `stapler validate`、`spctl -a -vv -t exec`、`codesign` 的 Authority 是 Developer ID、hardened runtime，版本号和标签一致（不一致只警告），最后启动 15 秒确认没退出。正式版两个平台都过了才公开；测试版 Windows 过了就公开，公开后再触发 macOS 这一项，不等结果（用户定，GitHub 的 Mac 机器经常排不到），挂了到日志里的运行地址看。
- 公开后 `verifyChannels` 读回两个通道的 `latest.json`，只要该通道提供的就是这一版，就核对 `darwin-aarch64` 和 `darwin-aarch64-app` 两个键有签名、链接指向这一版的 `.app.tar.gz`；不对就报错（`--no-mac` 发的版本没有 darwin 条目，不做这项检查）。
- **Homebrew tap**：官方源 [TixXin/homebrew-fuyu](https://github.com/TixXin/homebrew-fuyu)（`brew install --cask tixxin/fuyu/fuyu`）。正式版公开、通道读回之后，`pnpm release` 用 `scripts/release/homebrew-tap.mjs` 按 Release 上 dmg 的 SHA-256 生成 `Casks/fuyu.rb`（模板在 `scripts/macos/homebrew-cask.mjs`），经 `gh api` 写进 tap 仓库（提交说明 `fuyu <版本号>`；内容没变就不写）。测试版和 `--no-mac` 发的版本不动 tap。写失败不影响已发好的版本，只在日志和 Bark 里报，按提示跑 `node scripts/release/homebrew-tap.mjs v<版本号>` 补；`--no-mac` 后补了 Mac 包，也跑这一条。仓库里的 `scripts/macos/homebrew/fuyu.rb` 只是样例，以 tap 仓库为准。

### 补 Mac 包

先用 `--no-mac` 发了 Windows 之后，把 Mac 包补进**同一个版本**，不另发版本号。还没有现成命令（`pnpm release` 见到同名 Release 就拒绝），照 0.3.18-beta.1 那次的步骤手动做，在持有 updater 私钥的 Mac 上：

1. **编**：`gh workflow run release-macos.yml --repo TixXin/fuyu --ref main -f revision=<这一版的完整提交号> -f version=<版本号>`。提交号必须是 Windows 包用的那一个，不能换新的。公证要跑两次，整个任务可能超过一小时。
2. **下载、签名、核对**：`gh run download` 取产物（名字由 `scripts/release/mac-build.mjs` 的 `macArtifact(<版本号>)` 给出），用 `release-signing.mjs` 的 `loadSigningEnvironment` 加 `ci-build.mjs` 的 `signUpdate` 给 `Fuyu_<版本>_aarch64.app.tar.gz` 签出 `.sig`（`mac-build.mjs` 的 `finishMacBuild` 传 `runId` 和派发时的 `revision`（完整提交号）可以把核对、下载和签名一次做完，运行要是本机 `gh` 账号派发的，见 [release-ci.md「签名前核对」](../architecture/release-ci.md)；命令行没有这个子命令，要写几行脚本调）。再跑 `xcrun stapler validate <dmg>` 和 `spctl -a -vv -t open --context context:primary-signature <dmg>`，两个都过才往下。
3. **改清单**：下载这个 Release 现在的 `latest.json` 和 `SHA256SUMS.txt`，先各留一份原样。`latest.json` 的 `platforms` 加 `darwin-aarch64` 和 `darwin-aarch64-app`（内容相同：`.sig` 的文字和 `.app.tar.gz` 的下载地址），`notes` 换成带 Mac 下载链接的说明；`SHA256SUMS.txt` 加 dmg 一行。别的条目不动。
4. **上传**：先传 dmg、`.app.tar.gz`、`.sig`，再用 `--clobber` 覆盖 `latest.json` 和 `SHA256SUMS.txt`，`gh release edit <tag> --notes-file <说明>` 换说明。顺序不能反：清单先指过去而文件还没到，用户会下载失败。已经发出去的 Windows 文件一个都不换。
5. **通道**：测试版把同一份 `latest.json` 传到 `beta-channel`（`gh release upload beta-channel latest.json --clobber`）；正式版的稳定通道读的就是这个 Release，不用另传。
6. **官网**：在 `fuyu-desktop` 跑 `pnpm releases:import --add <tag>`：只加官网这一版缺的文件、换上新的发布说明，已有的文件必须和 GitHub 上的一样，发布时间不变。这一步会直接改线上数据。
7. **核对**：发布页上 dmg 和 `.app.tar.gz` 的 SHA-256 和第 2 步验过的文件一致；读回两个 GitHub 通道和官网 `https://fuyu.tix.xin/api/update/{beta,stable}/latest.json`，该有的通道都有 `darwin-aarch64`、签名和 `.sig` 一致、下载地址能打开；另一个通道的版本没变。
8. 把仓库里的 `docs/releases/v<版本号>.md` 改回带 Mac 链接的内容并提交，免得和线上不一致。

**补 Intel 包**：`pnpm release:intel <版本号>`（`scripts/release/intel.mjs`），在持有 updater 私钥的机器上跑，一条命令做完上面第 1–7 步：用这一版 tag 的提交在 GitHub 上编（6 天内编过就直接拿），下载、签名、先传文件再改清单和说明、刷新测试版通道、补进官网并读回。可以重复跑；`--no-publish` 只准备文件不上传，`--no-site` 不动官网。0.4.5-beta.3 是第一个这样补的版本（2026-12-31）。官网按文件名把 Intel 的包存成单独的 `dmg-intel`、`app-intel` 两类，下载页和更新清单都有它。

### 在本机编 Mac 版

GitHub 的 Apple 芯片 runner 不够时（v0.3.17-beta.4 复盘：7 次 Mac 任务里 6 次排了 15 分钟没排上被取消），在 Apple 芯片的 Mac 发版机上可以直接本机编 Mac 版（`scripts/release/mac-local.mjs`）：

- **自动兜底**：在 Mac 上跑 `pnpm release`，CI 的 Mac 构建第一次因为排不到机器被取消（注释 `not acquired by Runner`），就不再让 GitHub 重排，改在本机编；真正的编译失败不会转到本机。用了预构建时，后台下载在 Mac 上看到同样的取消也会停下，留给 `pnpm release` 本机编。本机没有 Developer ID 证书或公证三项环境变量（`APPLE_API_*`）时打一行 `Not building macOS on this machine: …`，照旧在 GitHub 上重跑到 90 分钟。
- **`--mac-local`**：一开始就在本机编，不触发 GitHub 的 Mac 构建、不用 Mac 预构建；证书没配好时在开始任何构建之前就停下。想先试一遍不发布：`pnpm release --no-upload --mac-local`（Windows 照常在 GitHub 上编，什么都不上传）。
- **和 CI 一样的做法**：`node scripts/release/mac-build.mjs config` 写发布配置，`pnpm tauri build --ci --bundles app,dmg` 带 `tauri.bundle-macos.conf.json` 和 `tauri.release.conf.json`，`APPLE_SIGNING_IDENTITY` 设成钥匙串里找到的 `Developer ID Application: …` 身份，公证用环境变量 `APPLE_API_ISSUER`、`APPLE_API_KEY`、`APPLE_API_KEY_PATH`（Tauri 公证 `.app`），编在主工作区的 `src/desktop/tauri/target/publish`（增量）。编完核对 `codesign --verify --deep --strict`、`codesign -dv` 里有这张证书的 `Authority=`（签名不是它就不发：用户会被要求重新授权）、`stapler validate`（没 staple 就补）、对 dmg 做 `codesign`、`notarytool submit --wait`、`stapler staple`（`scripts/release/mac-notarize.mjs`；Apple 不接受就不发）、打包进去的插件资源和命令行工具，再打成 `Fuyu_<版本>_aarch64.app.tar.gz` 和 dmg 放进 `target/publish/release/macos`，用 updater 私钥签名，后面和 CI 的产物走同一条路。CI 里「启动 15 秒看会不会退出」这一步本机不做：发版机上正开着浮屿，同一个应用标识的第二个进程会被单实例锁交给它。
- 本机编的 Mac 版不记进 `prebuild.json`，重跑 `pnpm release` 会再编一次（增量，比第一次快）。

#### Mac 上的 `--local`

`scripts/release/windows-remote.mjs` 把 Windows 版交给 winrel 编，再拉回 Mac 签名：

- 经 `pnpm heavy` 的远程通道把当前提交送到 winrel，在重池 worktree（带 Rust 增量缓存）里跑 `node scripts/release/windows-build.mjs remote <版本> <远程目录>`：和 `release-windows.yml` 同样的 `config` → `pnpm tauri build --ci --config src/desktop/tauri/tauri.release.conf.json --bundles nsis,msi` → `collect`，再跑 `windows-release-smoke.ps1 -ManifestOnly` 核对清单，产物复制到 `<root>/out/release-windows-<版本>`。
- 不在 winrel 上启动编出来的 `fuyu.exe`：那台是装着浮屿、挂着各家 agent 钩子的测试机，起第二个浮屿会改动真实数据。发布后照常在 GitHub 的干净 Windows runner 上做安装冒烟（`--no-smoke-test` 可跳过）。
- 用 `scp -r` 拉回 `target/publish/release`，目录结构和 CI 产物一样，之后核对文件齐全、用 updater 私钥签名，和 CI 下载的走同一条路。
- winrel 连不上或编译失败时什么都不发布，去掉 `--local` 改回 GitHub 编。Mac 上没有远程配置时在开始任何构建之前就停下。
- 不触发 GitHub 构建、不用预构建、不记进 `prebuild.json`；要求整个工作区干净（远程拿的是提交）。先编 Windows 再编 Mac，两边不并行。

**一次性准备（用户自己做，脚本不碰钥匙串和密码）**：

1. 钥匙串里要有「Developer ID Application: 名字 (TEAMID)」和它的私钥（G1.12 装好的那张）。发版常在没人看着时跑，让 `codesign` 用这把私钥时不再弹窗：

   ```bash
   security set-key-partition-list -S apple-tool:,apple:,codesign: -s -l "Developer ID Application: 名字 (TEAMID)" ~/Library/Keychains/login.keychain-db
   ```

   终端里会问登录钥匙串的密码；之后第一次本机编时如果还弹「codesign 想要使用钥匙串中的密钥」，点「始终允许」。

2. 在 shell 配置里设公证用的三个环境变量（`.p8` 文件放 `~/.tauri/fuyu/` 下，`chmod 600`，不进仓库）：`APPLE_API_ISSUER`（Issuer ID）、`APPLE_API_KEY`（Key ID）、`APPLE_API_KEY_PATH`（`.p8` 的路径）。

3. 检查：`node scripts/release/mac-local.mjs check` 打 `✓` 才算好；打 `✗` 时按它说的补。登录钥匙串要处于解锁状态（登录着就是），开发用的 `Fuyu Development Code Signing`（`scripts/macos/dev-signing.mjs`）是另一张证书，不能代替。

updater 私钥不放进 GitHub Secrets（F35，见 [release-ci.md](/docs/architecture/release-ci.md)）：它泄露就等于能给所有用户推更新。签名始终在持有私钥的人的电脑上做；`tauri signer sign` 在 Mac 上也能跑，把私钥经密码管理器拷过去、用上面三个环境变量提供，Mac 上也能签（配置见上面「Mac 本机自动读取」；DPAPI 密码只在 Windows 上能解开，Mac 用钥匙串）。

## 撤回有问题的版本

已经装上的版本没法从远处卸载，能做的是让还没更新的人不再收到它，再尽快发一个修好的版本。客户端只会升级、不会降级，所以"退回上一版"对已更新的人无效，修复只能靠更高的版本号。

**测试版（beta）有问题**：把 beta 通道的清单换回上一个好的版本。

```powershell
$repo = "TixXin/fuyu"
# 取上一个好版本 Release 里的 latest.json，覆盖到 beta-channel 上
gh release download v0.3.1-beta.2 --repo $repo --pattern latest.json --dir $env:TEMP\rollback --clobber
gh release upload beta-channel "$env:TEMP\rollback\latest.json" --repo $repo --clobber
```

有问题的那个 Release 可以留着（已经在下载的人不会中途 404），也可以在说明里标注"请勿安装"。之后发下一个 beta（比如 `-beta.4`）修复，`pnpm release` 会再刷新 beta 通道。

**正式版有问题**：把 GitHub 的 Latest 指回上一个好版本，稳定版用户检查更新就会拿到它的清单（版本不比自己新，所以不会再提示）。

```powershell
gh release edit v0.3.0 --repo TixXin/fuyu --latest
gh release edit v0.3.2 --repo TixXin/fuyu --prerelease --latest=false   # 有问题的那个
```

把有问题的版本改成 Pre-release，是为了它不会被 GitHub 重新当成 Latest。修好后照常 `pnpm release` 一个更高的版本，它会重新成为 Latest。

**不要做的事**：不要删除已发布 Release 里的安装包或换成别的文件（正在下载的人会校验失败，签名也对不上）；不要删除 `beta-channel` 这个 Release，它是 beta 通道唯一的清单位置。

## 常见问题

- **构建提示缺少私钥**：只有发布构建需要签名。普通 `pnpm tauri build` 不会产出签名包，也不会要求私钥；要出正式包请走 `pnpm release` 并配好环境变量。
- **面板显示「这里不能应用内更新」**：浏览器预览页，或 `tauri.conf.json` 的公钥被清空的构建。更新入口会显示不可用提示并禁用。
- **点了检查提示失败**：面板会显示「原因：…」。`Could not fetch a valid release JSON from the remote` 表示三个端点都没拿到清单——最常见是这次 Release 没上传 `latest.json`，其次是本机到 GitHub 和镜像都不通；带 `error sending request` 字样的是网络或代理问题。
- **一直显示已是最新版本**：确认 release 里的 `latest.json` 的 `version` 高于客户端版本；同一版本号重发不会触发更新。
- **提示签名校验失败**：`latest.json` 里的 `signature` 必须来自本次安装包的 `.sig` 文件，且签名私钥与构建时注入的公钥配对。
- **发布后短时间内检查不到**：`releases/latest/download/` 走 CDN，通常几分钟内生效。
- **只想手动下载安装包**：直接访问 [GitHub Releases](https://github.com/TixXin/fuyu/releases/latest)；设置中的「查看最新版本」用于应用内检查、下载和安装。
