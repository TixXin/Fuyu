import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { readManifest } from "../build.mjs";
import { askHost } from "../console/client.mjs";
import { SCENARIOS, scenarioEvent, scenarioNames, scenarioTarget } from "../console/scenarios.mjs";
import { resetPluginData } from "../data/command.mjs";
import { inspectPluginData } from "../data/inspect.mjs";
import { readDiagnosis } from "../diag/command.mjs";
import { keepRecord } from "../devlog/calls.mjs";
import { formatRecord, shownRecord } from "../devlog/format.mjs";
import { devLogFile, readDevLog } from "../devlog/read.mjs";
import { BuildError, formatIssue } from "../errors.mjs";
import { explainIssue } from "../issue-codes.mjs";
import { shotsMatrix } from "../shots/matrix.mjs";
import { DEV_TOOLS, DIAG_LOCALES, LOG_KINDS, LOG_LINES_LIMIT } from "./dev-tools.mjs";
import { RELOAD_WAIT_LIMIT, RELOAD_WAIT_MS, hostAlive, reloadPlugin } from "./reload.mjs";
import { reloadReport, withDocs } from "./report.mjs";
import { badParams, mcpServer, serveStdio, textOf, toolResult } from "./stdio.mjs";

const NOT_RUNNING = "Fuyu is not running: these lines are from its last run. Start Fuyu, then call reload.";
const HOST_HINTS = {
  "no-host": "Fuyu is not running, or no development plugin is registered in it: start Fuyu and call reload.",
  "not-dev": "This plugin is not registered in Fuyu as a development plugin: call reload, which registers it.",
};

function pluginOf(target) {
  if (!existsSync(join(target.dir, "package.json"))) throw new Error(`no package.json in ${target.dir}: start the server in the plugin's folder, or name it: fuyu-plugin dev-mcp <folder>`);
  const id = String(readManifest(target.dir).name ?? "");
  if (!id) throw new Error(`package.json in ${target.dir} has no name`);
  return id;
}

function integer(args, key, { min, max, fallback = null }) {
  const value = args[key];
  if (value === undefined || value === null) return fallback;
  if (!Number.isInteger(value) || value < min || (max !== undefined && value > max)) throw badParams(`${key} must be a whole number${max === undefined ? ` of at least ${min}` : ` from ${min} to ${max}`}`);
  return value;
}

function oneOf(args, key, values) {
  const value = args[key];
  if (value === undefined || value === null) return null;
  if (!values.includes(value)) throw badParams(`${key} is one of ${values.join(", ")}`);
  return value;
}

function text(args, key) {
  const value = typeof args[key] === "string" ? args[key].trim() : "";
  if (!value) throw badParams(`${key} must be a non-empty string`);
  return value;
}

async function ask(target, body) {
  try {
    return await askHost(target.dataDir, body, { alive: target.alive, fetchImpl: target.fetchImpl });
  } catch (error) {
    const hint = HOST_HINTS[error?.code];
    throw hint ? new Error(`${hint} (${error.message})`) : error;
  }
}

function levelFits(record, level) {
  if (!level) return true;
  return record.level === "error" || (level === "warn" && record.level === "warn");
}

function logs(args, target) {
  const id = pluginOf(target);
  const lines = integer(args, "lines", { min: 1, max: LOG_LINES_LIMIT, fallback: 50 });
  const since = integer(args, "since", { min: 0 });
  const level = oneOf(args, "level", ["warn", "error"]);
  const kinds = args.kinds === undefined ? null : Array.isArray(args.kinds) && args.kinds.every((kind) => LOG_KINDS.includes(kind)) ? args.kinds : null;
  if (args.kinds !== undefined && !kinds) throw badParams(`kinds is a list of ${LOG_KINDS.join(", ")}`);
  const now = Date.now();
  const file = devLogFile(target.dataDir, id);
  const kept = readDevLog(file).filter((record) => (kinds ? kinds.includes(record.kind) : keepRecord(record)) && levelFits(record, level) && (since === null || record.at >= since) && (args.json || shownRecord(record)));
  const records = kept.slice(-lines);
  const note = hostAlive(target.dataDir, target.alive) ? (records.length === 0 && since === null ? "no lines yet: call reload if the plugin is not registered in Fuyu" : undefined) : NOT_RUNNING;
  return { plugin: id, now, file, ...(note ? { note } : {}), ...(args.json ? { records } : { lines: records.map((record) => formatRecord(record)) }) };
}

