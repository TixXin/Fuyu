export const DEFAULT_BUDGETS = {
  privateEndMb: 30,
  privateSlopeMbPerHour: 5,
  gpuEndMb: 30,
  handlesEnd: 250,
  threadsEnd: 20,
  cpuEndSeconds: 60,
};

function deltaPct(base, next) {
  if (!Number.isFinite(base) || !Number.isFinite(next) || base === 0) return Number.NaN;
  return ((next - base) / Math.abs(base)) * 100;
}

function fmt(value, digits) {
  return Number.isFinite(value) ? value.toFixed(digits) : "—";
}

function fmtSigned(value, digits) {
  if (!Number.isFinite(value)) return "—";
  const prefix = value > 0 ? "+" : "";
  return `${prefix}${value.toFixed(digits)}`;
}

function metricComparisonRow(key, field, title, unit, digits, baseline, candidate, maxIncrease) {
  const baseMetric = baseline.metrics[key];
  const candMetric = candidate.metrics[key];
  if (!baseMetric || !candMetric) return null;
  const baseValue = baseMetric.total[field];
  const candValue = candMetric.total[field];
  if (!Number.isFinite(baseValue) || !Number.isFinite(candValue)) return null;
  const delta = candValue - baseValue;
  const exceeded = Number.isFinite(maxIncrease) && delta > maxIncrease;
  return {
    id: `${key}.${field}`,
    title,
    unit,
    digits,
    baseline: baseValue,
    candidate: candValue,
    delta,
    deltaPct: deltaPct(baseValue, candValue),
    budget: Number.isFinite(maxIncrease) ? maxIncrease : null,
    passed: !exceeded,
  };
}

export function compareSummaries(baseline, candidate, budgetOverrides = {}) {
  const budgets = { ...DEFAULT_BUDGETS, ...budgetOverrides };
  const specs = [
    ["privateBytes", "end", "私有内存（结束）", "MB", 1, budgets.privateEndMb],
    ["privateBytes", "median", "私有内存（中位）", "MB", 1, null],
    ["privateBytes", "slopePerHour", "私有内存斜率", "MB/h", 2, budgets.privateSlopeMbPerHour],
    ["workingSet", "end", "工作集（结束）", "MB", 1, null],
    ["gpuBytes", "end", "GPU 专用内存（结束）", "MB", 1, budgets.gpuEndMb],
    ["handles", "end", "句柄（结束）", "个", 0, budgets.handlesEnd],
    ["gdi", "end", "GDI 对象（结束）", "个", 0, null],
    ["user", "end", "USER 对象（结束）", "个", 0, null],
    ["threads", "end", "线程（结束）", "个", 0, budgets.threadsEnd],
    ["cpuSeconds", "end", "累计 CPU 时间", "s", 1, budgets.cpuEndSeconds],
  ];

  const rows = [];
  for (const [key, field, title, unit, digits, budget] of specs) {
    const row = metricComparisonRow(key, field, title, unit, digits, baseline, candidate, budget);
    if (row) rows.push(row);
  }

  const kinds = [...new Set([...baseline.kinds, ...candidate.kinds])].sort();
  const kindRows = kinds.map((kind) => {
    const baseEnd = baseline.metrics.privateBytes.byKind[kind]?.end ?? 0;
    const candEnd = candidate.metrics.privateBytes.byKind[kind]?.end ?? 0;
    return {
      kind,
      baseline: baseEnd,
      candidate: candEnd,
      delta: candEnd - baseEnd,
      deltaPct: deltaPct(baseEnd, candEnd),
    };
  });

  const violations = rows.filter((row) => !row.passed);
  return {
    passed: violations.length === 0,
    rows,
    kindRows,
    violations,
  };
}

export function formatComparisonMarkdown(comparison, labels = {}) {
  const baseLabel = labels.baseline ?? "基线";
  const candLabel = labels.candidate ?? "候选";
  const status = comparison.passed
    ? "PASS（全部指标在回归阈值内）"
    : `FAIL（${comparison.violations.length} 项超出阈值：${comparison.violations.map((item) => item.title).join("、")}）`;
  const out = [
    `## 内存与资源 A/B 对比：${status}`,
    "",
    `| 指标 | ${baseLabel} | ${candLabel} | 变化 | 比例 | 阈值 | 结果 |`,
    "|---|---:|---:|---:|---:|---:|---|",
  ];
  for (const row of comparison.rows) {
    const budgetText = row.budget === null ? "—" : `≤ +${fmt(row.budget, row.digits)} ${row.unit}`;
    const pctText = Number.isFinite(row.deltaPct) ? `${fmtSigned(row.deltaPct, 1)}%` : "—";
    out.push(
      `| ${row.title} (${row.unit}) | ${fmt(row.baseline, row.digits)} | ${fmt(row.candidate, row.digits)} | ${fmtSigned(row.delta, row.digits)} | ${pctText} | ${budgetText} | ${row.passed ? "PASS" : "FAIL"} |`,
    );
  }
  out.push("");
  out.push("### 按进程类型私有内存（结束，MB）");
  out.push("");
  out.push(`| 进程类型 | ${baseLabel} | ${candLabel} | 变化 | 比例 |`);
  out.push("|---|---:|---:|---:|---:|");
  for (const row of comparison.kindRows) {
    const pctText = Number.isFinite(row.deltaPct) ? `${fmtSigned(row.deltaPct, 1)}%` : "—";
    out.push(
      `| ${row.kind} | ${fmt(row.baseline, 1)} | ${fmt(row.candidate, 1)} | ${fmtSigned(row.delta, 1)} | ${pctText} |`,
    );
  }
  return out.join("\n");
}
