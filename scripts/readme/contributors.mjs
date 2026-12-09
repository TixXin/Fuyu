import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
export const CONTRIBUTORS_SVG_PATH = path.join(here, "..", "..", "docs", "assets", "readme", "contributors.svg");
export const PLUGIN_COAUTHORS_PATH = path.join(here, "..", "..", "docs", "assets", "readme", "plugin-coauthors.json");
export const CONTRIBUTOR_REPOS = ["TixXin/fuyu", "TixXin/fuyu-plugins"];
const DEFAULT_COMMIT_SUBJECT = "docs(readme): refresh contributor avatars";

const CELL = 64;
const GAP = 4;
const COLUMNS = 12;
const AVATAR_SIZE = 128;
const RIM = "#8b949e";
const ALLOWED_MIME = new Set(["image/jpeg", "image/png", "image/webp", "image/gif"]);

function escapeXml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function contributorKey(item) {
  if (typeof item?.id === "number" && Number.isFinite(item.id) && item.id > 0) {
    return `id:${item.id}`;
  }
  return `login:${String(item?.login ?? "").trim().toLowerCase()}`;
}

function compareCoauthors(a, b) {
  const aId = typeof a.id === "number" && Number.isFinite(a.id) ? a.id : Number.MAX_SAFE_INTEGER;
  const bId = typeof b.id === "number" && Number.isFinite(b.id) ? b.id : Number.MAX_SAFE_INTEGER;
  if (aId !== bId) return aId - bId;
  return a.login.toLowerCase().localeCompare(b.login.toLowerCase());
}

export function isHumanContributor(item) {
  if (!item || typeof item.login !== "string" || !item.login.trim()) return false;
  if (item.type && item.type !== "User") return false;
  return !item.login.endsWith("[bot]");
}

export function selectNewPluginCoauthors(mainRepoContributors, extraRepoLists, existingCoauthors = []) {
  const mainKeys = new Set();
  for (const item of Array.isArray(mainRepoContributors) ? mainRepoContributors : []) {
    if (!isHumanContributor(item)) continue;
    mainKeys.add(contributorKey(item));
  }

  const nextByKey = new Map();
  for (const entry of Array.isArray(existingCoauthors) ? existingCoauthors : []) {
    if (!entry || typeof entry.login !== "string" || !entry.login.trim()) continue;
    if (typeof entry.id !== "number" || !Number.isFinite(entry.id) || entry.id <= 0) continue;
    const normalized = { id: entry.id, login: entry.login.trim() };
    const key = contributorKey(normalized);
    if (!nextByKey.has(key)) {
      nextByKey.set(key, normalized);
    }
  }

  const newlyCredited = [];
  for (const list of Array.isArray(extraRepoLists) ? extraRepoLists : []) {
    if (!Array.isArray(list)) continue;
    for (const item of list) {
      if (!isHumanContributor(item)) continue;
      if (typeof item.id !== "number" || !Number.isFinite(item.id) || item.id <= 0) continue;
      const login = item.login.trim();
      const key = contributorKey(item);
      if (mainKeys.has(key) || nextByKey.has(key)) continue;
      const entry = { id: item.id, login };
      nextByKey.set(key, entry);
      newlyCredited.push(entry);
    }
  }

  newlyCredited.sort(compareCoauthors);
  const nextCoauthors = [...nextByKey.values()].sort(compareCoauthors);
  return { newlyCredited, nextCoauthors };
}

export function formatCoAuthorTrailers(coauthors) {
  const trailers = [];
  for (const entry of Array.isArray(coauthors) ? coauthors : []) {
    if (!entry || typeof entry.id !== "number" || !Number.isFinite(entry.id) || entry.id <= 0) continue;
    const login = typeof entry.login === "string" ? entry.login.trim() : "";
    if (!login || /[\r\n<>]/.test(login)) continue;
    trailers.push(`Co-authored-by: ${login} <${entry.id}+${login}@users.noreply.github.com>`);
  }
  return trailers;
}

export function buildCommitMessage(subject, coauthors = []) {
  const trailers = formatCoAuthorTrailers(coauthors);
  if (trailers.length === 0) return `${subject}\n`;
  return `${subject}\n\n${trailers.join("\n")}\n`;
}

