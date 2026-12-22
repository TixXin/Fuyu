import { resolve } from "node:path";
import { readManifest, realPath } from "../build.mjs";
import { askHost, ConsoleError } from "../console/client.mjs";
import { DEV_DIR_ENV, defaultDataDir } from "../dev.mjs";
import { UsageError } from "../errors.mjs";
import { keepRecord } from "./calls.mjs";
import { formatRecord, isProblem, shownRecord } from "./format.mjs";
import { isAlive, openInspector, readHostInfo } from "./inspect.mjs";
import { throttlePerf } from "./perf.mjs";
import { devLogFile, followDevLog, readDevLog } from "./read.mjs";

export const QUIET_AFTER_MS = 10_000;
export const SLOW_MS_LIMIT = 60_000;

export function slowMsOption(value) {
  if (value === undefined) return null;
  const slowMs = Number(value);
  if (!Number.isInteger(slowMs) || slowMs < 1 || slowMs > SLOW_MS_LIMIT) throw new UsageError(`--slow-ms takes a whole number of milliseconds from 1 to ${SLOW_MS_LIMIT}`);
  return slowMs;
}

export function dataDirOf(values, io) {
  if (values["data-dir"]) return resolve(io.cwd, values["data-dir"]);
  return resolve(io.env?.[DEV_DIR_ENV] ?? defaultDataDir());
}

function printer(io, { calls = false } = {}) {
  const color = (stream) => Boolean(stream.isTTY) && !io.env?.NO_COLOR;
  return (record, json = false) => {
    if (!keepRecord(record, { calls }) || (!json && !shownRecord(record))) return;
    const stream = isProblem(record) ? io.stderr : io.stdout;
    stream.write(`${json ? JSON.stringify(record) : formatRecord(record, { color: color(stream) })}\n`);
  };
}

export function showDevLog({ dataDir, id, io, out, quietAfterMs = QUIET_AFTER_MS, perfWindowMs, calls = false }) {
  const file = devLogFile(dataDir, id);
  const perf = throttlePerf(printer(io, { calls }), { windowMs: perfWindowMs });
  const print = (record) => perf.push(record);
  let heard = false;
  const host = readHostInfo(dataDir);
  if (Number.isInteger(host?.pid) && isAlive(host.pid)) {
    const last = readDevLog(file).filter((record) => record.kind === "status" && shownRecord(record) && record.at >= (host.startedAt ?? 0)).at(-1);
    if (last) {
      heard = true;
      print(last);
    }
  }
  const follower = followDevLog(file, (record) => {
    heard = true;
    print(record);
  });
  const quiet = setTimeout(() => {
    if (!heard) out.out(`no log from Fuyu yet (${out.show(file)}): Fuyu is not running, or it is older than the versions that write development logs`);
  }, quietAfterMs);
  quiet.unref?.();
  return {
    file,
    tick: follower.tick,
    close: () => {
      clearTimeout(quiet);
      follower.close();
      perf.close();
    },
  };
}

async function requestInspector(dataDir, { ask = askHost, debugProcess, alive, fetchImpl, port, allowLegacyFallback = false } = {}) {
  try {
    const payload = port === undefined ? { op: "inspect" } : { op: "inspect", port };
    const opened = await ask(dataDir, payload, { alive, fetchImpl, timeoutMs: 5000 });
    return { pid: opened.pid, node: opened.node ?? null, port: opened.port };
  } catch (error) {
    const fallback = error instanceof ConsoleError && (error.code === "no-method" || error.code === "old-host");
    if (fallback) return openInspector(dataDir, { debugProcess, alive });
    if (allowLegacyFallback && error instanceof ConsoleError && error.code === "no-host") {
      const host = readHostInfo(dataDir);
      const isLive = alive ?? isAlive;
      if (Number.isInteger(host?.pid) && isLive(host.pid)) return openInspector(dataDir, { debugProcess, alive });
    }
    throw error;
  }
}

export async function inspectHost(dataDir, out, { waitMs = 5000, pollMs = 200, ...options } = {}) {
  const startedAt = Date.now();
  const deadline = startedAt + waitMs;
  const fallbackAt = startedAt + Math.min(1000, Math.floor(waitMs / 2));
  for (;;) {
    try {
      const opened = await requestInspector(dataDir, { ...options, allowLegacyFallback: Date.now() >= fallbackAt });
      out.out(`opened the Node inspector of the plugin host (process ${opened.pid}) on 127.0.0.1:${opened.port}`);
      out.out('  Chrome: open chrome://inspect and pick the target; VS Code: run "Debug: Attach to Node Process" or attach to that port');
      out.out("  it stays open, for every plugin in that host, until Fuyu quits: restart Fuyu when you are done");
      return opened;
    } catch (error) {
      const permanent = error instanceof ConsoleError && error.code !== "no-host";
      if (permanent || Date.now() >= deadline) throw error;
      await new Promise((done) => setTimeout(done, pollMs));
    }
  }
}

export const LOGS_COMMAND = Object.freeze({
  help: [
    "  logs [folder]        Show the development log Fuyu writes for this plugin (source: dev)",
    "    --follow             keep printing new lines",
    "    --lines <n>          how many recent lines (default 50; 0 for all)",
    "    --json               one JSON object per line",
    "    --calls              also the plugin's service calls (call lines)",
    "    --data-dir <folder>  plugin host data directory containing plugins.yml",
  ],
  options: { follow: { type: "boolean", short: "f" }, lines: { type: "string" }, json: { type: "boolean" }, calls: { type: "boolean" }, "data-dir": { type: "string" } },
  run({ values, positionals }, io, out) {
    const root = realPath(resolve(io.cwd, positionals[0] ?? "."));
    const id = String(readManifest(root).name ?? "");
    const lines = values.lines === undefined ? 50 : Number(values.lines);
    if (!Number.isInteger(lines) || lines < 0) throw new UsageError("--lines takes a whole number");
    const dataDir = dataDirOf(values, io);
    const file = devLogFile(dataDir, id);
    const print = printer(io, { calls: values.calls });
    const listed = readDevLog(file).filter((record) => keepRecord(record, values) && (values.json || shownRecord(record)));
    const records = lines > 0 ? listed.slice(-lines) : listed;
    if (records.length === 0 && !values.follow) out.out(`no development log for ${id} in ${out.show(file)}`);
    for (const record of records) print(record, values.json);
    if (!values.follow) return 0;
    const follower = followDevLog(file, (record) => print(record, values.json), { keepAlive: true });
    return new Promise((done) => {
      const stop = () => {
        follower.close();
        done(0);
      };
      process.once("SIGINT", stop);
      io.signal?.addEventListener?.("abort", stop, { once: true });
    });
  },
});
