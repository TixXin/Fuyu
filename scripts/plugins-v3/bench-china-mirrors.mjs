#!/usr/bin/env node
import { createHash } from "node:crypto";
import { lookup } from "node:dns/promises";
import { readFileSync, writeFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { openIndex } from "../../packages/plugin-market/src/index.mjs";
import { DEFAULT_INDEX_URL, DEFAULT_TRUST } from "../../src/desktop/ui/features/updater/host/market.mjs";
import { DIRECT, MIRROR_PREFIXES } from "../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { bindNetwork } from "./bound-fetch.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
let network = { fetch: (url, init) => fetch(url, init), resolve: async (host) => (await lookup(host)).address };

const RUNTIME_RS = new URL("../../src/desktop/tauri/crates/plugin-base/src/runtime.rs", import.meta.url);

export function parseRuntimeNodeConfig(sourceText) {
  const verMatch = sourceText.match(/NODE_RELEASE:\s*NodeVersion\s*=\s*NodeVersion\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\)/);
  if (!verMatch) throw new Error("Could not parse NODE_RELEASE from runtime.rs");
  const version = `${verMatch[1]}.${verMatch[2]}.${verMatch[3]}`;
  const sourcesBlock = sourceText.match(/NODE_SOURCES:\s*\[&str;\s*\d+\]\s*=\s*\[([\s\S]*?)\];/);
  if (!sourcesBlock) throw new Error("Could not parse NODE_SOURCES from runtime.rs");
  const sources = [...sourcesBlock[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  const archives = {};
  for (const match of sourceText.matchAll(/\("(macos|windows)",\s*"(aarch64|x86_64)",\s*"([0-9a-f]{64})"\)/g)) {
    const [, os, arch, sha256] = match;
    const cpu = arch === "aarch64" ? "arm64" : "x64";
    const key = `${os}-${cpu}`;
    const file = os === "windows" ? `node-v${version}-win-${cpu}.zip` : `node-v${version}-darwin-${cpu}.tar.xz`;
    archives[key] = { os, arch, cpu, file, sha256 };
  }
  return { version, sources, archives };
}

export function isFakeIp(address) {
  if (typeof address !== "string") return false;
  const parts = address.split(".").map(Number);
  return parts.length === 4 && parts[0] === 198 && (parts[1] === 18 || parts[1] === 19);
}

export async function fetchDirect(url, { method = "GET", headers = {}, timeoutMs = 15_000, stallTimeoutMs = 15_000, hash = false, collectText = false } = {}) {
  const started = performance.now();
  const controller = new AbortController();
  let abortReason = null;
  let totalTimer = null;
  let stallTimer = null;
  let ttfbMs = null;
  let status = null;
  let bytes = 0;

  const armStall = () => {
    if (stallTimer) clearTimeout(stallTimer);
    if (stallTimeoutMs > 0) {
      stallTimer = setTimeout(() => {
        abortReason = `stalled after ${stallTimeoutMs}ms`;
        controller.abort();
      }, stallTimeoutMs);
    }
  };

  if (timeoutMs > 0) {
    totalTimer = setTimeout(() => {
      abortReason = `timeout after ${timeoutMs}ms`;
      controller.abort();
    }, timeoutMs);
  }
  armStall();

  try {
    const res = await network.fetch(url, {
      method,
      headers: { "user-agent": "fuyu-mirror-bench/1.0", ...headers },
      redirect: "follow",
      signal: controller.signal,
    });
    status = res.status;
    ttfbMs = Math.round(performance.now() - started);
    armStall();
    const contentLengthHeader = res.headers.get("content-length");
    const expectedLength = contentLengthHeader && /^\d+$/.test(contentLengthHeader) ? Number(contentLengthHeader) : null;
    const hasher = hash ? createHash("sha256") : null;
    const chunks = collectText ? [] : null;
    const reader = res.body?.getReader?.();
    if (reader) {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        armStall();
        const buf = Buffer.from(value.buffer, value.byteOffset, value.byteLength);
        bytes += buf.length;
        if (hasher) hasher.update(buf);
        if (chunks) chunks.push(buf);
      }
    } else {
      const buf = Buffer.from(await res.arrayBuffer());
      bytes = buf.length;
      if (hasher) hasher.update(buf);
      if (chunks) chunks.push(buf);
    }
    const truncated = method === "GET" && expectedLength !== null && !res.headers.get("content-encoding") && bytes !== expectedLength;
    const ok = status >= 200 && status < 300 && !truncated;
    return {
      ok,
      status,
      error: ok ? null : truncated ? `truncated (${bytes}/${expectedLength})` : `HTTP ${status}`,
      ttfbMs,
      totalMs: Math.round(performance.now() - started),
      bytes,
      sha256: hasher ? hasher.digest("hex") : null,
      text: chunks ? Buffer.concat(chunks).toString("utf8") : null,
    };
  } catch (error) {
    const cause = error?.cause?.message ? `: ${error.cause.message}` : "";
    return {
      ok: false,
      status,
      error: abortReason ?? `${String(error?.message ?? error)}${cause}`,
      ttfbMs,
      totalMs: Math.round(performance.now() - started),
      bytes,
      sha256: null,
      text: null,
    };
  } finally {
    if (totalTimer) clearTimeout(totalTimer);
    if (stallTimer) clearTimeout(stallTimer);
  }
}

async function resolveHosts(urls) {
  const hosts = [...new Set(urls.map((item) => new URL(item).hostname))];
  const map = {};
  for (const host of hosts) {
    try {
      const address = await network.resolve(host);
      map[host] = { address, fakeIp: isFakeIp(address) };
    } catch (error) {
      map[host] = { address: null, fakeIp: false, error: String(error?.message ?? error) };
    }
  }
  return map;
}

function median(values) {
  const sorted = values.filter((n) => typeof n === "number" && Number.isFinite(n)).sort((a, b) => a - b);
  if (sorted.length === 0) return null;
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid] : Math.round((sorted[mid - 1] + sorted[mid]) / 2);
}

