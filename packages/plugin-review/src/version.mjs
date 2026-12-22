import { companionFacts } from "./companions.mjs";
import { CODE_EXTENSIONS, readTree } from "./files.mjs";
import { readLockfile } from "./lockfile.mjs";
import { scanCode, scanIslandSurfaceCode, scanSettingsLayoutCode, scanSettingsLayoutCss } from "./scan.mjs";

const DEPENDENCY_FIELDS = ["dependencies", "optionalDependencies", "peerDependencies", "devDependencies"];
const INSTALL_HOOKS = ["preinstall", "install", "postinstall", "prepare", "prepublish", "preprepare", "postprepare"];
const UNSAFE_SVG = /<script\b|javascript:|on[a-z]+\s*=/i;

function list(value) {
  return Array.isArray(value) ? value.filter((item) => typeof item === "string") : [];
}

function readManifest(tree) {
  const entry = tree.files.get("package.json");
  if (!entry?.text) return { manifest: null, error: "missing" };
  try {
    const manifest = JSON.parse(entry.text.replace(/^\uFEFF/, ""));
    if (!manifest || typeof manifest !== "object" || Array.isArray(manifest)) return { manifest: null, error: "not an object" };
    return { manifest, error: null };
  } catch (error) {
    return { manifest: null, error: error instanceof Error ? error.message : String(error) };
  }
}

function manifestFacts(manifest) {
  const fuyu = manifest?.fuyu && typeof manifest.fuyu === "object" ? manifest.fuyu : {};
  const dependencies = {};
  for (const field of DEPENDENCY_FIELDS) {
    const value = manifest?.[field];
    if (value && typeof value === "object") for (const [name, range] of Object.entries(value)) dependencies[`${field}:${name}`] = String(range);
  }
  const scripts = {};
  for (const hook of INSTALL_HOOKS) if (typeof manifest?.scripts?.[hook] === "string") scripts[hook] = manifest.scripts[hook];
  const assetList = (field) => (Array.isArray(fuyu[field]) ? fuyu[field].filter((item) => item && typeof item === "object" && !Array.isArray(item)) : []);
  return {
    name: typeof manifest?.name === "string" ? manifest.name : null,
    version: typeof manifest?.version === "string" ? manifest.version : null,
    host: typeof fuyu.host === "string" && fuyu.host.trim() !== "" ? fuyu.host : null,
    client: fuyu.client && typeof fuyu.client === "object" && !Array.isArray(fuyu.client) ? Object.keys(fuyu.client).sort() : [],
    themes: assetList("themes"),
    mascots: assetList("mascots"),
    soundPacks: assetList("soundPacks"),
    network: list(fuyu.network).map((host) => host.toLowerCase()),
    provides: list(fuyu.provides),
    replaces: list(fuyu.replaces),
    slots: list(fuyu.slots),
    slotPoints: fuyu.slotPoints && typeof fuyu.slotPoints === "object" && !Array.isArray(fuyu.slotPoints) ? Object.keys(fuyu.slotPoints).sort() : [],
    slotPointDefs: fuyu.slotPoints,
    requires: fuyu.requires && typeof fuyu.requires === "object" && !Array.isArray(fuyu.requires) ? Object.keys(fuyu.requires).sort() : [],
    enhances: fuyu.enhances && typeof fuyu.enhances === "object" && !Array.isArray(fuyu.enhances) ? Object.keys(fuyu.enhances).sort() : [],
    extensionPoints: fuyu.extensionPoints && typeof fuyu.extensionPoints === "object" && !Array.isArray(fuyu.extensionPoints) ? Object.keys(fuyu.extensionPoints).sort() : [],
    contributes: fuyu.contributes && typeof fuyu.contributes === "object" && !Array.isArray(fuyu.contributes) ? Object.keys(fuyu.contributes).sort() : [],
    permissions: list(fuyu.permissions),
    experimental: list(fuyu.experimental),
    nodeApis: Array.isArray(fuyu.nodeApis) ? list(fuyu.nodeApis) : null,
    dependencies,
    installHooks: scripts,
    companions: companionFacts(fuyu),
  };
}

