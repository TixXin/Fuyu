import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { fullest, macKinds, parseDrawables, parseFootprint, parseHeapHoles, parseProcesses, steadyKinds, toMb, windowsReading } from "./memory-report.mjs";

const MAX_OUTPUT = 64 * 1024 * 1024;
const REMOTE_TIMEOUT = 30_000;
const SAMPLES = 5;
const SAMPLE_GAP = 1_200;
const MARK = "FUYU-MEMORY ";
const FROM_STDIN = "& ([scriptblock]::Create([Console]::In.ReadToEnd()))";

export function run(command, args, { input, timeout = 0 } = {}) {
  return new Promise((resolve, reject) => {
    const child = execFile(command, args, { maxBuffer: MAX_OUTPUT, timeout, windowsHide: true }, (error, stdout, stderr) => {
      if (error) reject(new Error(`${command} 没跑成：${String(stderr || error.message).trim().split("\n")[0]}`));
      else resolve(stdout);
    });
    child.stdin.on("error", () => {});
    child.stdin.end(input ?? "");
  });
}

async function macProcesses() {
  const [paths, commands] = await Promise.all([run("ps", ["-axwwo", "pid=,ppid=,comm="]), run("ps", ["-axwwo", "pid=,args="])]);
  return parseProcesses(paths, commands);
}

const footprint = (pids, ...flags) => run("footprint", [...flags, "-f", "bytes", ...pids.map(String)]);
const pidsOf = ({ main, plugins }) => [main, ...plugins].map((entry) => entry.pid);

const threadsOf = (pids) => Promise.all(pids.map(async (pid) => (await run("ps", ["-M", "-p", String(pid)])).trim().split("\n").length - 1));
const sum = (values) => values.reduce((total, value) => total + value, 0);

async function macVersion(path) {
  const app = /^(.*\.app)\/Contents\/MacOS\//.exec(path)?.[1];
  if (!app) return "";
  return (await run("plutil", ["-extract", "CFBundleShortVersionString", "raw", join(app, "Contents", "Info.plist")]).catch(() => "")).trim();
}

async function macReading(picked, { heap }) {
  const pids = pidsOf(picked);
  const taken = [];
  for (let index = 0; index < SAMPLES; index += 1) {
    if (index) await pause(SAMPLE_GAP);
    taken.push(parseFootprint(await footprint(pids)));
  }
  const usual = fullest(taken);
  const threads = await threadsOf(pids);
  const own = (pid) => usual.processes.find((found) => found.pid === pid);
  const reading = {
    version: await macVersion(picked.main.path),
    totalMb: toMb(usual.total),
    peakMb: toMb(own(pids[0]).peak),
    ...macKinds(usual),
    threads: sum(threads),
    processes: pids.map((pid, index) => ({ pid, role: index ? "plugins" : "main", mb: toMb(own(pid).footprint), threads: threads[index] })),
    samples: taken.map((found) => toMb(found.total)),
    drawables: parseDrawables(await footprint(pids, "-v")),
  };
  return heap ? { ...reading, heapHolesMb: parseHeapHoles(await run("vmmap", ["-summary", String(pids[0])])) } : reading;
}

async function macSample(picked) {
  const pids = pidsOf(picked);
  return { ...steadyKinds(await footprint(pids, "-v")), threads: sum(await threadsOf(pids)) };
}

export function shellCommand(host) {
  const encoded = Buffer.from(FROM_STDIN, "utf16le").toString("base64");
  const powershell = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-OutputFormat", "Text", "-EncodedCommand", encoded];
  if (!host) return ["powershell", powershell];
  return ["ssh", ["-o", "BatchMode=yes", "-o", "ConnectTimeout=8", "--", host, "powershell", ...powershell]];
}

export function parseWindows(output) {
  const line = output.split(/\r?\n/).find((found) => found.startsWith(MARK));
  if (!line) throw new Error("Windows 那边没有给出结果");
  return JSON.parse(line.slice(MARK.length));
}

async function windowsProcesses(host) {
  const [command, args] = shellCommand(host);
  return parseWindows(await run(command, args, { input: readFileSync(join(import.meta.dirname, "memory-windows.ps1"), "utf8"), timeout: REMOTE_TIMEOUT }));
}

export function readerFor({ platform, host }) {
  if (platform === "mac") return { list: macProcesses, read: macReading, sample: macSample };
  const read = async (picked) => ({ ...windowsReading(picked), version: picked.main.version, otherChildren: picked.main.otherChildren });
  return { list: () => windowsProcesses(host), read, sample: read };
}
