# tests/regression

回归页：真实的前端组件放进无头 Chrome，用假的宿主数据驱动，检查交互、布局、深浅色对比度，并和 DOM 快照比对。

## 目录

- `<领域>/`：一个页面是一对文件 `名字.html` 加 `名字.tsx`，同一个 `.tsx` 可以被多个 `.html` 引用（例如中英文两个页面）。领域和 `tests/unit/` 一致：`agent`、`plugin`、`settings`、`island`、`todo`、`clipboard`、`screenshot`、`messages`、`music`、`timer`、`tools`、`system`、`release`、`calendar`、`actions`。
- `shared/`：被多个领域用的夹具和辅助（`.ts`）；只被一个领域用的辅助放在那个领域里。
- `snapshots/<领域>/`：DOM 快照，路径和页面一一对应，深色是 `名字.html`，浅色是 `名字.light.html`；两者相同时只存深色。仓库把这个目录标成 `linguist-generated`，不计入 Languages 统计。
- `timings.json`：CI 按各页耗时把回归页分成 3 份并行。
- `contrast-allowlist.json`：浅色岛里已知低于 3:1 的文字，按页面列出，能修就修，不往里加。

## 页面 id

脚本里的页面 id 是 `领域/名字.html`，后面可以带参数，例如 `agent/agent-sessions.html?test=1`。`pnpm test:regression 词` 按词匹配页面 id。

## 加一个页面

1. 在对应领域下加 `名字.html` 和 `名字.tsx`；`.html` 里的脚本写 `/tests/regression/<领域>/名字.tsx`，`.tsx` 引仓库源码用 `../../../src/...`。
2. 把 `<领域>/名字.html` 加进 `scripts/regression/run-regression.mjs` 的 `PAGES`（要进深浅色矩阵再加 `scripts/regression/matrix.mjs`）。
3. 第一次跑用 `pnpm test:regression 名字 --update-snapshots` 生成快照，看过 diff 再提交。快照里不要带核数、平台这类本机值，渲染前固定它们。
4. 提交前 `pnpm test:changed`；用到的新辅助放进同领域或 `shared/`。

## 命令

- `pnpm test:regression [词…]`：跑匹配的页面，不带词跑全部。
- `pnpm test:regression 词 --update-snapshots`：更新快照。
- `pnpm test:regression:matrix`：多 DPR、多宽度、深浅色的矩阵检查。
- `pnpm test:changed`：按改动只挑碰到的页面。
