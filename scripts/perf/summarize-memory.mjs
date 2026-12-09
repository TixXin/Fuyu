import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { compareSummaries, formatComparisonMarkdown } from "./compare-memory.mjs";

const MB = 1024 * 1024;

function parseOptionalNumber(raw) {
  if (raw === undefined || raw === "") return null;
  const value = Number(raw);
  return Number.isFinite(value) ? value : null;
}

export function parseCsv(content) {
  const rows = [];
  for (const raw of content.split(/\r?\n/).slice(1)) {
    const line = raw.trim();
    if (!line) continue;
    const parts = line.split(",");
    if (parts.length < 9) continue;
    const [time, elapsed, pid, kind, privateBytes, workingSet, handles, gdi, user, threads, cpuSeconds, gpuBytes] = parts;
    const parsedThreads = parseOptionalNumber(threads);
    const parsedCpu = parseOptionalNumber(cpuSeconds);
    const parsedGpu = parseOptionalNumber(gpuBytes);
    const parsed = {
      time,
      elapsed: Number(elapsed),
      pid,
      kind,
      privateBytes: Number(privateBytes),
      workingSet: Number(workingSet),
      handles: Number(handles),
      gdi: Math.max(0, Number(gdi)),
      user: Math.max(0, Number(user)),
      threads: parsedThreads === null ? null : Math.max(0, parsedThreads),
      cpuSeconds: parsedCpu === null ? null : Math.max(0, parsedCpu),
      gpuBytes: parsedGpu === null ? null : Math.max(0, parsedGpu),
    };
    if (!Number.isFinite(parsed.elapsed) || !Number.isFinite(parsed.privateBytes) || !Number.isFinite(parsed.workingSet)) {
      continue;
    }
    rows.push(parsed);
  }
  return rows;
}

export function slopePerHour(points) {
  if (points.length < 3) return Number.NaN;
  const meanX = points.reduce((sum, point) => sum + point.hours, 0) / points.length;
  const meanY = points.reduce((sum, point) => sum + point.value, 0) / points.length;
  const spread = points.reduce((sum, point) => sum + (point.hours - meanX) ** 2, 0);
  if (spread === 0) return Number.NaN;
  return points.reduce((sum, point) => sum + (point.hours - meanX) * (point.value - meanY), 0) / spread;
}

function median(values) {
  if (values.length === 0) return Number.NaN;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 0 ? (sorted[mid - 1] + sorted[mid]) / 2 : sorted[mid];
}

function summarizeSeries(points, scale, shareBase = null) {
  const values = points.map((point) => point.value / scale);
  const counts = points.map((point) => point.count);
  const minCount = Math.min(...counts);
  const maxCount = Math.max(...counts);
  const mid = Math.floor(points.length / 2);
  const firstHalfSlope = points.length >= 6 ? slopePerHour(points.slice(0, mid)) / scale : Number.NaN;
  const secondHalfSlope = points.length >= 6 ? slopePerHour(points.slice(mid)) / scale : Number.NaN;
  return {
    minCount,
    maxCount,
    countLabel: minCount === maxCount ? `${minCount}` : `${minCount}–${maxCount}`,
    start: values[0],
    end: values.at(-1),
    min: Math.min(...values),
    max: Math.max(...values),
    median: median(values),
    slopePerHour: slopePerHour(points) / scale,
    firstHalfSlope,
    secondHalfSlope,
    endSharePct: shareBase && shareBase > 0 ? (points.at(-1).value / shareBase) * 100 : null,
  };
}

export function summarizeRows(rows, meta = null) {
  if (rows.length === 0) throw new Error("没有采样数据。");
  const samples = new Map();
  for (const row of rows) {
    if (!samples.has(row.elapsed)) samples.set(row.elapsed, []);
    samples.get(row.elapsed).push(row);
  }
  const times = [...samples.keys()].sort((a, b) => a - b);
  const kinds = [...new Set(rows.map((row) => row.kind))].sort();

  const buildSeries = (pick, kind) =>
    times.map((time) => {
      const group = samples.get(time).filter((row) => !kind || row.kind === kind);
      return { hours: time / 3600, value: group.reduce((sum, row) => sum + pick(row), 0), count: group.length };
    });

  const endTotalPrivate = buildSeries((row) => row.privateBytes, null).at(-1).value;
  const hasGpu = rows.some((row) => row.gpuBytes !== null);
  const hasThreads = rows.some((row) => row.threads !== null);
  const hasCpu = rows.some((row) => row.cpuSeconds !== null);
  const metricSpecs = [
    ["privateBytes", "私有内存", "MB", (row) => row.privateBytes, MB, 1, endTotalPrivate],
    ["workingSet", "工作集", "MB", (row) => row.workingSet, MB, 1, null],
    ...(hasGpu ? [["gpuBytes", "GPU 专用内存", "MB", (row) => row.gpuBytes ?? 0, MB, 1, null]] : []),
    ["gdi", "GDI 对象", "个", (row) => row.gdi, 1, 0, null],
    ["user", "USER 对象", "个", (row) => row.user, 1, 0, null],
    ["handles", "句柄", "个", (row) => row.handles, 1, 0, null],
    ...(hasThreads ? [["threads", "线程", "个", (row) => row.threads ?? 0, 1, 0, null]] : []),
    ...(hasCpu ? [["cpuSeconds", "累计 CPU 时间", "秒", (row) => row.cpuSeconds ?? 0, 1, 1, null]] : []),
  ];

  const metrics = {};
  const metricOrder = [];
  for (const [key, title, unit, pick, scale, digits, shareBase] of metricSpecs) {
    metricOrder.push(key);
    const byKind = {};
    for (const kind of kinds) {
      byKind[kind] = summarizeSeries(buildSeries(pick, kind), scale, shareBase);
    }
    const total = summarizeSeries(buildSeries(pick, null), scale, shareBase);
    metrics[key] = { title, unit, digits, byKind, total };
  }

  return {
    meta,
    sampleCount: times.length,
    startedAt: rows[0].time,
    endedAt: rows.at(-1).time,
    durationHours: (times.at(-1) - times[0]) / 3600,
    kinds,
    metricOrder,
    metrics,
  };
}

