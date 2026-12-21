export const SHOWCASE_BODY_VERSION = 1;
export const SHOWCASE_LABEL = "contributors-showcase";
export const SHOWCASE_TITLE = "🏝️ 浮屿群岛 · 贡献者名册 / Fuyu Contributors";
export const MAX_MENTIONS_PER_COMMENT = 10;
export const DEFAULT_MAINTAINERS = ["TixXin"];
export const DEFAULT_RAW_BASE_URL = "https://raw.githubusercontent.com/TixXin/fuyu/main";

const MARKER_RE = /<!--\s*fuyu-contributors:v(\d+)\s+(\{[\s\S]*?\})\s*-->/;

export function normalizeSet(list) {
  const out = new Set();
  for (const item of Array.isArray(list) ? list : []) {
    const text = String(item ?? "").trim().toLowerCase();
    if (text) out.add(text);
  }
  return out;
}

export function isBotLogin(login, botIds) {
  const lower = String(login ?? "").trim().toLowerCase();
  if (!lower) return true;
  if (lower.endsWith("[bot]") || lower.includes("[bot]")) return true;
  return botIds.has(lower);
}

function dedupeLogins(list) {
  const map = new Map();
  for (const item of Array.isArray(list) ? list : []) {
    const text = String(item ?? "").trim();
    if (!text) continue;
    const key = text.toLowerCase();
    if (!map.has(key)) map.set(key, text);
  }
  return [...map.values()].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
}

export function parseShowcaseMarker(body) {
  const text = typeof body === "string" ? body : "";
  const match = text.match(MARKER_RE);
  if (!match) {
    return { found: false, version: 1, mentioned: [], bodyVersion: 0 };
  }
  const version = Number(match[1]) || 1;
  try {
    const parsed = JSON.parse(match[2]);
    const mentioned = dedupeLogins(parsed?.mentioned);
    const bodyVersion = Number(parsed?.bodyVersion) || 0;
    return { found: true, version, mentioned, bodyVersion };
  } catch {
    return { found: false, version, mentioned: [], bodyVersion: 0 };
  }
}

export function formatShowcaseMarker({ mentioned = [], bodyVersion = SHOWCASE_BODY_VERSION } = {}) {
  const payload = {
    mentioned: dedupeLogins(mentioned),
    bodyVersion: Number(bodyVersion) || SHOWCASE_BODY_VERSION,
  };
  return `<!-- fuyu-contributors:v1 ${JSON.stringify(payload)} -->`;
}

export function selectNewMentions({
  dataset,
  pluginContributors = [],
  notes = {},
  mentionedLogins = [],
  maintainers = DEFAULT_MAINTAINERS,
} = {}) {
  const excluded = normalizeSet(notes.excluded);
  const noMention = normalizeSet(notes.noMention);
  const mentioned = normalizeSet(mentionedLogins);
  const maintainerSet = normalizeSet(maintainers);
  const botIds = normalizeSet([
    ...(Array.isArray(dataset?.bots) ? dataset.bots.map((b) => b?.id || b?.name) : []),
    ...(Array.isArray(notes?.bots) ? notes.bots.map((b) => b?.id || b?.name) : []),
  ]);

  const byKey = new Map();
  const ensure = (login) => {
    const clean = String(login ?? "").trim();
    const key = clean.toLowerCase();
    if (!byKey.has(key)) {
      byKey.set(key, {
        login: clean,
        commits: 0,
        issues: 0,
        pluginContributions: 0,
        pluginRepos: [],
        tier: "",
        summaryZh: "",
        summaryEn: "",
      });
    }
    return byKey.get(key);
  };

  for (const item of Array.isArray(dataset?.codeContributors) ? dataset.codeContributors : []) {
    if (!item?.login) continue;
    if (item.tier === "maintainer") maintainerSet.add(String(item.login).trim().toLowerCase());
    const rec = ensure(item.login);
    rec.commits = Math.max(rec.commits, Number(item.commits) || 0);
    rec.issues = Math.max(rec.issues, Number(item.issues) || 0);
    rec.tier = item.tier || rec.tier;
    if (item.summary?.["zh-CN"]) rec.summaryZh = item.summary["zh-CN"];
    if (item.summary?.en) rec.summaryEn = item.summary.en;
  }

  for (const item of Array.isArray(dataset?.reporters) ? dataset.reporters : []) {
    if (!item?.login) continue;
    const rec = ensure(item.login);
    rec.issues = Math.max(rec.issues, Number(item.issues) || 0);
  }

  for (const item of Array.isArray(pluginContributors) ? pluginContributors : []) {
    if (!item?.login) continue;
    if (item.type && item.type !== "User") continue;
    const rec = ensure(item.login);
    rec.pluginContributions += Number(item.contributions) || 1;
    if (item.repo && !rec.pluginRepos.includes(item.repo)) {
      rec.pluginRepos.push(item.repo);
    }
  }

  const skipped = { maintainer: [], bot: [], excluded: [], noMention: [], alreadyMentioned: [] };
  const newcomers = [];

  for (const [key, rec] of byKey.entries()) {
    if (isBotLogin(rec.login, botIds)) {
      skipped.bot.push(rec.login);
      continue;
    }
    if (maintainerSet.has(key)) {
      skipped.maintainer.push(rec.login);
      continue;
    }
    if (excluded.has(key)) {
      skipped.excluded.push(rec.login);
      continue;
    }
    if (noMention.has(key)) {
      skipped.noMention.push(rec.login);
      continue;
    }
    if (mentioned.has(key)) {
      skipped.alreadyMentioned.push(rec.login);
      continue;
    }
    newcomers.push(rec);
  }

  const rankOf = (rec) => (rec.commits > 0 ? 0 : rec.pluginContributions > 0 ? 1 : 2);
  const weightOf = (rec) => rec.commits * 10 + rec.pluginContributions * 5 + rec.issues;
  newcomers.sort((a, b) => rankOf(a) - rankOf(b) || weightOf(b) - weightOf(a) || a.login.toLowerCase().localeCompare(b.login.toLowerCase()));

  return { newcomers, skipped };
}

