import { resolve } from "node:path";
import { dataDirOf } from "../devlog/commands.mjs";
import { problemLines } from "../diag/format.mjs";
import { UsageError } from "../errors.mjs";
import { runDevMcp } from "./dev-server.mjs";
import { RELOAD_WAIT_LIMIT, RELOAD_WAIT_MS, reloadPlugin } from "./reload.mjs";
import { reloadReport } from "./report.mjs";

const DATA_DIR_HELP = "    --data-dir <folder>  plugin host data directory containing plugins.yml";

function seconds(ms) {
  return `${Math.round(ms / 100) / 10} s`;
}

function waitOption(value) {
  if (value === undefined) return RELOAD_WAIT_MS;
  const ms = Number(value);
  if (!Number.isInteger(ms) || ms < 1000 || ms > RELOAD_WAIT_LIMIT) throw new UsageError(`--timeout takes a whole number of milliseconds from 1000 to ${RELOAD_WAIT_LIMIT}`);
  return ms;
}

export const RELOAD_COMMAND = Object.freeze({
  help: [
    "  reload [folder]      Build the plugin, have the running Fuyu load the new build (registering it as a",
    "                       development plugin if needed) and wait until it runs or fails",
    "    --no-build           reload the last build as it is",
    `    --timeout <ms>       how long to wait for it to run or fail (default ${RELOAD_WAIT_MS})`,
    "    --json               print the result as JSON",
    DATA_DIR_HELP,
  ],
  options: { "no-build": { type: "boolean" }, timeout: { type: "string" }, json: { type: "boolean" }, "data-dir": { type: "string" } },
  async run({ values, positionals }, io, out) {
    const dataDir = dataDirOf(values, io);
    const waitMs = waitOption(values.timeout);
    const result = await reloadPlugin(resolve(io.cwd, positionals[0] ?? "."), {
      dataDir,
      build: !values["no-build"],
      waitMs,
      alive: io.alive,
      onBuilt: (built) => {
        if (values.json) return;
        built.warnings.forEach(out.warn);
        out.out(`built ${built.manifest.name} ${built.manifest.version} into ${out.show(built.outDir)}`);
      },
    });
    const report = reloadReport(result, { dataDir, alive: io.alive });
    const code = report.state === "running" ? 0 : 1;
    if (values.json) {
      out.out(JSON.stringify(report, null, 2));
      return code;
    }
    if (report.registered) out.out(`registered ${report.plugin} in Fuyu as a development plugin`);
    out.out(`${report.plugin}: ${report.state} after ${seconds(report.ms)}`);
    if (report.note) out.out(`  ${report.note}`);
    for (const problem of report.problems) problemLines(problem, "en").forEach((line) => out.out(line));
    if (report.lines.length) out.out(`log since the reload${report.earlierLines ? ` (last ${report.lines.length} lines)` : ""}:`);
    for (const line of report.lines) out.out(`  ${line}`);
    return code;
  },
});

export const DEV_MCP_COMMAND = Object.freeze({
  help: [
    "  dev-mcp [folder]     Serve tools for the plugin under development to AI agents over stdio (MCP):",
    "                       reload, logs, diag, shots, call, emit, trigger, data, reset_data",
    DATA_DIR_HELP,
  ],
  options: { "data-dir": { type: "string" } },
  run({ values, positionals }, io) {
    return runDevMcp({ dir: resolve(io.cwd, positionals[0] ?? "."), dataDir: dataDirOf(values, io), input: io.stdin ?? process.stdin, output: io.stdout, alive: io.alive, env: io.env });
  },
});
