export const INDEX_URL = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json";

const CATEGORY_MAP = {
  productivity: "efficiency",
  utilities: "tools",
  developer: "dev",
  information: "info",
  messages: "info",
  todos: "todo",
  media: "media",
};
const CATEGORY_ORDER = ["productivity", "utilities", "developer", "todos", "information", "media", "messages"];
const SEMVER = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+.*)?$/;

function parseVersion(text) {
  const match = SEMVER.exec(String(text));
  if (!match) return null;
  return { core: [Number(match[1]), Number(match[2]), Number(match[3])], pre: match[4] ?? null };
}

export function compareVersions(a, b) {
  const left = parseVersion(a);
  const right = parseVersion(b);
  if (!left || !right) return String(a).localeCompare(String(b));
  for (let i = 0; i < 3; i += 1) {
    if (left.core[i] !== right.core[i]) return left.core[i] - right.core[i];
  }
  if (left.pre === right.pre) return 0;
  if (left.pre === null) return 1;
  if (right.pre === null) return -1;
  return left.pre < right.pre ? -1 : 1;
}

export function pickVersion(versions) {
  const stable = versions.filter((entry) => parseVersion(entry.version)?.pre === null);
  const pool = stable.length > 0 ? stable : versions;
  return pool.reduce((best, entry) => (best === null || compareVersions(entry.version, best.version) > 0 ? entry : best), null);
}

function httpsUrl(value) {
  if (typeof value !== "string") return null;
  try {
    const url = new URL(value.trim());
    return url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}

export function fundingUrl(manifest) {
  const raw = manifest?.funding;
  if (typeof raw === "string") return httpsUrl(raw);
  if (Array.isArray(raw)) {
    for (const item of raw) {
      const url = httpsUrl(typeof item === "string" ? item : item?.url);
      if (url) return url;
    }
    return null;
  }
  return httpsUrl(raw?.url);
}

function pickCategory(categories) {
  const list = Array.isArray(categories) ? categories : [];
  const first = CATEGORY_ORDER.find((name) => list.includes(name));
  return CATEGORY_MAP[first] ?? "tools";
}

function text(map, lang, fallback) {
  const value = map?.[lang] ?? map?.en ?? map?.["zh-CN"];
  return typeof value === "string" && value.trim() !== "" ? value.trim() : fallback;
}

export function toPlugin(raw) {
  const entry = pickVersion(raw.versions ?? []);
  if (!entry) return null;
  const match = /^@([^/]+)\/(.+)$/.exec(raw.name);
  if (!match) return null;
  const [, scope, id] = match;
  const manifest = entry.manifest ?? {};
  const github = String(raw.publisher?.github ?? scope);
  const tier = raw.curation?.tier ?? (raw.publisher?.official ? "official" : "community");
  return {
    name: raw.name,
    id: `${scope}/${id}`,
    scope,
    nameZh: text(manifest.displayName, "zh-CN", id),
    nameEn: text(manifest.displayName, "en", id),
    descZh: text(manifest.description, "zh-CN", ""),
    descEn: text(manifest.description, "en", ""),
    author: github,
    authorUrl: `https://github.com/${encodeURIComponent(github)}`,
    official: raw.publisher?.official === true,
    verified: Boolean(raw.publisher?.verified) || tier === "verified",
    tier,
    installs: Number.isSafeInteger(raw.stats?.installs) ? raw.stats.installs : 0,
    version: entry.version,
    publishedAt: entry.publishedAt ?? null,
    network: Array.isArray(manifest.network) && manifest.network.length > 0,
    category: pickCategory(manifest.categories),
    keywords: Array.isArray(manifest.keywords) ? manifest.keywords.filter((k) => typeof k === "string") : [],
    platforms: Array.isArray(entry.platforms) ? entry.platforms : [],
    repository: httpsUrl(entry.repository),
    funding: fundingUrl(manifest),
    iconSource: httpsUrl(entry.icon?.url) ? { url: httpsUrl(entry.icon.url), sha256: String(entry.icon.sha256 ?? "") } : null,
    installLink: `fuyu://market/install/${raw.name}`,
    likes: null,
  };
}

export function isUsableIndex(doc) {
  return Boolean(doc) && doc.format === 3 && Array.isArray(doc.plugins) && doc.plugins.length > 0;
}

export function buildPluginsData(doc, source = INDEX_URL) {
  if (!isUsableIndex(doc)) throw new Error("index.v3.json has no usable plugin list");
  const plugins = doc.plugins
    .map(toPlugin)
    .filter(Boolean)
    .sort((a, b) => b.installs - a.installs || a.name.localeCompare(b.name));
  return { source, serial: doc.serial ?? null, generatedAt: doc.generatedAt ?? null, plugins };
}
