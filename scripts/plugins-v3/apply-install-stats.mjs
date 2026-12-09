import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export function encodeDownloadRedirectUrl(baseUrl, pluginName, version) {
  const trimmed = baseUrl.replace(/\/+$/, "");
  const cleanName = pluginName.startsWith("@") ? pluginName.slice(1) : pluginName;
  const parts = cleanName.split("/").map((segment) => encodeURIComponent(segment));
  return `${trimmed}/download/@${parts.join("/")}/${encodeURIComponent(version)}`;
}

export function mergeInstallStats(indexData, statsPayload, options = {}) {
  if (!indexData || !Array.isArray(indexData.plugins)) {
    throw new Error("Invalid index.v3.json: missing plugins array");
  }
  const incoming = statsPayload && typeof statsPayload.installs === "object" && statsPayload.installs !== null
    ? statsPayload.installs
    : {};
  const allowDecrease = Boolean(options.allowDecrease);
  const rewriteDownloadBase = typeof options.rewriteDownloadBase === "string" && options.rewriteDownloadBase.trim()
    ? options.rewriteDownloadBase.trim()
    : null;

  const updated = [];
  const skippedDecrease = [];
  const nextPlugins = indexData.plugins.map((plugin) => {
    let changed = false;
    let nextPlugin = { ...plugin };
    const rawCount = Object.prototype.hasOwnProperty.call(incoming, plugin.name) ? incoming[plugin.name] : undefined;
    if (Number.isSafeInteger(rawCount) && rawCount >= 0) {
      const currentCount = Number.isSafeInteger(plugin.stats?.installs) ? plugin.stats.installs : 0;
      if (rawCount < currentCount && !allowDecrease) {
        skippedDecrease.push({ name: plugin.name, current: currentCount, incoming: rawCount });
      } else if (rawCount !== plugin.stats?.installs) {
        nextPlugin = {
          ...nextPlugin,
          stats: {
            ...(plugin.stats && typeof plugin.stats === "object" ? plugin.stats : {}),
            installs: rawCount,
          },
        };
        updated.push({ name: plugin.name, previous: plugin.stats?.installs ?? null, next: rawCount });
        changed = true;
      }
    }

    if (rewriteDownloadBase && Array.isArray(plugin.versions)) {
      const nextVersions = plugin.versions.map((entry) => {
        if (!entry || typeof entry.version !== "string") return entry;
        const target = encodeDownloadRedirectUrl(rewriteDownloadBase, plugin.name, entry.version);
        if (entry.url === target) return entry;
        changed = true;
        return { ...entry, url: target };
      });
      if (changed) nextPlugin = { ...nextPlugin, versions: nextVersions };
    }

    return nextPlugin;
  });

  return {
    index: { ...indexData, plugins: nextPlugins },
    updated,
    skippedDecrease,
    changed: updated.length > 0 || (rewriteDownloadBase !== null && JSON.stringify(nextPlugins) !== JSON.stringify(indexData.plugins)),
  };
}

function parseCliArgs(argv) {
  const options = {
    indexPath: null,
    statsFile: null,
    statsUrl: null,
    tokenEnv: null,
    rewriteDownloadBase: null,
    allowDecrease: false,
    dryRun: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--index") options.indexPath = argv[++i];
    else if (arg === "--stats-file") options.statsFile = argv[++i];
    else if (arg === "--stats-url") options.statsUrl = argv[++i];
    else if (arg === "--token-env") options.tokenEnv = argv[++i];
    else if (arg === "--rewrite-download-base") options.rewriteDownloadBase = argv[++i];
    else if (arg === "--allow-decrease") options.allowDecrease = true;
    else if (arg === "--dry-run") options.dryRun = true;
  }
  return options;
}

async function loadStatsPayload(options) {
  if (options.statsFile) {
    return JSON.parse(readFileSync(options.statsFile, "utf8"));
  }
  if (options.statsUrl) {
    const headers = { accept: "application/json" };
    if (options.tokenEnv) {
      const token = process.env[options.tokenEnv];
      if (token) headers.authorization = `Bearer ${token}`;
    }
    const response = await fetch(options.statsUrl, { headers });
    if (!response.ok) {
      throw new Error(`Failed to fetch stats from ${options.statsUrl}: HTTP ${response.status}`);
    }
    return response.json();
  }
  throw new Error("Pass either --stats-file <path> or --stats-url <url>");
}

async function runCli() {
  const options = parseCliArgs(process.argv.slice(2));
  if (!options.indexPath || (!options.statsFile && !options.statsUrl)) {
    console.error("Usage: node scripts/plugins-v3/apply-install-stats.mjs --index <index.v3.json> (--stats-file <path> | --stats-url <url>) [--token-env ENV] [--rewrite-download-base URL] [--allow-decrease] [--dry-run]");
    process.exit(1);
  }
  const indexData = JSON.parse(readFileSync(options.indexPath, "utf8"));
  const statsPayload = await loadStatsPayload(options);
  const result = mergeInstallStats(indexData, statsPayload, {
    allowDecrease: options.allowDecrease,
    rewriteDownloadBase: options.rewriteDownloadBase,
  });
  for (const item of result.skippedDecrease) {
    console.error(`[skip-decrease] ${item.name}: kept ${item.current} over incoming ${item.incoming}`);
  }
  if (options.dryRun) {
    console.log(JSON.stringify({ changed: result.changed, updated: result.updated, skippedDecrease: result.skippedDecrease }, null, 2));
    return;
  }
  if (result.changed) {
    writeFileSync(options.indexPath, `${JSON.stringify(result.index, null, 2)}\n`, "utf8");
  }
  console.log(`Updated ${result.updated.length} plugin install count(s) in ${options.indexPath}.`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCli().catch((error) => {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  });
}
