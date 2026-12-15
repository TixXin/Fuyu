---
status: active
last_reviewed: 2026-12-08
---

# 对外契约清单：改名兼容

[索引和其他分册](../contracts.md)

## 改名兼容（D17）

2026-11-10 起项目从 FocuSD Island（仓库名 fly-island）改名为浮屿 / Fuyu。新代码和文档只用新名字；下表是为了让改名前的版本（0.3.5-beta.4 及更早）直接升级上来的用户不丢东西，还在读旧名字的兼容代码。改名本身的记录在 [rename-plan.md](../history/rename-plan.md)，上面各节里「改名」那几条是当时的契约变更。

**删除时间**：2027-05 或 0.5.0 之后，哪个晚按哪个（用户 2026-11-16 定）。到时按表一次删干净，发版说明写「从 0.3.5 及更早的版本升级，请先升到 0.4.x」。在那之前不删，新加的兼容常量以 `LEGACY_` / `OLD_` 开头。

| 兼容什么 | 在哪 | 删了会怎样 |
|---|---|---|
| 旧数据目录 `com.focusd.island`、旧安装项 `fly-island`、旧 exe `focusd-island.exe`、旧凭据 `com.focusd.island.*` | `src/desktop/tauri/src/rename_migration/` | 老用户升级后数据、凭据全空 |
| localStorage `focusd-island-*` 复制成 `fuyu-*` | `src/desktop/ui/lib/copyRenamedKeys.ts`、`src/desktop/ui/lib/renamedKeys.ts` | 同上 |
| 开机自启旧值 `FocuSD Island` | `src/desktop/tauri/crates/fuyu-kernel/src/system/startup.rs` | 旧值留在注册表，开机启动两次或指向不存在的 exe |
| Agent hook 旧签名 `focusd-agent-`、旧标记块 `# BEGIN/END FocuSD Agent Status Hooks`、Codex 钩子旧状态提示 `Updating FocuSD agent status`、`fuyu-agent-status.ps1` 旧锁超时文字 `Timed out waiting for the FocuSD agent status file lock.`、旧请求头 `X-FocuSD-Hook` / `X-FocuSD-Remote` | `src/desktop/tauri/src/agent_status/{mod,claude_hooks,codex_hooks,hooks_state}.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_approval/http.rs` | 用户机器上的旧 hook 不再被认成「需要修复」或仅因提示文字变更就标成过期，旧块永远留在配置里 |
| 回复标记旧文件 `rules/focusd-island-reply-marker.md`、旧块标记 `focusd-island: reply marker v1–v3` | `src/desktop/tauri/src/agent_status/reply_marker.rs` | 旧规则文件不再被清掉，提示词里出现两份标记说明 |
| SSH 远端旧目录 `~/.focusd-island/` | `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/{remote_setup,remote_fetch}.rs` | 没修复 hook 的远端主机的通知读不到 |
| VS Code 旧扩展 `tixxin.focusd-island` | `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/editor_terminal.rs` | 只装了旧扩展的用户点会话跳不到终端 |
| 链接协议 `focusd://` | 已删除（E36.6.5 删除，E56 确认第 3 版不再恢复） | 第 3 版只注册和接受 `fuyu://market/install/@<scope>/<name>`，不再兼容旧名 `focusd://` |
| 旧设置备份和主题文件（文件名 `fly-island-settings-*` / `fly-island-theme-*`，`"app": "fly-island"`） | `src/desktop/tauri/src/system/settings_backup.rs`、`src/desktop/ui/lib/settings-backup/backup.ts`、`src/desktop/ui/lib/theme/theme.ts` | 改名前导出的备份和主题导不回来 |
| 剪贴板旧导出文件 `fly-island-clipboard-*`、`"app": "fly-island-clipboard"` | `src/desktop/tauri/crates/fuyu-kernel/src/clipboard_history/transfer.rs` | 旧导出文件导不回来 |
| 音效包旧清单 `focusd-sound-pack.json` | `src/desktop/ui/features/agent-status/sounds/packManifest.ts` | 用户自己做的旧音效包认不出来 |
| 待办迁移命令的旧 key 名 | `src/desktop/tauri/crates/fuyu-kernel/src/todos/migration.rs`、`src/desktop/ui/features/todos/{api,normalize,storage}.ts` | `migrate_todos` 的参数就是这几个名字，存量旧待办迁不过来 |
| 待办旧默认目录 `Documents\FocuSD` | `src/desktop/tauri/crates/fuyu-kernel/src/home_dir/migration.rs`、`src/desktop/tauri/src/system/todo_export.rs` | 老用户的 Markdown 待办迁不进家目录 |
| 发版签名配置旧位置 `~/.tauri/fly-island/`、`FOCUSD_SIGNING_CONFIG` | `scripts/build/signing-dir.mjs` | 两台发版机器都挪到新位置后可以删 |
| 开发版找旧名的桌面快捷方式 | `scripts/build/build-exe.mjs` | 只影响开发机 |
| 开发工具的旧环境变量 `FOCUSD_DEV_LANE`、`FOCUSD_DEV_LANE_CENTER`、`FOCUSD_SESSION_NAME`（新名 `FUYU_*` 优先） | `src/desktop/tauri/src/dev_lane.rs`、`scripts/build/stop-running-island.mjs`、`scripts/plugins-v3/install-demo.mjs`、`scripts/tasks/tasks.mjs` | 只影响开发机：终端里还设着旧变量的，开发版编号、会话名不再生效；和上表一起删 |
| 插件审核器认旧数据目录 | `packages/plugin-review/src/scan.mjs` | 查插件有没有偷读本应用数据时漏掉旧目录；建议一直留 |

还用着旧名、但不属于上表的（不要当成漏改）：

- 第 2 版插件系统里的旧名（内置插件 id `focusd.*`、`FOCUSD_PLUGIN_*`、`focusd-plugin.json`、`--focusd-*`、`*.plugin.focusd.invalid`、示例插件 `dev.focusd.*` 等，见上面「插件改名」）：2026-11-18 随 E36.6.5、E36.6.6 删掉第 2 版时去掉。还留着的有意为之：`plugin_kernel/v2_migration.rs` 和它的测试要认 `dev.focusd.*`、`focusd.*` 和 `focusd-plugin.json` 才能帮老用户迁移；冻结的第 2 版市场文件（`plugins/index.json`、`plugins/packages/`）和包签名域串 `focusd-plugin-package/1` 旧岛屿还在读；`src/video/` 的宣传片素材不动。
- 已装进用户机器、改了就要重装的：hook 脚本读的 `FOCUSD_AGENT_STATUS_DIR` / `FOCUSD_AGENT_STATUS_PATH`、互斥量 `FocuSD.AgentStatus`、远程审批令牌的盐 `focusd-remote:`。等 hook 本来就要升级时一起换。
- 旧仓库名 `TixXin/fly-island`、`TixXin/focusd-plugins`：旧版岛屿靠 GitHub 重定向拿更新和市场，见上面「仓库改名」；这两个名字不能再拿来建仓库。上游 `flyl1u/fly-island` 是别人的仓库。