function aggregate(tree, prefix, withObfuscation) {
  const modules = new Map();
  const domains = new Map();
  const sensitive = new Map();
  const obfuscation = [];
  const layoutRedlines = [];
  const surfaceFindings = [];
  const unsafeSvgs = [];
  let hasCodeFiles = false;
  let referencesSettingsLayout = false;
  const add = (map, key, value) => {
    if (!map.has(key)) map.set(key, []);
    map.get(key).push(value);
  };
  for (const file of tree.files.values()) {
    if (!file.text) continue;
    const path = `${prefix}${file.path}`;
    if (/\.svg$/i.test(file.path) && UNSAFE_SVG.test(file.text)) {
      unsafeSvgs.push(path);
      continue;
    }
    if (/\.css$/i.test(file.path)) {
      for (const item of scanSettingsLayoutCss(file.text)) layoutRedlines.push({ ...item, file: path });
      continue;
    }
    if (!CODE_EXTENSIONS.test(file.path)) continue;
    hasCodeFiles = true;
    if (file.text.includes("settings.layout/v1")) referencesSettingsLayout = true;
    const scan = scanCode(file.text);
    for (const item of scan.modules) add(modules, item.name, { file: path, line: item.line });
    for (const item of scan.domains) add(domains, item.domain, { file: path, line: item.line, concatenated: item.concatenated });
    for (const item of scan.sensitive) add(sensitive, `${item.kind}\u0000${path}`, { ...item, file: path });
    if (withObfuscation) for (const item of scan.obfuscation) obfuscation.push({ ...item, file: path });
    for (const item of scanSettingsLayoutCode(file.text)) layoutRedlines.push({ ...item, file: path });
    for (const item of scanIslandSurfaceCode(file.text)) surfaceFindings.push({ ...item, file: path });
  }
  return { modules, domains, sensitive, obfuscation, layoutRedlines, surfaceFindings, referencesSettingsLayout, hasCodeFiles, unsafeSvgs };
}

export function scanVersion(dir, builtDir) {
  const tree = readTree(dir);
  const { manifest, error } = readManifest(tree);
  const source = aggregate(tree, "", true);
  const built = builtDir ? readTree(builtDir) : null;
  const builtScan = built ? aggregate(built, "built:", false) : null;
  const merge = (key) => {
    const map = new Map(source[key]);
    if (builtScan) for (const [k, v] of builtScan[key]) map.set(k, [...(map.get(k) ?? []), ...v]);
    return map;
  };
  return {
    dir,
    tree,
    built,
    manifestError: error,
    facts: manifestFacts(manifest),
    lock: readLockfile(tree),
    modules: merge("modules"),
    domains: merge("domains"),
    sensitive: merge("sensitive"),
    obfuscation: source.obfuscation,
    layoutRedlines: [...source.layoutRedlines, ...(builtScan?.layoutRedlines ?? [])],
    surfaceFindings: [...source.surfaceFindings, ...(builtScan?.surfaceFindings ?? [])],
    referencesSettingsLayout: source.referencesSettingsLayout || Boolean(builtScan?.referencesSettingsLayout),
    hasCodeFiles: source.hasCodeFiles || Boolean(builtScan?.hasCodeFiles),
    unsafeSvgs: [...source.unsafeSvgs, ...(builtScan?.unsafeSvgs ?? [])],
  };
}

export function emptyVersion() {
  const tree = { root: null, files: new Map(), symlinks: [] };
  return {
    dir: null,
    tree,
    built: null,
    manifestError: null,
    facts: manifestFacts(null),
    lock: { file: null, packages: new Map(), error: null },
    modules: new Map(),
    domains: new Map(),
    sensitive: new Map(),
    obfuscation: [],
    layoutRedlines: [],
    surfaceFindings: [],
    referencesSettingsLayout: false,
    hasCodeFiles: false,
    unsafeSvgs: [],
  };
}