function summarize(name, runs, expectedSha256 = null) {
  const total = runs.length;
  const okRuns = runs.filter((r) => r.ok);
  const verifiedRuns = expectedSha256
    ? okRuns.filter((r) => r.sha256 === expectedSha256.toLowerCase())
    : okRuns.filter((r) => r.verified !== false);
  const ttfbs = okRuns.map((r) => r.ttfbMs);
  const totals = okRuns.map((r) => r.totalMs);
  const speedsKbps = okRuns
    .filter((r) => r.bytes > 0 && r.totalMs > 0)
    .map((r) => Number(((r.bytes / 1024) / (r.totalMs / 1000)).toFixed(1)));
  return {
    name,
    rounds: total,
    okCount: okRuns.length,
    successRate: Number(((okRuns.length / total) * 100).toFixed(1)),
    verifiedCount: verifiedRuns.length,
    verifyRate: Number(((verifiedRuns.length / total) * 100).toFixed(1)),
    medianTtfbMs: median(ttfbs),
    medianTotalMs: median(totals),
    medianSpeedKbps: speedsKbps.length > 0 ? median(speedsKbps) : null,
    errors: runs.filter((r) => !r.ok || r.verified === false).map((r) => r.error ?? "verify-failed"),
    runs,
  };
}

export function rankSummary(items) {
  return [...items].sort((a, b) => {
    if (b.verifyRate !== a.verifyRate) return b.verifyRate - a.verifyRate;
    if (b.successRate !== a.successRate) return b.successRate - a.successRate;
    const speedA = a.medianSpeedKbps ?? 0;
    const speedB = b.medianSpeedKbps ?? 0;
    if (speedA !== speedB && (speedA > 0 || speedB > 0)) return speedB - speedA;
    const ttfbA = a.medianTtfbMs ?? Number.MAX_SAFE_INTEGER;
    const ttfbB = b.medianTtfbMs ?? Number.MAX_SAFE_INTEGER;
    return ttfbA - ttfbB;
  });
}

function pickSamplePackage(doc, platform) {
  const candidates = [];
  for (const plugin of doc?.plugins ?? []) {
    if (plugin?.publisher?.official !== true) continue;
    for (const ver of plugin.versions ?? []) {
      if (!ver?.url || !ver?.sha256) continue;
      if (Array.isArray(ver.platforms) && !ver.platforms.includes(platform)) continue;
      candidates.push({ name: plugin.name, version: ver.version, url: ver.url, sha256: ver.sha256, size: ver.size ?? 0 });
    }
  }
  candidates.sort((a, b) => (b.size || 0) - (a.size || 0));
  return candidates.find((item) => item.name === "@fuyu/weather") ?? candidates[0] ?? null;
}

async function benchNode(config, archive, { rounds, timeoutMs, downloadTimeoutMs, skipFull }) {
  const results = [];
  for (const base of config.sources) {
    const name = new URL(base).hostname;
    const url = `${base.replace(/\/$/, "")}/v${config.version}/${archive.file}`;
    const probeRuns = [];
    for (let i = 0; i < rounds; i += 1) {
      const res = await fetchDirect(url, { method: "GET", headers: { range: "bytes=0-1023" }, timeoutMs, stallTimeoutMs: timeoutMs });
      probeRuns.push({ ...res, ok: res.ok || res.status === 206 });
    }
    const downloadRuns = [];
    if (!skipFull) {
      const res = await fetchDirect(url, { method: "GET", timeoutMs: downloadTimeoutMs, stallTimeoutMs: timeoutMs, hash: true });
      const verified = res.ok && res.sha256 === archive.sha256.toLowerCase();
      downloadRuns.push({ ...res, verified, error: verified ? null : (res.error ?? `sha256 mismatch: ${res.sha256}`) });
    }
    results.push({
      name,
      source: base,
      url,
      probe: summarize(name, probeRuns),
      download: skipFull ? null : summarize(name, downloadRuns, archive.sha256),
    });
  }
  return results;
}