export function readPluginCoauthors(filePath = PLUGIN_COAUTHORS_PATH) {
  if (!existsSync(filePath)) return [];
  const parsed = JSON.parse(readFileSync(filePath, "utf8"));
  if (!Array.isArray(parsed)) {
    throw new Error(`Expected JSON array in ${filePath}`);
  }
  return parsed;
}

export function serializePluginCoauthors(entries) {
  return `${JSON.stringify(entries, null, 2)}\n`;
}

export function mergeContributors(repoLists) {
  const byKey = new Map();
  let order = 0;
  for (const list of repoLists) {
    if (!Array.isArray(list)) continue;
    for (const item of list) {
      if (!isHumanContributor(item)) continue;
      const key = item.id != null ? `id:${item.id}` : `login:${item.login.toLowerCase()}`;
      const count = Number(item.contributions) || 0;
      const existing = byKey.get(key);
      if (existing) {
        existing.contributions += count;
      } else {
        byKey.set(key, {
          id: item.id ?? null,
          login: item.login,
          avatarUrl: item.avatar_url ?? "",
          contributions: count,
          order: order++,
        });
      }
    }
  }
  return [...byKey.values()].sort((a, b) => b.contributions - a.contributions || a.order - b.order);
}

export function avatarFetchUrl(contributor, size = AVATAR_SIZE) {
  if (typeof contributor.id === "number" && Number.isFinite(contributor.id)) {
    return `https://avatars.githubusercontent.com/u/${contributor.id}?s=${size}&v=4`;
  }
  const url = new URL(contributor.avatarUrl);
  url.searchParams.set("s", String(size));
  return url.toString();
}

export function renderContributorsSvg(contributors, { columns = COLUMNS, cell = CELL, gap = GAP } = {}) {
  if (!Array.isArray(contributors) || contributors.length === 0) {
    throw new Error("Cannot render contributors.svg with an empty contributor list");
  }
  const cols = Math.min(contributors.length, columns);
  const rows = Math.ceil(contributors.length / columns);
  const width = cols * cell + (cols - 1) * gap;
  const height = rows * cell + (rows - 1) * gap;
  const center = cell / 2;
  const radius = center - 0.5;
  const items = contributors.map((entry, index) => {
    const col = index % columns;
    const row = Math.floor(index / columns);
    const x = col * (cell + gap);
    const y = row * (cell + gap);
    const mime = ALLOWED_MIME.has(entry.mime) ? entry.mime : "image/png";
    return [
      `  <g transform="translate(${x} ${y})">`,
      `    <title>${escapeXml(entry.login)}</title>`,
      `    <image width="${cell}" height="${cell}" clip-path="url(#avatar)" href="data:${mime};base64,${entry.base64}"/>`,
      `    <circle cx="${center}" cy="${center}" r="${radius}" fill="none" stroke="${RIM}" stroke-opacity=".35"/>`,
      `  </g>`,
    ].join("\n");
  });
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="Contributors">`,
    `  <defs>`,
    `    <clipPath id="avatar">`,
    `      <circle cx="${center}" cy="${center}" r="${radius}"/>`,
    `    </clipPath>`,
    `  </defs>`,
    ...items,
    `</svg>`,
    ``,
  ].join("\n");
}

async function fetchGitHubJson(url, token, fetchImpl = fetch) {
  const baseHeaders = {
    Accept: "application/vnd.github+json",
    "User-Agent": "fuyu-readme-contributors",
  };
  const attempt = (authToken) =>
    fetchImpl(url, {
      headers: authToken ? { ...baseHeaders, Authorization: `Bearer ${authToken}` } : baseHeaders,
    });
  let res = await attempt(token);
  if (token && (res.status === 401 || res.status === 403)) {
    res = await attempt("");
  }
  if (!res.ok) {
    throw new Error(`GitHub API ${url} failed with HTTP ${res.status}`);
  }
  return res.json();
}

export async function fetchRepoContributors(repo, { token = "", fetchImpl = fetch } = {}) {
  const all = [];
  for (let page = 1; page <= 20; page++) {
    const url = `https://api.github.com/repos/${repo}/contributors?per_page=100&page=${page}`;
    const batch = await fetchGitHubJson(url, token, fetchImpl);
    if (!Array.isArray(batch) || batch.length === 0) break;
    all.push(...batch);
    if (batch.length < 100) break;
  }
  return all;
}