export function chunkMentions(entries, maxPerComment = MAX_MENTIONS_PER_COMMENT) {
  const limit = Math.max(1, Math.floor(Number(maxPerComment) || MAX_MENTIONS_PER_COMMENT));
  const list = Array.isArray(entries) ? entries : [];
  const chunks = [];
  for (let i = 0; i < list.length; i += limit) {
    chunks.push(list.slice(i, i + limit));
  }
  return chunks;
}

function describeContribution(entry) {
  const zh = [];
  const en = [];
  if (entry.commits > 0) {
    zh.push(`提交代码（${entry.commits} 次 commit）`);
    en.push(`${entry.commits} commit${entry.commits > 1 ? "s" : ""}`);
  }
  if (entry.pluginContributions > 0) {
    zh.push(`贡献插件仓库（${entry.pluginContributions} 次贡献）`);
    en.push(`plugin repo (${entry.pluginContributions})`);
  }
  if (entry.issues > 0) {
    zh.push(`提交反馈与议题（${entry.issues} 条 issue）`);
    en.push(`${entry.issues} issue${entry.issues > 1 ? "s" : ""}`);
  }
  const detailZh = entry.summaryZh ? ` — ${entry.summaryZh}` : "";
  const detailEn = entry.summaryEn ? ` — ${entry.summaryEn}` : "";
  return {
    zh: `${zh.join("、") || "参与浮屿社区建设"}${detailZh}`,
    en: `${en.join(", ") || "community contribution"}${detailEn}`,
  };
}

export function renderWelcomeComment(batch, { batchIndex = 0, totalBatches = 1 } = {}) {
  const suffix = totalBatches > 1 ? ` (${batchIndex + 1}/${totalBatches})` : "";
  const lines = [
    `### 🌊 欢迎新伙伴登上浮屿群岛！/ Welcome to Fuyu Archipelago!${suffix}`,
    "",
    "感谢你们第一次出现在浮屿贡献者名册里，每一份代码、插件和反馈都在帮这座小岛变得更好：",
    "Thank you for joining the Fuyu Contributors list for the first time:",
    "",
  ];
  for (const entry of batch) {
    const desc = describeContribution(entry);
    lines.push(`- @${entry.login} — ${desc.zh} / ${desc.en}`);
  }
  lines.push(
    "",
    "---",
    "<sub>这是一条自动欢迎提醒，每位伙伴只会在首次上榜时被提醒一次。如不想被自动提及或希望从名册移除，欢迎在仓库提 issue 告知我们。 · Automated one-time welcome notice. Open an issue anytime to opt out of mentions or be removed.</sub>",
  );
  return `${lines.join("\n")}\n`;
}