function diag(args, target) {
  const id = pluginOf(target);
  const locale = oneOf(args, "locale", DIAG_LOCALES) ?? "en";
  const report = readDiagnosis({ dataDir: target.dataDir, id, locale, alive: target.alive });
  if (!report.live) {
    const last = report.devLog?.status ? ` Last state in its development log: ${report.devLog.status.state} at ${new Date(report.devLog.status.at).toISOString()}.` : "";
    throw new Error(`Fuyu is not running, or no development plugin is registered in it (no live ${report.file}): start Fuyu and call reload.${last}`);
  }
  const found = report.plugins[0];
  if (!found) throw new Error(`${id} is not among the plugins Fuyu loaded: call reload to build and register it`);
  const uses = found.uses.map((use) => (use.provider && report.states[use.provider] ? { ...use, providerState: report.states[use.provider] } : use));
  return { ...found, uses, problems: withDocs(found.problems), appVersion: report.appVersion, at: report.at };
}

async function reload(args, target) {
  pluginOf(target);
  const waitMs = integer(args, "timeoutMs", { min: 1000, max: RELOAD_WAIT_LIMIT, fallback: RELOAD_WAIT_MS });
  try {
    const result = await reloadPlugin(target.dir, { dataDir: target.dataDir, build: args.build !== false, waitMs, alive: target.alive });
    return reloadReport(result, { dataDir: target.dataDir, alive: target.alive });
  } catch (error) {
    if (!(error instanceof BuildError)) throw error;
    const issues = error.issues.map((issue) => ({ ...explainIssue(issue), text: formatIssue(issue) }));
    return toolResult([textOf({ built: false, error: error.message, issues })], { isError: true });
  }
}

async function shots(args, target) {
  pluginOf(target);
  const result = await shotsMatrix(target.dir, { theme: args.theme, locale: args.locale, size: args.size, env: target.env });
  const summary = { outDir: result.outDir, sample: result.sample, files: result.files, warnings: result.warnings.map((issue) => explainIssue(issue)) };
  if (!args.inline) return summary;
  return toolResult([textOf(summary), ...result.files.map((shot) => ({ type: "image", data: readFileSync(shot.file).toString("base64"), mimeType: "image/png" }))]);
}

async function call(args, target) {
  const plugin = pluginOf(target);
  const timeoutMs = integer(args, "timeoutMs", { min: 1 });
  const request = { op: "call", plugin, service: text(args, "service"), method: text(args, "method"), ...(args.params === undefined ? {} : { params: args.params }), ...(timeoutMs ? { timeoutMs } : {}) };
  return ask(target, request);
}

function listened(answer, sent) {
  if (answer.delivered > 0) return { delivered: answer.delivered, listening: answer.listening };
  return { delivered: 0, listening: answer.listening, note: `the plugin does not listen to ${sent} in its host code, so nothing was sent` };
}

async function emit(args, target) {
  const plugin = pluginOf(target);
  const service = text(args, "service");
  const event = text(args, "event");
  const answer = await ask(target, { op: "emit", plugin, service, event, data: args.data === undefined ? {} : args.data });
  return listened(answer, `${service} ${event}`);
}

async function scenarios(plugin, target) {
  const listening = await ask(target, { op: "listening", plugin }).catch(() => null);
  const hears = (scenario) => (listening ? (scenario.press ? listening.activities > 0 : listening.services.some((entry) => entry.service === scenario.service && entry.event === scenario.event)) : null);
  const list = scenarioNames().map((name) => ({ scenario: name, sends: scenarioTarget(SCENARIOS[name]), about: SCENARIOS[name].about, listening: hears(SCENARIOS[name]) }));
  return listening ? { scenarios: list } : { scenarios: list, note: "listening is null: Fuyu is not running with this plugin registered, so it is unknown which ones it listens to" };
}

