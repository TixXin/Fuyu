import { slopePerHour } from "../perf/summarize-memory.mjs";

export const MB = 1024 * 1024;
export const TARGET_MB = { mac: 180, windows: 200 };
export const STATES = { collapsed: "收起闲置", settings: "开着设置", "after-settings": "关掉设置之后" };
export const KINDS = {
  mac: { canvas: "窗口画布", gpu: "显卡", heap: "堆", other: "代码和其他" },
  windows: { main: "主进程私有内存", plugins: "插件进程私有内存", gpu: "显卡专用显存" },
};
const OUTSIDE_TOTAL = { mac: [], windows: ["gpu"] };
const GROWTH = 1.1;
const GROWTH_MB = 10;
const NOTICED_MB = 1;
const TREND_SECONDS = 300;
const PLATFORM_NAMES = { mac: "Mac", windows: "Windows" };
const BUILD_NAMES = { release: "安装版", dev: "开发版" };
const UNITS = { "": 1, B: 1, K: 1024, M: MB, G: 1024 * MB };

export const toMb = (bytes) => Math.round((bytes / MB) * 10) / 10;
const oneDecimal = (value) => Math.round(value * 10) / 10;
const sum = (values) => values.reduce((total, value) => total + value, 0);

export function parseFootprint(text) {
  const processes = [];
  let total = null;
  let current = null;
  let isOwn = false;
  for (const line of text.split(/\r?\n/)) {
    const header = /\[(\d+)\]:.*Footprint: (\d+) B\b/.exec(line);
    if (header) {
      current = { pid: Number(header[1]), footprint: Number(header[2]), peak: null, categories: [] };
      processes.push(current);
      isOwn = true;
      continue;
    }
    const summary = /^Summary Footprint: (\d+) B/.exec(line);
    if (summary) total = Number(summary[1]);
    if (summary || line.startsWith("Shared ")) isOwn = false;
    const peak = /^\s+phys_footprint_peak: (\d+) B/.exec(line);
    if (peak && current) current.peak = Number(peak[1]);
    const row = /^\s*(\d+) B\s+\d+ B\s+(\d+) B\s+\d+\s+(\S.*)$/.exec(line);
    if (row && isOwn && row[3] !== "TOTAL") current.categories.push({ name: row[3].trim(), dirty: Number(row[1]), reclaimable: Number(row[2]) });
  }
  return { processes, total: total ?? sum(processes.map((found) => found.footprint)) };
}

export function kindOfCategory(name) {
  if (/^IOSurface\b/.test(name)) return "canvas";
  if (/^IOAccelerator\b|\(graphics\)/.test(name)) return "gpu";
  if (/^Malloc\b/i.test(name)) return "heap";
  return "other";
}

export function macKinds({ processes, total }) {
  const bytes = { canvas: 0, gpu: 0, heap: 0 };
  let reclaimable = 0;
  for (const { name, dirty, reclaimable: spare } of processes.flatMap((found) => found.categories)) {
    const kind = kindOfCategory(name);
    if (kind in bytes) bytes[kind] += dirty;
    if (kind === "gpu") reclaimable += spare;
  }
  const other = Math.max(0, total - sum(Object.values(bytes)));
  return { byKind: Object.fromEntries(Object.entries({ ...bytes, other }).map(([kind, value]) => [kind, toMb(value)])), reclaimableMb: toMb(reclaimable) };
}

const pageSizeOf = (text) => Number(/\((\d+) bytes per page\)/.exec(text)?.[1] ?? 16384);

export function heldGraphics(text) {
  const rows = text.matchAll(/^\s+\S+ -\s+\S+ \[[0-9a-f]+\]\s+(\d+)\s+\d+\s+\d+\s+\d+\s+\S[^\n]*\(graphics\)/gm);
  return sum([...rows].map(([, pages]) => Number(pages))) * pageSizeOf(text);
}

export function steadyKinds(text) {
  const found = parseFootprint(text);
  const { byKind } = macKinds(found);
  const gpu = toMb(heldGraphics(text));
  return { totalMb: oneDecimal(toMb(found.total) - byKind.gpu + gpu), byKind: { ...byKind, gpu } };
}