async function benchMarket({ rounds, timeoutMs, downloadTimeoutMs, platform }) {
  const entries = [
    { name: DIRECT, prefix: "" },
    ...MIRROR_PREFIXES.map((prefix) => ({ name: prefix.replace(/^https:\/\//, "").replace(/\/$/, ""), prefix })),
  ];
  let verifiedDoc = null;
  const indexResults = [];
  for (const entry of entries) {
    const indexUrl = `${entry.prefix}${DEFAULT_INDEX_URL}`;
    const sigUrl = `${entry.prefix}${DEFAULT_INDEX_URL}.sig`;
    const runs = [];
    for (let i = 0; i < rounds; i += 1) {
      const idx = await fetchDirect(indexUrl, { timeoutMs, stallTimeoutMs: timeoutMs, collectText: true });
      const sig = idx.ok ? await fetchDirect(sigUrl, { timeoutMs, stallTimeoutMs: timeoutMs, collectText: true }) : null;
      let verified = false;
      let error = idx.error ?? sig?.error ?? null;
      if (idx.ok && sig?.ok) {
        try {
          const opened = openIndex({ text: idx.text, signature: JSON.parse(sig.text), trust: DEFAULT_TRUST, now: Date.now() });
          if (opened.status === "ok") {
            verified = true;
            if (!verifiedDoc) verifiedDoc = opened.doc;
          } else {
            error = `openIndex:${opened.reason ?? opened.status}`;
          }
        } catch (err) {
          error = `sig-parse:${String(err?.message ?? err)}`;
        }
      }
      runs.push({
        ok: Boolean(idx.ok && sig?.ok),
        verified,
        status: idx.status,
        ttfbMs: idx.ttfbMs,
        totalMs: (idx.totalMs ?? 0) + (sig?.totalMs ?? 0),
        bytes: (idx.bytes ?? 0) + (sig?.bytes ?? 0),
        error,
      });
    }
    indexResults.push(summarize(entry.name, runs));
  }

  const sample = pickSamplePackage(verifiedDoc, platform);
  const packageResults = [];
  if (sample) {
    for (const entry of entries) {
      const targetUrl = `${entry.prefix}${sample.url}`;
      const runs = [];
      for (let i = 0; i < rounds; i += 1) {
        const res = await fetchDirect(targetUrl, { timeoutMs: downloadTimeoutMs, stallTimeoutMs: timeoutMs, hash: true });
        const verified = res.ok && res.sha256 === sample.sha256.toLowerCase();
        runs.push({ ...res, verified, error: verified ? null : (res.error ?? `sha256 mismatch: ${res.sha256}`) });
      }
      packageResults.push(summarize(entry.name, runs, sample.sha256));
    }
  }
  return { indexResults, sample, packageResults };
}

function formatTable(rows, columns) {
  const header = `| ${columns.map((c) => c.label).join(" | ")} |`;
  const sep = `| ${columns.map(() => "---").join(" | ")} |`;
  const body = rows.map((row) => `| ${columns.map((c) => String(c.value(row))).join(" | ")} |`);
  return [header, sep, ...body].join("\n");
}

async function main() {
  const { values } = parseArgs({
    options: {
      rounds: { type: "string", default: "3" },
      timeout: { type: "string", default: "15000" },
      "download-timeout": { type: "string", default: "90000" },
      "node-platform": { type: "string", default: "" },
      "skip-node-full": { type: "boolean", default: false },
      json: { type: "string", default: "" },
      bind: { type: "string", default: "" },
    },
  });
  const rounds = Math.max(1, Number.parseInt(values.rounds, 10) || 3);
  const timeoutMs = Math.max(1000, Number.parseInt(values.timeout, 10) || 15_000);
  const downloadTimeoutMs = Math.max(timeoutMs, Number.parseInt(values["download-timeout"], 10) || 90_000);
  const runtimeCfg = parseRuntimeNodeConfig(readFileSync(RUNTIME_RS, "utf8"));
  const defaultPlatformKey = `${process.platform === "darwin" ? "macos" : "windows"}-${process.arch === "arm64" ? "arm64" : "x64"}`;
  const platformKey = values["node-platform"] || defaultPlatformKey;
  const archive = runtimeCfg.archives[platformKey];
  if (!archive) throw new Error(`Unsupported --node-platform=${platformKey}. Available: ${Object.keys(runtimeCfg.archives).join(", ")}`);

  if (values.bind) network = await bindNetwork(values.bind, network.fetch);
  const { exit = null } = network;
  const proxyEnv = Object.fromEntries(
    ["http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
      .filter((k) => Boolean(process.env[k]))
      .map((k) => [k, process.env[k]]),
  );
  const probeUrls = [
    ...runtimeCfg.sources.map((s) => `${s}/`),
    DEFAULT_INDEX_URL,
    ...MIRROR_PREFIXES,
  ];
  const dns = await resolveHosts(probeUrls);
  const fakeIpHosts = Object.entries(dns).filter(([, info]) => info.fakeIp).map(([host]) => host);

  console.error(`Benchmarking Node v${runtimeCfg.version} (${archive.file}) and market mirrors (${rounds} rounds)...`);
  const node = await benchNode(runtimeCfg, archive, { rounds, timeoutMs, downloadTimeoutMs, skipFull: values["skip-node-full"] });
  const market = await benchMarket({ rounds, timeoutMs, downloadTimeoutMs, platform: archive.os });

  const report = {
    measuredAt: new Date().toISOString(),
    host: { platform: process.platform, arch: process.arch, nodeVersion: process.version, repoRoot: ROOT },
    network: {
      proxyEnvPresent: Object.keys(proxyEnv).length > 0,
      proxyEnvKeys: Object.keys(proxyEnv),
      proxyBypassedByScript: true,
      fakeIpDetected: fakeIpHosts.length > 0,
      fakeIpHosts,
      exit,
      dns,
    },
    params: { rounds, timeoutMs, downloadTimeoutMs, platformKey, skipNodeFull: values["skip-node-full"] },
    node: { version: runtimeCfg.version, archive, results: node },
    market,
  };

  if (values.json) {
    writeFileSync(values.json, `${JSON.stringify(report, null, 2)}\n`, "utf8");
  }

  console.log(`# China Mirror Benchmark (${report.measuredAt})\n`);
  console.log(`- Fake-IP / TUN detected: ${report.network.fakeIpDetected ? `YES (${fakeIpHosts.join(", ")})` : "NO"}`);
  if (exit) console.log(`- Bound to ${exit.interface}: exit country ${exit.bound} (usual path: ${exit.usual ?? "unknown"})`);
  console.log(`- Proxy env keys seen: ${report.network.proxyEnvKeys.join(", ") || "none"}\n`);
  console.log("## Node Sources\n");
  console.log(formatTable(node, [
    { label: "Source", value: (r) => r.name },
    { label: "Probe OK", value: (r) => `${r.probe.okCount}/${r.probe.rounds} (${r.probe.successRate}%)` },
    { label: "Probe TTFB (ms)", value: (r) => r.probe.medianTtfbMs ?? "-" },
    { label: "Full Download", value: (r) => r.download ? `${r.download.verifiedCount}/${r.download.rounds} (${r.download.verifyRate}%)` : "skipped" },
    { label: "Total (ms)", value: (r) => r.download?.medianTotalMs ?? "-" },
    { label: "Speed (KB/s)", value: (r) => r.download?.medianSpeedKbps ?? "-" },
  ]));
  console.log("\n## Market Index + Sig\n");
  console.log(formatTable(market.indexResults, [
    { label: "Source", value: (r) => r.name },
    { label: "OK", value: (r) => `${r.okCount}/${r.rounds} (${r.successRate}%)` },
    { label: "Sig Verified", value: (r) => `${r.verifiedCount}/${r.rounds} (${r.verifyRate}%)` },
    { label: "TTFB (ms)", value: (r) => r.medianTtfbMs ?? "-" },
    { label: "Total (ms)", value: (r) => r.medianTotalMs ?? "-" },
  ]));
  if (market.sample) {
    console.log(`\n## Market Package (${market.sample.name}@${market.sample.version})\n`);
    console.log(formatTable(market.packageResults, [
      { label: "Source", value: (r) => r.name },
      { label: "OK", value: (r) => `${r.okCount}/${r.rounds} (${r.successRate}%)` },
      { label: "SHA-256 Verified", value: (r) => `${r.verifiedCount}/${r.rounds} (${r.verifyRate}%)` },
      { label: "TTFB (ms)", value: (r) => r.medianTtfbMs ?? "-" },
      { label: "Total (ms)", value: (r) => r.medianTotalMs ?? "-" },
      { label: "Speed (KB/s)", value: (r) => r.medianSpeedKbps ?? "-" },
    ]));
  }
}

const isEntry = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (isEntry) {
  main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
  });
}
