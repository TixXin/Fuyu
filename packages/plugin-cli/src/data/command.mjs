import { rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { readManifest, realPath } from "../build.mjs";
import { registerDevEntry } from "../dev.mjs";
import { dataDirOf } from "../devlog/commands.mjs";
import { isAlive, readHostInfo } from "../devlog/inspect.mjs";
import { devLogFile, readDevLog } from "../devlog/read.mjs";
import { formatBytes, inspectPluginData } from "./inspect.mjs";

export const STOP_WAIT_MS = 5000;

function clock(at) {
  const time = new Date(at);
  const two = (part) => String(part).padStart(2, "0");
  return `${time.getFullYear()}-${two(time.getMonth() + 1)}-${two(time.getDate())} ${two(time.getHours())}:${two(time.getMinutes())}`;
}

function fileCount(count) {
  return `${count} file${count === 1 ? "" : "s"}`;
}

function printReport(report, out, ymlFile) {
  const where = report.entry ? `${report.entry.source ?? "unknown"} entry in ${out.show(ymlFile)}${report.entry.disabled ? ", turned off" : ""}` : `not in ${out.show(ymlFile)}`;
  out.out(`${report.id} (${where})`);
  if (!report.exists) out.out(`data folder  ${out.show(report.folder)} (empty: the plugin has not written anything)`);
  else {
    out.out(`data folder  ${out.show(report.folder)} (${fileCount(report.files.length)}, ${formatBytes(report.bytes)})`);
    const width = Math.max(...report.files.map((file) => file.path.length), 4);
    for (const file of report.files) out.out(`  ${file.path.padEnd(width)}  ${formatBytes(file.size).padStart(9)}  ${clock(file.modified)}`);
  }
  if (report.settingsError) out.out(`settings     config.json cannot be read: ${report.settingsError}`);
  else if (report.settings === null) out.out("settings     none saved (the plugin uses its defaults)");
  else {
    out.out("settings     config.json");
    for (const line of JSON.stringify(report.settings, null, 2).split("\n")) out.out(`  ${line}`);
  }
  out.out(report.secrets.length ? `secrets      ${report.secrets.join(", ")} (in the system credential store; values are not shown)` : "secrets      none");
}

async function confirm(io, question) {
  const input = io.stdin;
  if (!input?.isTTY) return null;
  const rl = createInterface({ input, output: io.stderr });
  try {
    const answer = await new Promise((done) => rl.question(question, done));
    return /^y(es)?$/i.test(String(answer).trim());
  } finally {
    rl.close();
  }
}

async function waitForState(dataDir, id, state, since, { waitMs, pollMs = 100 }) {
  const file = devLogFile(dataDir, id);
  const deadline = Date.now() + waitMs;
  for (;;) {
    if (readDevLog(file).some((record) => record.kind === "status" && record.state === state && record.at >= since)) return true;
    if (Date.now() >= deadline) return false;
    await new Promise((done) => setTimeout(done, pollMs));
  }
}

export async function resetPluginData({ dataDir, id, out, waitMs = STOP_WAIT_MS }) {
  const ymlFile = join(dataDir, "plugins.yml");
  const report = inspectPluginData(dataDir, id);
  if (report.entry?.source !== "dev" || typeof report.entry.path !== "string") {
    throw new Error(`${id} is not a development plugin in ${out.show(ymlFile)}; --reset only clears plugins that npm run dev (fuyu-plugin dev) registered`);
  }
  const host = readHostInfo(dataDir);
  const running = Number.isInteger(host?.pid) && isAlive(host.pid);
  const toggle = running && !report.entry.disabled;
  let stopped = !toggle;
  if (toggle) {
    const since = Date.now();
    registerDevEntry(ymlFile, id, report.entry.path, { disabled: true });
    stopped = await waitForState(dataDir, id, "disabled", since, { waitMs });
    if (!stopped) out.out(`Fuyu did not confirm it stopped ${id} within ${Math.round(waitMs / 1000)} s; clearing anyway`);
  }
  try {
    rmSync(report.folder, { recursive: true, force: true, maxRetries: 3 });
  } finally {
    if (toggle) registerDevEntry(ymlFile, id, report.entry.path);
  }
  return { ...report, running, stopped };
}

export const DATA_COMMAND = Object.freeze({
  help: [
    "  data [folder]        Show what Fuyu keeps for this plugin: its data folder, saved settings",
    "                       and the names of its secrets (never their values)",
    "    --reset              turn the plugin off in Fuyu, delete its data folder and settings, turn",
    "                         it back on (development plugins only; secrets are kept)",
    "    --yes                do not ask before --reset",
    "    --json               print the report as JSON",
    "    --data-dir <folder>  plugin host data directory containing plugins.yml",
  ],
  options: { reset: { type: "boolean" }, yes: { type: "boolean", short: "y" }, json: { type: "boolean" }, "data-dir": { type: "string" } },
  async run({ values, positionals }, io, out) {
    const root = realPath(resolve(io.cwd, positionals[0] ?? "."));
    const id = String(readManifest(root).name ?? "");
    const dataDir = dataDirOf(values, io);
    const ymlFile = join(dataDir, "plugins.yml");
    const report = inspectPluginData(dataDir, id);
    if (!values.reset) {
      if (values.json) out.out(JSON.stringify(report, null, 2));
      else printReport(report, out, ymlFile);
      return 0;
    }
    if (!values.yes) {
      const answer = await confirm(io, `Delete ${out.show(report.folder)} (${fileCount(report.files.length)}, ${formatBytes(report.bytes)}) and reset ${id}'s settings? [y/N] `);
      if (answer === null) throw new Error("--reset deletes the plugin's data; run it in a terminal to confirm, or add --yes");
      if (!answer) {
        out.out("nothing deleted");
        return 1;
      }
    }
    const result = await resetPluginData({ dataDir, id, out });
    out.out(`cleared ${out.show(result.folder)}${result.running && !result.entry.disabled ? "; Fuyu starts the plugin again with fresh data" : ""}`);
    if (result.secrets.length) out.out(`secrets kept: ${result.secrets.join(", ")} (remove them from the plugin with secrets.remove, or uninstall it)`);
    return 0;
  },
});