export function parseDrawables(text) {
  const pageSize = pageSizeOf(text);
  const pattern = /^\s+[0-9a-f]+ -\s+[0-9a-f]+ \[[0-9a-f]+\]\s+\d+\s+(\d+)\s+\d+\s+\d+\s+IOSurface SID: \S+\s+(\d+)x(\d+)[^'\n]*(?:'([^'\n]*)')?/gm;
  const groups = new Map();
  for (const [, dirty, width, height, name = ""] of text.matchAll(pattern)) {
    const mb = toMb(Number(dirty) * pageSize);
    const key = `${width}x${height} ${mb} ${name}`;
    const found = groups.get(key) ?? { width: Number(width), height: Number(height), mb, name, count: 0 };
    found.count += 1;
    groups.set(key, found);
  }
  return [...groups.values()].sort((a, b) => b.mb * b.count - a.mb * a.count);
}

const sizeOf = (written) => {
  const [, value, unit] = /^([\d.]+)([BKMG]?)$/.exec(written);
  return Number(value) * UNITS[unit];
};

export function parseHeapHoles(text) {
  const size = "([\\d.]+[KMG]?)";
  const row = new RegExp(`^\\S.*_0x[0-9a-f]+\\s+${Array(4).fill("[\\d.]+[KMG]?").join("\\s+")}\\s+\\d+\\s+[\\d.]+[KMG]?\\s+${size}\\s+\\d+%`, "gm");
  const holes = [...text.matchAll(row)].map((found) => sizeOf(found[1]));
  return holes.length ? toMb(sum(holes)) : null;
}

export function buildOf(path) {
  return /[\\/]target[\\/]/.test(path) ? "dev" : "release";
}

export function parseProcesses(paths, commands) {
  const written = new Map([...commands.matchAll(/^\s*(\d+)\s+(.*)$/gm)].map(([, pid, command]) => [Number(pid), command]));
  const isOurs = /\/Fuyu Next\.app\/Contents\/MacOS\/fuyu-next$|\/target\/dev\/Fuyu$|\/fuyu-next$/;
  return [...paths.matchAll(/^\s*(\d+)\s+(\d+)\s+(\S.*)$/gm)]
    .map(([, pid, parent, path]) => ({ pid: Number(pid), parent: Number(parent), path: path.trim() }))
    .filter(({ path }) => isOurs.test(path))
    .map((found) => ({ ...found, plugins: /\s--plugins(?:\s|$)/.test((written.get(found.pid) ?? "").slice(found.path.length)) }));
}

export function chooseProcess(found, wanted = null) {
  const mains = found.filter((entry) => !entry.plugins).map((entry) => ({ ...entry, build: buildOf(entry.path) }));
  const pick = (main) => ({ main, plugins: found.filter((entry) => entry.plugins && entry.parent === main.pid), others: mains.filter((entry) => entry !== main) });
  if (wanted !== null) {
    const main = mains.find((entry) => entry.pid === wanted);
    return main ? pick(main) : { mains };
  }
  const installed = mains.filter((entry) => entry.build === "release");
  const best = installed.length ? installed : mains;
  return best.length === 1 ? pick(best[0]) : { mains };
}

export function windowsReading({ main, plugins }) {
  const all = [main, ...plugins];
  const gpu = all.map((entry) => entry.gpuBytes);
  const shared = all.map((entry) => entry.gpuSharedBytes ?? 0);
  const byKind = { main: toMb(main.privateBytes), plugins: toMb(sum(plugins.map((entry) => entry.privateBytes))) };
  if (gpu.every((value) => value !== null)) byKind.gpu = toMb(sum(gpu));
  return {
    totalMb: toMb(sum(all.map((entry) => entry.privateBytes))),
    peakMb: toMb(main.peakBytes),
    byKind,
    gpuSharedMb: toMb(sum(shared)),
    threads: sum(all.map((entry) => entry.threads)),
    handles: sum(all.map((entry) => entry.handles)),
    processes: all.map((entry) => ({ pid: entry.pid, role: entry.plugins ? "plugins" : "main", mb: toMb(entry.privateBytes), threads: entry.threads })),
  };
}

export const fullest = (samples) => samples.reduce((most, found) => (found.total > most.total ? found : most));

const hasGrown = (now, before) => now > before * GROWTH && now - before > GROWTH_MB;

function growth(reading, entry) {
  return Object.entries(reading.byKind)
    .map(([kind, now]) => ({ kind, before: entry.byKind?.[kind] ?? 0, now }))
    .filter(({ before, now }) => now - before >= NOTICED_MB)
    .sort((a, b) => b.now - b.before - (a.now - a.before))
    .map(({ kind, before, now }) => `${KINDS[reading.platform][kind]} ${before} → ${now} MB（多 ${oneDecimal(now - before)}）`);
}

export function compareReading(reading, entry) {
  const problems = [];
  const target = reading.build === "release" ? TARGET_MB[reading.platform] : null;
  if (target !== null && reading.totalMb > target) problems.push(`总数 ${reading.totalMb} MB，超过目标线 ${target} MB`);
  if (!entry) return { hasBaseline: false, problems, grown: [] };
  if (hasGrown(reading.totalMb, entry.totalMb)) problems.push(`总数比基线多 ${oneDecimal(reading.totalMb - entry.totalMb)} MB：${entry.totalMb} → ${reading.totalMb}`);
  for (const kind of OUTSIDE_TOTAL[reading.platform]) {
    const [now, before] = [reading.byKind[kind], entry.byKind?.[kind]];
    if (now !== undefined && before !== undefined && hasGrown(now, before)) problems.push(`${KINDS[reading.platform][kind]}比基线多 ${oneDecimal(now - before)} MB：${before} → ${now}`);
  }
  return { hasBaseline: true, problems, grown: growth(reading, entry) };
}

export const baselineAt = (baseline, { platform, build, state }) => baseline[platform]?.[build]?.[state] ?? null;

export function withBaseline(baseline, reading, { commit = null, note = "" } = {}) {
  const { platform, build, state, totalMb, byKind, date } = reading;
  const entry = { totalMb, byKind, commit, date, note };
  return { ...baseline, [platform]: { ...baseline[platform], [build]: { ...baseline[platform]?.[build], [state]: entry } } };
}

export function trendOf(samples) {
  const settled = samples.slice(Math.max(0, Math.min(samples.length - 3, Math.max(2, Math.ceil(samples.length * 0.2)))));
  const isLong = settled.length > 0 && settled.at(-1).seconds - settled[0].seconds >= TREND_SECONDS;
  const seriesOf = (valueOf) => {
    const slope = !isLong ? Number.NaN : slopePerHour(settled.map((sample) => ({ hours: sample.seconds / 3600, value: valueOf(sample) })));
    return { start: valueOf(settled[0]), end: valueOf(settled.at(-1)), perHour: Number.isFinite(slope) ? oneDecimal(slope) : null };
  };
  if (!settled.length) return null;
  const kinds = Object.keys(settled[0].byKind).filter((kind) => settled.every((sample) => sample.byKind[kind] !== undefined));
  return {
    first: samples[0].totalMb,
    last: samples.at(-1).totalMb,
    skipped: samples.length - settled.length,
    count: settled.length,
    minutes: oneDecimal((settled.at(-1).seconds - settled[0].seconds) / 60),
    total: seriesOf((sample) => sample.totalMb),
    byKind: Object.fromEntries(kinds.map((kind) => [kind, seriesOf((sample) => sample.byKind[kind])])),
  };
}

const signed = (value) => (value === null ? "时间太短，算不出每小时涨多少" : `${value > 0 ? "+" : ""}${value} MB/小时`);

export function trendText(trend, platform) {
  const line = (label, series) => `  ${label}：${series.start} → ${series.end} MB，${signed(series.perHour)}`;
  return [
    `起止：${trend.first} → ${trend.last} MB`,
    `稳态段 ${trend.minutes} 分钟、${trend.count} 个点（开头 ${trend.skipped} 个不算）：`,
    line("总数", trend.total),
    ...Object.entries(trend.byKind).map(([kind, series]) => line(KINDS[platform][kind], series)),
  ].join("\n");
}

export function readingText(reading) {
  const { platform, build, state, version, totalMb, peakMb, byKind, threads, handles, processes, drawables = [], samples = [] } = reading;
  const target = TARGET_MB[platform];
  const lines = [
    `${PLATFORM_NAMES[platform]} ${BUILD_NAMES[build]}${version ? ` ${version}` : ""}，状态：${STATES[state] ?? "没标"}`,
    `总数 ${totalMb} MB（主进程加插件进程），启动以来最高 ${peakMb} MB，目标线 ${target} MB${build === "dev" ? "（只管安装版）" : ""}`,
  ];
  for (const [kind, mb] of Object.entries(byKind)) lines.push(`  ${KINDS[platform][kind]}：${mb} MB${OUTSIDE_TOTAL[platform].includes(kind) ? "（不算进总数）" : ""}`);
  if (platform === "windows" && byKind.gpu === undefined) lines.push("  显卡专用显存：没读到");
  if (reading.gpuSharedMb) lines.push(`  显卡共享内存：${reading.gpuSharedMb} MB（不算进总数）`);
  if (reading.reclaimableMb) lines.push(`  显卡另有 ${reading.reclaimableMb} MB 系统随时能拿走，不算进总数`);
  if (reading.heapHolesMb) lines.push(`  主进程的堆里约 ${reading.heapHolesMb} MB 是空洞`);
  for (const { width, height, mb, count, name } of drawables) if (mb >= 0.1) lines.push(`  画布 ${width}x${height}：${count} 张，每张 ${mb} MB${name ? `，${name}` : ""}`);
  lines.push(`线程 ${threads}${handles === undefined ? "" : `，句柄 ${handles}`}；进程 ${processes.map((found) => `${found.pid} ${found.role === "main" ? "主" : "插件"} ${found.mb} MB`).join("，")}`);
  if (reading.otherChildren) lines.push(`另有 ${reading.otherChildren} 个别的子进程，没算进来`);
  if (samples.length > 1) {
    const [low, high] = [Math.min(...samples), Math.max(...samples)];
    lines.push(`连量 ${samples.length} 次取最高那次${high - low >= NOTICED_MB ? `，在 ${low}–${high} MB 之间跳（空闲时系统会暂时收走一部分显存）` : ""}`);
  }
  return lines.join("\n");
}
