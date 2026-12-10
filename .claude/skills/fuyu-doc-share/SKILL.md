---
name: fuyu-doc-share
description: >
  Use ONLY when the user explicitly asks to publish, update, or remove a Fuyu Markdown document as a shareable web page on the official website fuyu.tix.xin (including updating or removing an already-shared page). Do NOT invoke for local browser previews (use doc-preview), public plugin developer docs under /docs/, or untrusted Markdown.
  触发：弄到官网、发到官网、放官网上、传到官网、生成分享链接、分享给别人看、分享给共创者、更新官网上的文档、撤下分享文档。
---

# fuyu-doc-share：把仓库文档发布到官网 `/share/<slug>/` 供分享

做完的标准：页面已生成在 `../fuyu-desktop/classic/public/share/<slug>/index.html`（不含本机绝对路径），`../fuyu-desktop` 已提交并推送，`pnpm site:deploy` 成功上线，且实测 `https://fuyu.tix.xin/share/<slug>/` 返回 `HTTP 200` 与 `x-robots-tag: noindex, nofollow`（撤下时返回 `404`）。

## 流程

1. **确认源文件落盘**：目标 Markdown 已在 Fuyu 仓库保存；若用户同时要求把源文档入库，保证相对链接在合入 `main` 后指向 `https://github.com/TixXin/fuyu/blob/main/...` 有效。
2. **渲染单文件网页**（在 Fuyu 仓库根执行）：
   ```bash
   node .claude/skills/fuyu-doc-share/render.mjs <file.md> [--slug <slug>] [--title "<标题>"]
   ```
   - 撤下已分享页面：
     ```bash
     node .claude/skills/fuyu-doc-share/render.mjs --remove <slug>
     ```
   - 脚本复用 `.claude/skills/doc-preview/` 的渲染引擎（含目录、深浅色、Mermaid、手机端适配、章节「批注」与「复制反馈」），自动写入 `<meta name="robots" content="noindex, nofollow">` 并把相对路径改写为 GitHub 链接，避免泄露本机绝对路径。
3. **提交并推送官网仓库 `../fuyu-desktop`**（先看 `git -C ../fuyu-desktop status --short`，只暂存本次改动文件）：
   ```bash
   git -C ../fuyu-desktop add classic/public/share/<slug>
   git -C ../fuyu-desktop commit -m "chore(share): publish <slug> document"
   git -C ../fuyu-desktop push
   ```
   必须先提交再部署：未提交改动会让服务器版本目录带上 `-dirty` 后缀（见 `../fuyu-desktop/.claude/skills/deploy/SKILL.md`）。
4. **部署官网**：
   ```bash
   cd ../fuyu-desktop && GITHUB_TOKEN=$(gh auth token) pnpm site:deploy
   ```
   必须带 `GITHUB_TOKEN`：`classic/` 构建时需请求 GitHub，匿名每小时 60 次配额会直接导致构建失败。
5. **验收线上链接**：
   ```bash
   curl -fsSI https://fuyu.tix.xin/share/<slug>/
   ```
   核对返回 `200` 且响应头含 `x-robots-tag: noindex, nofollow`（撤下时核对返回 `404`），再把完整链接发给用户并提醒对方可直接在网页上点章节「批注」后「复制反馈」。

## 边界与坑

- **只发到 `../fuyu-desktop`**：线上 `fuyu.tix.xin` 仅由 `../fuyu-desktop` 部署；`../fuyu-site` 已废弃并拒绝部署，`src/website/` 只是改版沙箱，不要把分享文档放错地方。
- **固定走 `/share/<slug>/`**：`../fuyu-desktop` 的 `deploy/nginx.conf`、`scripts/sitemap.mjs`、`classic/public/robots.txt` 已对该前缀统一屏蔽搜索引擎收录与站点地图；不要塞进公开的 `/docs/` 或会被索引的 `/preview/`。
- **不直接读写 `../fuyu-desktop/.env.deploy`**：该文件含服务器 SSH 信息且被钩子拦截，`pnpm site:deploy` 内部自行读取，切勿在对话、提交或命令里查看和输出它。
- **只渲染可信文档**：脚本按原样把 HTML 片段交给浏览器渲染，不用于外部来路不明的 Markdown。