async function trigger(args, target) {
  const plugin = pluginOf(target);
  if (args.scenario === undefined || args.scenario === null) return scenarios(plugin, target);
  const name = oneOf(args, "scenario", scenarioNames());
  if (args.set !== undefined && (args.set === null || typeof args.set !== "object" || Array.isArray(args.set))) throw badParams('set is an object of dotted paths to values, such as { "timer.durationMs": 5000 }');
  let event;
  try {
    event = scenarioEvent(name, { plugin, sets: Object.entries(args.set ?? {}).map(([path, value]) => `${path}=${JSON.stringify(value)}`) });
  } catch (error) {
    throw error?.usage ? badParams(error.message.replace("--set takes", "set takes")) : error;
  }
  const request = event.press ? { op: "press", plugin, ...event.data } : { op: "emit", plugin, service: event.service, event: event.event, data: event.data };
  const answer = await ask(target, request);
  return { ...listened(answer, scenarioTarget(event)), data: event.data, ...(event.unknown.length ? { added: event.unknown } : {}) };
}

function data(args, target) {
  const report = inspectPluginData(target.dataDir, pluginOf(target));
  return hostAlive(target.dataDir, target.alive) ? report : { ...report, note: "Fuyu is not running; this is what it kept when it last ran" };
}

async function resetData(args, target) {
  const id = pluginOf(target);
  if (args.confirm !== true) throw badParams("reset_data deletes the plugin's data: pass confirm: true, and only when the user asked for it");
  const notes = [];
  const result = await resetPluginData({ dataDir: target.dataDir, id, out: { out: (line) => notes.push(line), show: (path) => path } });
  return { cleared: result.folder, restarted: result.running && !result.entry.disabled, secretsKept: result.secrets, ...(notes.length ? { notes } : {}) };
}

const HANDLERS = { reload, logs, diag, shots, call, emit, trigger, data, reset_data: resetData };

const FAILED = {
  reload: (result) => typeof result.state === "string" && result.state !== "running",
  diag: (result) => Array.isArray(result.problems) && result.problems.some((problem) => problem.level === "error"),
  call: (result) => result.ok === false,
  emit: (result) => result.delivered === 0,
  trigger: (result) => result.delivered === 0,
};

async function answerOf(name, args, target) {
  const result = await callDevTool(name, args, target);
  return result && FAILED[name]?.(result) ? toolResult([textOf(result)], { isError: true }) : result;
}

export function callDevTool(name, args, target) {
  if (!Object.hasOwn(HANDLERS, name)) throw badParams(`Unknown tool: ${name}`);
  return HANDLERS[name](args ?? {}, target);
}

function instructions(target) {
  let plugin = null;
  try {
    plugin = pluginOf(target);
  } catch {}
  const what = plugin ? `the Fuyu plugin ${plugin} in ${target.dir}` : `the Fuyu plugin in ${target.dir} (no package.json there yet)`;
  return `Development tools for ${what}. After changing its code, call reload: it builds, has Fuyu load the new build and tells you whether it runs. Then read logs and diag for errors and fix every one; call, emit and trigger exercise the running plugin; shots shows its UI on sample data. Each tool names its fuyu-plugin command line equivalent.`;
}

export function devMcpServer({ dir, dataDir, alive, fetchImpl, env = process.env }) {
  const target = { dir: resolve(dir), dataDir, alive, fetchImpl, env };
  return mcpServer({ name: "fuyu-plugin-dev", version: "1", tools: DEV_TOOLS, call: (name, args) => answerOf(name, args, target), instructions: () => instructions(target) });
}

export function runDevMcp({ dir, dataDir, input = process.stdin, output = process.stdout, alive, fetchImpl, env }) {
  return serveStdio(devMcpServer({ dir, dataDir, alive, fetchImpl, env }), { input, output });
}
