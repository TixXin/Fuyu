import { readDiagnosis } from "../diag/command.mjs";
import { keepRecord } from "../devlog/calls.mjs";
import { formatRecord, shownRecord } from "../devlog/format.mjs";
import { devLogFile, readDevLog } from "../devlog/read.mjs";
import { DOCS_SITE, explainIssue } from "../issue-codes.mjs";

export const DIAGNOSIS_DOCS = `${DOCS_SITE}debugging#插件为什么没启动`;
export const REPORT_LINES = 100;

export function withDocs(problems) {
  return problems.map((problem) => ({ ...problem, docs: DIAGNOSIS_DOCS }));
}

function linesSince(dataDir, id, since) {
  const records = readDevLog(devLogFile(dataDir, id)).filter((record) => record.at >= since && keepRecord(record) && shownRecord(record));
  return { lines: records.slice(-REPORT_LINES).map((record) => formatRecord(record)), more: Math.max(0, records.length - REPORT_LINES) };
}

export function reloadReport(result, { dataDir, alive, locale = "en" }) {
  const found = readDiagnosis({ dataDir, id: result.id, locale, alive }).plugins[0] ?? null;
  const { lines, more } = linesSince(dataDir, result.id, result.since);
  const late = result.settled ? {} : { note: `Fuyu did not report ${result.id} running or failed in time${result.reloaded === false && !result.registered ? ", and did not reload it" : ""}: call diag and logs to see where it stands` };
  return {
    plugin: result.id,
    state: result.state ?? found?.state ?? "unknown",
    settled: result.settled,
    ...late,
    built: result.built,
    registered: result.registered,
    outDir: result.outDir,
    ms: Date.now() - result.since,
    problems: withDocs(found?.problems ?? []),
    lines,
    ...(more ? { earlierLines: more } : {}),
    warnings: result.warnings.map((issue) => explainIssue(issue)),
  };
}
