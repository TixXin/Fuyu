import { diagnosisNote, explainProblem } from "@fuyu/plugin-base/diagnosis";

const HOST = "host";
const DETAIL_LINES = 8;
const PAD = "          ";

export function explained(diagnosis, locale) {
  return { ...diagnosis, problems: diagnosis.problems.map((problem) => ({ ...problem, ...explainProblem(problem, locale) })) };
}

function marketLine(problem, locale) {
  if (!Array.isArray(problem.market)) return null;
  return problem.market.length > 0 ? diagnosisNote("market-has", { plugins: problem.market }, locale) : diagnosisNote("market-none", {}, locale);
}

export function problemLines(problem, locale) {
  const { level, message, fix } = explainProblem(problem, locale);
  const lines = [`  ${level.padEnd(8)}${message} [${problem.code}]`];
  const market = marketLine(problem, locale);
  if (market) lines.push(`${PAD}${market}`);
  if (fix) lines.push(`${PAD}fix: ${fix}`);
  if (typeof problem.detail === "string" && problem.detail.includes("\n")) {
    for (const line of problem.detail.split(/\r?\n/).slice(1, DETAIL_LINES)) lines.push(`${PAD}${line.trim()}`);
  }
  return lines;
}

function providerText(use, states) {
  if (use.plugin) return `${use.range}${use.ready ? "" : " (missing)"}`;
  if (use.provider === HOST) return "from Fuyu";
  if (!use.provider) return "nobody provides it";
  const state = states.get(use.provider);
  return `from ${use.provider}${state && state !== "running" ? ` (${state})` : ""}`;
}

function useName(use) {
  if (use.plugin) return `plugin ${use.plugin}`;
  return use.required ? use.service : `${use.service} (optional)`;
}

export function graphLines(diagnosis, states) {
  const lines = ["  depends on"];
  const width = Math.max(0, ...diagnosis.uses.map((use) => useName(use).length));
  if (diagnosis.uses.length === 0) lines.push("    nothing");
  for (const use of diagnosis.uses) lines.push(`    ${useName(use).padEnd(width)}  ${providerText(use, states)}`);
  lines.push("  used by");
  if (diagnosis.usedBy.length === 0) lines.push("    nobody");
  for (const user of diagnosis.usedBy) lines.push(`    ${user.plugin}  ${user.service ? `through ${user.service}${user.required === false ? " (optional)" : ""}` : `${user.required === false ? "enhances" : "requires"} ${user.range}`}`);
  return lines;
}

export function headline(diagnosis) {
  const facts = [diagnosis.version, diagnosis.source].filter(Boolean).join(", ");
  return `${diagnosis.id}${facts ? ` (${facts})` : ""}: ${diagnosis.state}`;
}

export function pluginLines(diagnosis, states, locale) {
  const lines = [headline(diagnosis)];
  if (diagnosis.problems.length === 0) lines.push(`  ok${PAD.slice(4)}nothing keeps it from running`);
  for (const problem of diagnosis.problems) lines.push(...problemLines(problem, locale));
  return [...lines, ...graphLines(diagnosis, states)];
}

export function summaryLines(plugins, locale) {
  const width = Math.max(0, ...plugins.map((item) => item.id.length));
  const states = Math.max(0, ...plugins.map((item) => item.state.length));
  return plugins.map((item) => {
    const first = item.problems.find((problem) => problem.level !== "info") ?? item.problems[0];
    return `${item.id.padEnd(width)}  ${item.state.padEnd(states)}  ${first ? explainProblem(first, locale).message : ""}`.trimEnd();
  });
}