function fmt(value, digits) {
  return Number.isFinite(value) ? value.toFixed(digits) : "—";
}

export function formatMarkdown(summary) {
  const out = [];
  const header = `采样 ${summary.sampleCount} 次，${summary.startedAt} 至 ${summary.endedAt}，历时 ${summary.durationHours.toFixed(2)} 小时。`;
  out.push(header);
  if (summary.meta) {
    const parts = [];
    if (summary.meta.productVersion) parts.push(`版本 ${summary.meta.productVersion}`);
    if (summary.meta.executablePath) parts.push(`路径 \`${summary.meta.executablePath}\``);
    if (summary.meta.stopReason) parts.push(`结束原因 ${summary.meta.stopReason}`);
    if (parts.length) out.push(parts.join(" · "));
  }

  const keys = summary.metricOrder ?? ["privateBytes", "workingSet", "gdi", "user", "handles"];
  for (const key of keys) {
    const metric = summary.metrics[key];
    if (!metric) continue;
    const hasShare = key === "privateBytes";
    out.push("");
    out.push(`### ${metric.title}（${metric.unit}）`);
    out.push("");
    if (hasShare) {
      out.push("| 进程类型 | 进程数 | 开始 | 结束 | 占比 | 最小 | 最大 | 每小时增长 | 后半段/小时 |");
      out.push("|---|---:|---:|---:|---:|---:|---:|---:|---:|");
    } else {
      out.push("| 进程类型 | 进程数 | 开始 | 结束 | 最小 | 最大 | 每小时增长 | 后半段/小时 |");
      out.push("|---|---:|---:|---:|---:|---:|---:|---:|");
    }
    for (const kind of [...summary.kinds, null]) {
      const stat = kind ? metric.byKind[kind] : metric.total;
      const label = kind ?? "**合计**";
      const cells = [
        label,
        stat.countLabel,
        fmt(stat.start, metric.digits),
        fmt(stat.end, metric.digits),
        ...(hasShare ? [stat.endSharePct === null ? "—" : `${stat.endSharePct.toFixed(1)}%`] : []),
        fmt(stat.min, metric.digits),
        fmt(stat.max, metric.digits),
        fmt(stat.slopePerHour, metric.digits),
        fmt(stat.secondHalfSlope, metric.digits),
      ];
      out.push(`| ${cells.join(" | ")} |`);
    }
  }
  return out.join("\n");
}

function readMeta(csvFile) {
  const metaFile = csvFile.replace(/\.csv$/i, ".meta.json");
  if (!existsSync(metaFile)) return null;
  try {
    return JSON.parse(readFileSync(metaFile, "utf8"));
  } catch {
    return null;
  }
}

function parseBudgetFlags(args) {
  const map = {
    "--max-private-mb": "privateEndMb",
    "--max-private-slope": "privateSlopeMbPerHour",
    "--max-gpu-mb": "gpuEndMb",
    "--max-handles": "handlesEnd",
    "--max-threads": "threadsEnd",
    "--max-cpu-sec": "cpuEndSeconds",
  };
  const overrides = {};
  for (let i = 0; i < args.length; i++) {
    const key = map[args[i]];
    if (!key) continue;
    const value = Number(args[i + 1]);
    if (Number.isFinite(value)) overrides[key] = value;
    i += 1;
  }
  return overrides;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  if (args[0] === "--compare") {
    const [baseFile, candFile, ...rest] = args.slice(1);
    if (!baseFile || !candFile) {
      console.error("用法：node scripts/perf/summarize-memory.mjs --compare <基线 csv> <候选 csv> [--max-private-mb N ...]");
      process.exit(1);
    }
    const baseSummary = summarizeRows(parseCsv(readFileSync(baseFile, "utf8")), readMeta(baseFile));
    const candSummary = summarizeRows(parseCsv(readFileSync(candFile, "utf8")), readMeta(candFile));
    const comparison = compareSummaries(baseSummary, candSummary, parseBudgetFlags(rest));
    console.log(formatComparisonMarkdown(comparison, {
      baseline: path.basename(baseFile),
      candidate: path.basename(candFile),
    }));
    if (!comparison.passed) process.exit(1);
  } else {
    const file = args[0];
    if (!file) {
      console.error("用法：node scripts/perf/summarize-memory.mjs <采样得到的 csv>");
      process.exit(1);
    }
    const rows = parseCsv(readFileSync(file, "utf8"));
    if (rows.length === 0) {
      console.error("没有采样数据。");
      process.exit(1);
    }
    console.log(formatMarkdown(summarizeRows(rows, readMeta(file))));
  }
}
