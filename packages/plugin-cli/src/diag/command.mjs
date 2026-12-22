import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { readManifest } from "../build.mjs";
import { dataDirOf } from "../devlog/commands.mjs";
import { UsageError } from "../errors.mjs";
import { explained, pluginLines, problemLines, summaryLines } from "./format.mjs";
import { diagnosisFile, lastLogged, readLiveDiagnosis, withMarket } from "./read.mjs";

const LOCALES = ["en", "zh-CN"];

export function targetOf(arg, cwd) {
  if (arg === undefined) return existsSync(join(cwd, "package.json")) ? String(readManifest(cwd).name ?? "") || null : null;
  const folder = resolve(cwd, arg);
  return existsSync(join(folder, "package.json")) ? String(readManifest(folder).name ?? arg) : arg;
}

function clock(at) {
  return new Date(at).toTimeString().slice(0, 8);
}

export function readDiagnosis({ dataDir, id = null, locale = "en", alive }) {
  const live = readLiveDiagnosis(dataDir, { alive });
  const logged = id ? lastLogged(dataDir, id) : null;
  const base = { live: Boolean(live), file: diagnosisFile(dataDir), appVersion: live?.appVersion ?? null, at: live?.at ?? null, devLog: logged };
  if (!live) return { ...base, plugins: [] };
  const plugins = live.plugins.filter((item) => !id || item.id === id).map((item) => explained(withMarket(item, dataDir), locale));
  return { ...base, plugins, states: Object.fromEntries(live.plugins.map((item) => [item.id, item.state])) };
}

function printOffline(report, id, out, locale) {
  out.out(`no live diagnosis in ${out.show(report.file)}: Fuyu is not running, or no development plugin is registered (Fuyu writes it only while one is; start one with fuyu-plugin dev)`);
  out.out("Settings → Plugins → the plugin → Diagnosis shows the same inside Fuyu");
  const logged = report.devLog;
  if (!id || !logged?.status) return;
  out.out(`last state in the development log (${clock(logged.status.at)}): ${logged.status.state}`);
  for (const problem of logged.problems) problemLines(problem, locale).forEach((line) => out.out(line));
}

export const DIAG_COMMAND = Object.freeze({
  help: [
    "  diag [folder|plugin] Why a plugin is not running: its state, each reason with a fix, the",
    "                       services it uses and who uses it (needs Fuyu running with a dev plugin)",
    "    --all                every plugin, one line each",
    "    --json               the diagnosis as JSON",
    "    --locale <en|zh-CN>  language of the reasons (default en)",
    "    --data-dir <folder>  plugin host data directory containing plugins.yml",
  ],
  options: { all: { type: "boolean" }, json: { type: "boolean" }, locale: { type: "string" }, "data-dir": { type: "string" } },
  run({ values, positionals }, io, out) {
    const locale = values.locale ?? "en";
    if (!LOCALES.includes(locale)) throw new UsageError(`--locale is ${LOCALES.join(" or ")}`);
    const id = values.all ? null : targetOf(positionals[0], io.cwd);
    const report = readDiagnosis({ dataDir: dataDirOf(values, io), id, locale, alive: io.alive });
    const found = id ? report.plugins[0] ?? null : null;
    const failing = (id ? (found ? [found] : []) : report.plugins).some((item) => item.problems.some((problem) => problem.level === "error"));
    const code = !report.live || (id && !found) || failing ? 1 : 0;
    if (values.json) {
      const { states, ...rest } = report;
      out.out(JSON.stringify(id ? { ...rest, plugins: undefined, plugin: found } : rest, null, 2));
      return code;
    }
    if (!report.live) {
      printOffline(report, id, out, locale);
      return code;
    }
    if (!id) {
      summaryLines(report.plugins, locale).forEach((line) => out.out(line));
      return code;
    }
    if (!found) {
      out.out(`${id} is not in the plugins Fuyu loaded (${out.show(report.file)}): check the id, or register it with fuyu-plugin dev`);
      return code;
    }
    pluginLines(found, new Map(Object.entries(report.states)), locale).forEach((line) => out.out(line));
    if (report.devLog?.status) out.out(`  development log: ${report.devLog.status.state} since ${clock(report.devLog.status.at)} (fuyu-plugin logs for the rest)`);
    return code;
  },
});
