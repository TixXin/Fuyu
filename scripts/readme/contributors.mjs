import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
export const CONTRIBUTORS_SVG_PATH = path.join(here, "..", "..", "docs", "assets", "readme", "contributors.svg");
export const CONTRIBUTOR_REPOS = ["TixXin/fuyu", "TixXin/fuyu-plugins"];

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

export function isHumanContributor(item) {
  if (!item || typeof item.login !== "string" || !item.login.trim()) return false;
  if (item.type && item.type !== "User") return false;
  return !item.login.endsWith("[bot]");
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
} = {}) {
  const repoLists = [];
  for (const repo of repos) {
    repoLists.push(await fetchRepoContributors(repo, { token, fetchImpl }));
  }
  const merged = mergeContributors(repoLists);
  const withAvatars = [];
  for (const contributor of merged) {
    withAvatars.push(await fetchAvatar(contributor, { fetchImpl }));
  }
  return {
    contributors: merged,
    svg: renderContributorsSvg(withAvatars),
  };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { contributors, svg } = await buildContributorsSvg();
  const previous = existsSync(CONTRIBUTORS_SVG_PATH)
    ? readFileSync(CONTRIBUTORS_SVG_PATH, "utf8").replace(/\r\n/g, "\n")
    : "";
  if (previous === svg) {
    console.log(`[readme:contributors] unchanged (${contributors.length} contributors: ${contributors.map((c) => c.login).join(", ")})`);
  } else {
    writeFileSync(CONTRIBUTORS_SVG_PATH, svg);
    console.log(`[readme:contributors] updated (${contributors.length} contributors: ${contributors.map((c) => c.login).join(", ")})`);
  }
}
