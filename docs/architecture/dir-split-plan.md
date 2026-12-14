---
status: planned
last_reviewed: 2026-12-08
---

# 大目录按职责分子文件夹的分步计划

> 状态：计划中（2026-12-08 起草，2026-12-14 重新数过文件；Rust 的代理模块在 E123.4 搬进了 `fuyu-kernel`）。`tests/` 和 `docs/` 已经按领域分完，这份计划管源码目录。每一步是一个**纯搬迁**提交（`refactor(<范围>): group ... into subfolders`），搬迁和改写分开，不改标识、不改行为。

## 为什么分

目录里平铺的文件太多，找一个文件要在上百个名字里扫。`tests/unit` 的 455 个文件拆成 17 个领域文件夹之后，这个问题才有了可复用的做法：搬迁脚本按文件名前缀分类，辅助文件跟着引用它的人走，相对 `import`、`new URL(...)`、路径字符串和文档里的路径一起改写。

## 现状（直接放在目录下的文件数）

| 目录 | 文件数 | 备注 |
|---|---|---|
| `src/desktop/ui/windows/island/` | 192 | 岛外壳、折叠条、面板、悬停 |
| `src/desktop/ui/windows/settings/` | 229 | 页面、插件页、市场、快捷键、`use*` 钩子；`searchIndex.json` 被发布脚本和调度读 |
| `src/desktop/ui/features/agent-status/` | 163 | 已有 `views/`、`git/`、`sounds/`、`approvals/` 等子目录，还有一批平铺 |
| `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/` | 139 | 钩子、会话、用量、远程 |
| `src/desktop/ui/features/todos/` | 92 | |
| `src/desktop/ui/features/clipboard/` | 102 | |

## 做法

1. **一次一个目录**，每个目录一个提交，不和功能改动混。该目录有别的会话的未提交改动时先等它们提交，再搬。
2. 按文件名前缀归类，目录名用职责词（页面、插件、市场、钩子、视图…）而不是技术词；一个文件夹至少 5 个文件，放不进去的留在原地。
3. 搬迁脚本改写：相对 `import`、动态 `import()`、`new URL`、`include_str!`、CSS `@import`；再按完整路径替换文档、脚本、白名单（`file-size-allowlist.json`、`color-literal-allowlist.json`、`motion-literal-allowlist.json`）、`eslint.config.js`、`packages/plugin-cli` 里引用的样式路径。
4. 先看这些**外部读者**，它们按路径读文件，搬了就挂：
   - `src/desktop/ui/windows/settings/searchIndex.json`、`whatsNewIndex.json`：`scripts/release/*`、`scripts/orchestrator/lease.mjs`、`scripts/tasks/taskDirty.mjs`、`scripts/build/settings-search-index.mjs`；
   - `packages/plugin-cli/scripts/gen-preview-styles.mjs` 和 `app-styles.json` 引用的几份设置页 CSS；
   - Rust 里 `include_str!` 的前端文件（见根 `AGENTS.md`「目录总览」后的注意）。
5. 验证：`pnpm check`（含行数、颜色、动效、文档链接）、`pnpm test:changed`、**全量回归页**（`pnpm heavy -- pnpm test:regression`，快照必须一个字不变）、Rust 一侧另跑 `cargo test` 和 `build:exe`。
6. 同一提交更新 `docs/architecture/src-map.md` 或 `src-tauri-map.md` 的目录地图。

## 顺序

1. `src/desktop/ui/features/agent-status/` 和 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/`：两边要对着分，等代理相关的会话收尾后做。
2. `src/desktop/ui/windows/settings/`：先处理上面第 4 条的外部读者，再搬。
3. `src/desktop/ui/windows/island/`。
4. `src/desktop/ui/features/todos/`、`clipboard/`。

## 不做

- 不顺手改名、改格式、改 CSS class、升依赖。
- 不把 `src/desktop/ui/lib/`、`src/desktop/ui/utils/` 打散：它们是共用层，已经按主题分了子目录。
