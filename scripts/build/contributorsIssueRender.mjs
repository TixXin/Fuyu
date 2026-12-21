import {
  DEFAULT_RAW_BASE_URL,
  formatShowcaseMarker,
  isBotLogin,
  normalizeSet,
  SHOWCASE_BODY_VERSION,
} from "./contributorsIssueMentions.mjs";

export {
  chunkMentions,
  DEFAULT_MAINTAINERS,
  DEFAULT_RAW_BASE_URL,
  formatShowcaseMarker,
  MAX_MENTIONS_PER_COMMENT,
  parseShowcaseMarker,
  renderWelcomeComment,
  selectNewMentions,
  SHOWCASE_BODY_VERSION,
  SHOWCASE_LABEL,
  SHOWCASE_TITLE,
} from "./contributorsIssueMentions.mjs";

export const SHOWCASE_BODY_LIMIT = 60000;

const REPO_URL = "https://github.com/TixXin/fuyu";
const PLUGINS_REPO_URL = "https://github.com/TixXin/fuyu-plugins";

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function parseIsoDay(iso) {
  if (typeof iso !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(iso)) return null;
  const ts = Date.parse(`${iso}T00:00:00Z`);
  return Number.isFinite(ts) ? ts : null;
}

export function selectRecentNewcomers(dataset, { referenceDate, days = 30, excluded = [] } = {}) {
  const refIso = referenceDate || dataset?.generatedAt || new Date().toISOString().slice(0, 10);
  const refTs = parseIsoDay(refIso);
  if (refTs == null) return [];
  const ex = normalizeSet(excluded);
  const maxMs = days * 86400 * 1000;
  const list = [];

  const pushIfRecent = (entry) => {
    const ts = parseIsoDay(entry.firstDate);
    if (ts == null) return;
    const diff = refTs - ts;
    if (diff < 0 || diff > maxMs) return;
    list.push(entry);
  };

  for (const item of Array.isArray(dataset?.codeContributors) ? dataset.codeContributors : []) {
    if (!item?.login || ex.has(String(item.login).toLowerCase())) continue;
    pushIfRecent({ name: item.login, github: item.login, kindZh: "代码贡献", kindEn: "Code", firstDate: item.firstDate });
  }
  for (const item of Array.isArray(dataset?.reporters) ? dataset.reporters : []) {
    if (!item?.login || ex.has(String(item.login).toLowerCase())) continue;
    pushIfRecent({ name: item.login, github: item.login, kindZh: "议题反馈", kindEn: "Issue", firstDate: item.firstDate });
  }
  for (const item of Array.isArray(dataset?.groupMembers) ? dataset.groupMembers : []) {
    if (!item?.name) continue;
    if (ex.has(String(item.id || "").toLowerCase()) || ex.has(String(item.name).toLowerCase())) continue;
    pushIfRecent({ name: item.name, github: null, kindZh: "微信群反馈", kindEn: "WeChat", firstDate: item.firstDate });
  }

  list.sort((a, b) => b.firstDate.localeCompare(a.firstDate) || a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  return list;
}

function ghProfileLink(login) {
  const safe = escapeHtml(login);
  return `<a href="https://github.com/${encodeURIComponent(login)}"><strong>${safe}</strong></a>`;
}

function ghAvatarImg(login, size) {
  const safe = escapeHtml(login);
  const src = `https://avatars.githubusercontent.com/${encodeURIComponent(login)}?s=${Math.min(160, size * 2)}`;
  return `<img src="${src}" width="${size}" height="${size}" alt="${safe}" style="border-radius:50%;" />`;
}

function renderHtmlGrid(cells, columns) {
  if (cells.length === 0) return "";
  const rows = [];
  for (let i = 0; i < cells.length; i += columns) {
    const slice = cells.slice(i, i + columns);
    const tds = slice.map((cell) => `    <td align="center" valign="top" width="${Math.floor(100 / columns)}%">${cell}</td>`).join("\n");
    rows.push(`  <tr>\n${tds}\n  </tr>`);
  }
  return `<table>\n${rows.join("\n")}\n</table>`;
}

function compactList(names, count) {
  return [`<details>`, `<summary>展开名单 / Show all ${count}</summary>`, "", names, "", `</details>`].join("\n");
}

function countUniqueContributors(dataset, pluginContributors) {
  const gh = new Set();
  for (const item of Array.isArray(dataset?.codeContributors) ? dataset.codeContributors : []) {
    if (item?.login) gh.add(String(item.login).toLowerCase());
  }
  for (const item of Array.isArray(dataset?.reporters) ? dataset.reporters : []) {
    if (item?.login) gh.add(String(item.login).toLowerCase());
  }
  for (const item of Array.isArray(pluginContributors) ? pluginContributors : []) {
    if (item?.login) gh.add(String(item.login).toLowerCase());
  }
  const groupCount = Array.isArray(dataset?.groupMembers) ? dataset.groupMembers.length : 0;
  return gh.size + groupCount;
}

export function renderShowcaseBody({
  dataset,
  pluginContributors = [],
  notes = {},
  markerState = { mentioned: [], bodyVersion: SHOWCASE_BODY_VERSION },
  bannerHash = "v1",
  rawBaseUrl = DEFAULT_RAW_BASE_URL,
  referenceDate,
  compact = false,
} = {}) {
  const excluded = normalizeSet(notes.excluded);
  const botIds = normalizeSet([
    ...(Array.isArray(dataset?.bots) ? dataset.bots.map((b) => b?.id || b?.name) : []),
    ...(Array.isArray(notes?.bots) ? notes.bots.map((b) => b?.id || b?.name) : []),
  ]);

  const codeAll = (Array.isArray(dataset?.codeContributors) ? dataset.codeContributors : [])
    .filter((item) => item?.login && !excluded.has(String(item.login).toLowerCase()));
  const reporters = (Array.isArray(dataset?.reporters) ? dataset.reporters : [])
    .filter((item) => item?.login && !excluded.has(String(item.login).toLowerCase()));
  const groupMembers = (Array.isArray(dataset?.groupMembers) ? dataset.groupMembers : [])
    .filter((item) => item?.name && !excluded.has(String(item.id || "").toLowerCase()) && !excluded.has(String(item.name).toLowerCase()));
  const plugins = (Array.isArray(pluginContributors) ? pluginContributors : [])
    .filter((item) => item?.login && !isBotLogin(item.login, botIds) && !excluded.has(String(item.login).toLowerCase()));

  const base = String(rawBaseUrl || DEFAULT_RAW_BASE_URL).replace(/\/+$/, "");
  const hashQuery = bannerHash ? `?v=${encodeURIComponent(bannerHash)}` : "";
  const darkBannerUrl = `${base}/docs/assets/contributors/isles-dark.svg${hashQuery}`;
  const lightBannerUrl = `${base}/docs/assets/contributors/isles-light.svg${hashQuery}`;

  const groupFeedback = groupMembers.reduce((sum, item) => sum + (Number(item.feedback) || 0), 0);
  const communityIssues = Number(dataset?.stats?.totalIssues) || 0;
  const totalFeedback = communityIssues + groupFeedback;
  const totalCommits = Number(dataset?.stats?.totalCommits) || 0;
  const stars = Number(dataset?.stats?.stars) || 0;
  const totalPeople = countUniqueContributors({ codeContributors: codeAll, reporters, groupMembers }, plugins);

  const sections = [];

  sections.push([
    `<p align="center">`,
    `  <picture>`,
    `    <source media="(prefers-color-scheme: dark)" srcset="${darkBannerUrl}" />`,
    `    <source media="(prefers-color-scheme: light)" srcset="${lightBannerUrl}" />`,
    `    <img alt="浮屿群岛 · Fuyu Contributors" src="${darkBannerUrl}" width="100%" />`,
    `  </picture>`,
    `</p>`,
  ].join("\n"));

  sections.push([
    `<p align="center">`,
    `  <strong>每一座小岛，都曾替浮屿挡过一次浪。</strong><br />`,
    `  <sub>Every isle has shaped Fuyu — thank you to everyone who wrote code, built plugins, filed issues, and shared feedback.</sub>`,
    `</p>`,
    ``,
    `<table align="center">`,
    `  <tr>`,
    `    <td align="center"><strong>${totalPeople}</strong><br /><sub>贡献者 / Contributors</sub></td>`,
    `    <td align="center"><strong>${totalCommits.toLocaleString("en-US")}</strong><br /><sub>提交 / Commits</sub></td>`,
    `    <td align="center"><strong>${totalFeedback.toLocaleString("en-US")}</strong><br /><sub>议题 ${communityIssues} + 群反馈 ${groupFeedback} / Feedback</sub></td>`,
    `    <td align="center"><strong>${stars.toLocaleString("en-US")}</strong><br /><sub>GitHub Stars</sub></td>`,
    `  </tr>`,
    `</table>`,
  ].join("\n"));

  const featuredTiers = new Set(["origin", "maintainer", "core"]);
  const featured = codeAll.filter((item) => featuredTiers.has(item.tier));
  const otherCode = codeAll.filter((item) => !featuredTiers.has(item.tier));

  if (featured.length > 0) {
    const cards = featured.map((item) => {
      const roleZh = item.role?.["zh-CN"] || "";
      const roleEn = item.role?.en || "";
      const roleLine = roleZh || roleEn ? `<br /><sub>${escapeHtml([roleZh, roleEn].filter(Boolean).join(" · "))}</sub>` : "";
      const statParts = [`${item.commits} commits`];
      if (item.issues > 0) statParts.push(`${item.issues} issues`);
      const sumZh = item.summary?.["zh-CN"] ? `<br /><br /><sub>${escapeHtml(item.summary["zh-CN"])}</sub>` : "";
      const sumEn = item.summary?.en ? `<br /><sub><em>${escapeHtml(item.summary.en)}</em></sub>` : "";
      return [
        `<a href="https://github.com/${encodeURIComponent(item.login)}">${ghAvatarImg(item.login, 72)}</a>`,
        `<br />${ghProfileLink(item.login)}${roleLine}`,
        `<br /><code>${statParts.join(" · ")}</code>${sumZh}${sumEn}`,
      ].join("");
    });
    sections.push([`## 🌟 起源与主创 / Origin & Maintainers`, "", renderHtmlGrid(cards, 3)].join("\n"));
  }

  if (otherCode.length > 0) {
    const cells = otherCode.map((item) => {
      const sumZh = item.summary?.["zh-CN"] ? `<br /><sub>${escapeHtml(item.summary["zh-CN"])}</sub>` : "";
      return [
        `<a href="https://github.com/${encodeURIComponent(item.login)}">${ghAvatarImg(item.login, 52)}</a>`,
        `<br />${ghProfileLink(item.login)}`,
        `<br /><sub>${item.commits} commits</sub>${sumZh}`,
      ].join("");
    });
    sections.push([`## 💻 代码贡献者 / Code Contributors (${codeAll.length})`, "", renderHtmlGrid(cells, 6)].join("\n"));
  }

  if (reporters.length > 0 && compact) {
    const names = reporters.map((item) => `${ghProfileLink(item.login)} <sub>${item.issues}</sub>`).join(" · ");
    sections.push([`## 🧭 反馈与测试 / Feedback & Testing (${reporters.length})`, "", compactList(names, reporters.length)].join("\n"));
  } else if (reporters.length > 0) {
    const cells = reporters.map((item) => [
      `<a href="https://github.com/${encodeURIComponent(item.login)}">${ghAvatarImg(item.login, 44)}</a>`,
      `<br />${ghProfileLink(item.login)}`,
      `<br /><sub>${item.issues} issue${item.issues > 1 ? "s" : ""}</sub>`,
    ].join(""));
    sections.push([`## 🧭 反馈与测试 / Feedback & Testing (${reporters.length})`, "", renderHtmlGrid(cells, 8)].join("\n"));
  }

  if (groupMembers.length > 0 && compact) {
    const names = groupMembers.map((item) => `<strong>${escapeHtml(item.name)}</strong> <sub>${item.feedback}</sub>`).join(" · ");
    sections.push([`## 💬 微信群伙伴 / WeChat Community (${groupMembers.length})`, "", compactList(names, groupMembers.length)].join("\n"));
  } else if (groupMembers.length > 0) {
    const cells = groupMembers.map((item) => {
      const safeName = escapeHtml(item.name);
      const img = item.avatar
        ? `<img src="${base}/src/desktop/ui/features/updater/contributors/data/avatars/${encodeURIComponent(item.avatar)}" width="44" height="44" alt="${safeName}" style="border-radius:50%;" /><br />`
        : "";
      return `${img}<strong>${safeName}</strong><br /><sub>${item.feedback} 条反馈</sub>`;
    });
    const commZh = dataset?.community?.["zh-CN"] || "";
    const commEn = dataset?.community?.en || "";
    const commNote = commZh || commEn
      ? `\n\n> ${escapeHtml(commZh)}${commEn ? `\n> <sub>${escapeHtml(commEn)}</sub>` : ""}`
      : "";
    sections.push([`## 💬 微信群伙伴 / WeChat Community (${groupMembers.length})`, "", renderHtmlGrid(cells, 8) + commNote].join("\n"));
  }

  if (plugins.length > 0) {
    const cells = plugins.map((item) => [
      `<a href="https://github.com/${encodeURIComponent(item.login)}">${ghAvatarImg(item.login, 48)}</a>`,
      `<br />${ghProfileLink(item.login)}`,
      `<br /><sub>${item.contributions} contrib${item.contributions > 1 ? "s" : ""}</sub>`,
    ].join(""));
    sections.push([
      `## 🧩 插件作者 / Plugin Authors (${plugins.length})`,
      "",
      `<sub>来自 <a href="${PLUGINS_REPO_URL}">TixXin/fuyu-plugins</a> 等插件仓库 / From Fuyu plugin repositories</sub>`,
      "",
      renderHtmlGrid(cells, 6),
    ].join("\n"));
  }

  const recent = selectRecentNewcomers(
    { codeContributors: codeAll, reporters, groupMembers, generatedAt: dataset?.generatedAt },
    { referenceDate, days: 30, excluded: notes.excluded },
  );
  if (recent.length > 0) {
    const rows = recent.map((entry) => {
      const label = entry.github ? ghProfileLink(entry.github) : `<strong>${escapeHtml(entry.name)}</strong>`;
      return `- ${label} · ${entry.kindZh} / ${entry.kindEn} · \`${entry.firstDate}\``;
    });
    sections.push([`## ✨ 新面孔 / New Faces (最近 30 天 · Last 30 Days)`, "", ...rows].join("\n"));
  }

  const milestones = Array.isArray(dataset?.milestones) ? dataset.milestones : [];
  if (milestones.length > 0) {
    const items = milestones.map((m) => {
      const titleZh = m.title?.["zh-CN"] || "";
      const titleEn = m.title?.en || "";
      const descZh = m.desc?.["zh-CN"] || "";
      const descEn = m.desc?.en || "";
      const people = Array.isArray(m.peopleIds) && m.peopleIds.length > 0
        ? ` — ${m.peopleIds.filter((id) => !excluded.has(String(id).toLowerCase())).map((id) => ghProfileLink(id)).join("、")}`
        : "";
      return `- **\`${escapeHtml(m.date)}\` ${escapeHtml(titleZh)}** / ${escapeHtml(titleEn)}${people}<br /><sub>${escapeHtml(descZh)}${descEn ? ` · ${escapeHtml(descEn)}` : ""}</sub>`;
    });
    sections.push([
      `## 🗓️ 时间线 / Timeline`,
      "",
      `<details>`,
      `<summary>展开查看浮屿成长里程碑 / Expand project milestones (${milestones.length})</summary>`,
      "",
      ...items,
      "",
      `</details>`,
    ].join("\n"));
  }

  sections.push([
    `## 🤝 怎样上榜 / 不想上榜 · How to Join & Opt-out`,
    "",
    `- **参与共建 / Join in**：向 <a href="${REPO_URL}">TixXin/fuyu</a> 提交 PR 或反馈 Issue，在 <a href="${PLUGINS_REPO_URL}">TixXin/fuyu-plugins</a> 发布插件，或在浮屿微信用户群提出建议与截图，都会在每日同步后自动出现在本名册与 App「设置 → 关于 → 贡献者」中。`,
    `- **不想出现在名册 / Request removal**：随时 <a href="${REPO_URL}/issues/new">提交一个 Issue</a> 或在微信群里告诉维护者，我们会将对应标识加入 <code>excluded</code> 名单并清除头像，后续自动更新也不会再恢复展示。`,
    `- **保留上榜但不想被自动提及 / Opt out of @-mentions**：同样提 Issue 或私信维护者，加入 <code>noMention</code> 名单即可静默展示、不再发送欢迎提及。`,
  ].join("\n"));

  const updatedAt = dataset?.generatedAt || referenceDate || new Date().toISOString().slice(0, 10);
  const marker = formatShowcaseMarker(markerState);
  sections.push([
    `---`,
    "",
    `<sub>最后更新 / Last updated: <code>${escapeHtml(updatedAt)}</code> · 数据来源 / Sources: <a href="${REPO_URL}">TixXin/fuyu</a>、<a href="${PLUGINS_REPO_URL}">TixXin/fuyu-plugins</a>、微信社区反馈 · 每天自动更新 / Updated automatically every day.</sub>`,
    "",
    marker,
  ].join("\n"));

  return `${sections.join("\n\n")}\n`;
}

export function diffShowcaseSections(previousBody, nextBody) {
  const splitSections = (text) => {
    const map = new Map();
    const lines = String(text || "").replace(/\r\n/g, "\n").split("\n");
    let current = "横幅与概览 / Header";
    let buf = [];
    for (const line of lines) {
      if (line.startsWith("## ")) {
        map.set(current, buf.join("\n").trim());
        current = line.slice(3).trim();
        buf = [line];
      } else {
        buf.push(line);
      }
    }
    map.set(current, buf.join("\n").trim());
    return map;
  };
  const prev = splitSections(previousBody);
  const next = splitSections(nextBody);
  const changed = [];
  for (const [title, content] of next.entries()) {
    if (prev.get(title) !== content) changed.push(title);
  }
  for (const title of prev.keys()) {
    if (!next.has(title)) changed.push(`${title} (removed)`);
  }
  return changed;
}

export function renderShowcaseBodyWithinLimit(options = {}, limit = SHOWCASE_BODY_LIMIT) {
  const full = renderShowcaseBody(options);
  if (full.length <= limit) return full;
  const compact = renderShowcaseBody({ ...options, compact: true });
  if (compact.length <= limit) return compact;
  throw new Error(`Showcase body is ${compact.length} characters even in compact form (limit ${limit}); nothing was written`);
}