async function fetchAvatar(contributor, { fetchImpl = fetch } = {}) {
  const url = avatarFetchUrl(contributor);
  const res = await fetchImpl(url, {
    headers: { "User-Agent": "fuyu-readme-contributors" },
  });
  if (!res.ok) {
    throw new Error(`Avatar fetch for ${contributor.login} (${url}) failed with HTTP ${res.status}`);
  }
  const rawType = (res.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
  const mime = ALLOWED_MIME.has(rawType) ? rawType : "image/png";
  const bytes = Buffer.from(await res.arrayBuffer());
  if (bytes.length === 0) {
    throw new Error(`Avatar fetch for ${contributor.login} returned empty body`);
  }
  return {
    login: contributor.login,
    mime,
    base64: bytes.toString("base64"),
  };
}

export async function buildContributorsSvg({
  repos = CONTRIBUTOR_REPOS,
  token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || "",
  fetchImpl = fetch,
  existingCoauthors = [],
} = {}) {
  const repoLists = [];
  for (const repo of repos) {
    repoLists.push(await fetchRepoContributors(repo, { token, fetchImpl }));
  }
  const merged = mergeContributors(repoLists);
  const { newlyCredited, nextCoauthors } = selectNewPluginCoauthors(
    repoLists[0] ?? [],
    repoLists.slice(1),
    existingCoauthors,
  );
  const withAvatars = [];
  for (const contributor of merged) {
    withAvatars.push(await fetchAvatar(contributor, { fetchImpl }));
  }
  return {
    contributors: merged,
    svg: renderContributorsSvg(withAvatars),
    newlyCredited,
    nextCoauthors,
  };
}

function parseCliArgs(argv) {
  let commitMsgOut = "";
  let commitSubject = DEFAULT_COMMIT_SUBJECT;
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--commit-msg-out" && argv[i + 1]) {
      commitMsgOut = argv[i + 1];
      i += 1;
    } else if (argv[i] === "--commit-subject" && argv[i + 1]) {
      commitSubject = argv[i + 1];
      i += 1;
    }
  }
  return { commitMsgOut, commitSubject };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { commitMsgOut, commitSubject } = parseCliArgs(process.argv.slice(2));
  const existingCoauthors = readPluginCoauthors(PLUGIN_COAUTHORS_PATH);
  const { contributors, svg, newlyCredited, nextCoauthors } = await buildContributorsSvg({
    existingCoauthors,
  });
  const previousSvg = existsSync(CONTRIBUTORS_SVG_PATH)
    ? readFileSync(CONTRIBUTORS_SVG_PATH, "utf8").replace(/\r\n/g, "\n")
    : "";
  if (previousSvg === svg) {
    console.log(`[readme:contributors] unchanged (${contributors.length} contributors: ${contributors.map((c) => c.login).join(", ")})`);
  } else {
    writeFileSync(CONTRIBUTORS_SVG_PATH, svg);
    console.log(`[readme:contributors] updated (${contributors.length} contributors: ${contributors.map((c) => c.login).join(", ")})`);
  }
  if (commitMsgOut) {
    const nextJson = serializePluginCoauthors(nextCoauthors);
    const previousJson = existsSync(PLUGIN_COAUTHORS_PATH)
      ? readFileSync(PLUGIN_COAUTHORS_PATH, "utf8").replace(/\r\n/g, "\n")
      : "";
    if (previousJson !== nextJson) {
      writeFileSync(PLUGIN_COAUTHORS_PATH, nextJson);
    }
    mkdirSync(path.dirname(path.resolve(commitMsgOut)), { recursive: true });
    writeFileSync(commitMsgOut, buildCommitMessage(commitSubject, newlyCredited));
    if (newlyCredited.length > 0) {
      console.log(`[readme:contributors] new plugin co-authors: ${newlyCredited.map((c) => c.login).join(", ")}`);
    }
  } else if (newlyCredited.length > 0) {
    console.log(`[readme:contributors] pending plugin co-authors (pass --commit-msg-out to record): ${newlyCredited.map((c) => c.login).join(", ")}`);
  }
}
