import { explainProblem } from "@fuyu/plugin-base/diagnosis";
import { callBody } from "./calls.mjs";
import { perfBody, perfTag } from "./perf.mjs";

const QUIET_STATES = new Set(["pending", "loading", "unloading", "stopped"]);

export function shownRecord(record) {
  return !(record.kind === "status" && QUIET_STATES.has(record.state));
}

function stateText(record) {
  if (record.state === "failed") return `failed: ${record.error ?? record.reason ?? "the plugin did not load"}`;
  if (record.state === "waiting" && record.waitingFor?.length) return `waiting for ${record.waitingFor.join(", ")}`;
  return record.reason ? `${record.state}: ${record.reason}` : record.state;
}

const INDENT = " ".repeat(16);

function problemsText(problems) {
  return problems
    .map((problem) => explainProblem(problem))
    .flatMap(({ message, fix }) => [message, ...(fix ? [`fix: ${fix}`] : [])])
    .join(`\n${INDENT}`);
}

function body(record) {
  if (record.window) return `(${record.window}) ${record.text ?? ""}`;
  if (record.kind === "diagnosis") return problemsText(record.problems ?? []);
  if (record.kind === "status") return stateText(record);
  if (record.kind === "reload") return "reloaded the new build";
  if (record.kind === "perf") return perfBody(record);
  if (record.kind === "call") return callBody(record);
  if (record.kind === "log" && record.source === "logger" && record.name) return `[${record.name}] ${record.text ?? ""}`;
  return record.text ?? "";
}

function colorOf(record) {
  if (record.level === "error") return "31";
  if (record.level === "warn") return "33";
  if (record.kind === "status" || record.kind === "reload" || record.kind === "perf") return "36";
  return record.level === "debug" ? "90" : null;
}

function clock(at) {
  const time = new Date(at);
  return [time.getHours(), time.getMinutes(), time.getSeconds()].map((part) => String(part).padStart(2, "0")).join(":");
}

export function formatRecord(record, { color = false } = {}) {
  const tag = record.kind === "log" ? record.level ?? "info" : record.kind === "diagnosis" ? "diag" : record.kind === "perf" ? perfTag(record) : record.kind;
  const line = `${clock(record.at)} ${String(tag).padEnd(6)} ${body(record)}`;
  const code = colorOf(record);
  return color && code ? `\x1b[${code}m${line}\x1b[0m` : line;
}

export function isProblem(record) {
  return record.level === "error" || record.level === "warn";
}
