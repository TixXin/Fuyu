import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { readSlots } from "./queue.mjs";

export const RELEASE_ENV = "FUYU_HEAVY_RELEASE";
const KINDS = [
  ["verify", /(^|[\\/])scripts[\\/]mq[\\/]land-check\.mjs$/],
  ["build", /(^|[\\/])scripts[\\/](build[\\/]build-exe|release[\\/]windows-build)\.mjs$/],
  ["regression", /(^|[\\/])scripts[\\/]regression[\\/]run-regression\.mjs$/],
];
const RELEASE_FLOW = /^\s*("[^"]*[\\/]node(\.exe)?"|\S*node(\.exe)?)\s+"?([^\s"]*[\\/])?scripts[\\/]release[\\/](open-pr|release)\.mjs(?=["\s]|$)/i;
const RUNNER_JOB = /^\s*("[^"]*[\\/]pwsh(\.exe)?"|\S*pwsh(\.exe)?)\s.*-File\s+"?[^"]*[\\/]out[\\/][0-9a-z]+-\d+\.ps1(?=["\s]|$)/i;
const WINDOWS_TABLE = 'Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.CommandLine)" }';

export function processList(platform = process.platform) {
  const [file, args] = platform === "win32"
    ? ["powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_TABLE]]
    : ["ps", ["-A", "-ww", "-o", "pid=,ppid=,command="]];
  return execFileSync(file, args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "ignore"], timeout: 60_000, windowsHide: true });
}

export function releaseKind(command) {
  const words = command.slice(0, 3).map(String);
  return KINDS.find(([, script]) => words.some((word) => script.test(word)))?.[0] ?? null;
}

export function startedByRelease({ start = process.pid, list = processList } = {}) {
  let processes;
  try {
    processes = new Map(list().split(/\r?\n/).map((line) => /^\s*(\d+)\s+(\d+)\s*(.*)$/.exec(line)).filter(Boolean).map(([, pid, parent, command]) => [Number(pid), { parent: Number(parent), command }]));
  } catch {
    return null;
  }
  const seen = new Set();
  for (let pid = start; processes.has(pid) && !seen.has(pid); pid = processes.get(pid).parent) {
    const { command } = processes.get(pid);
    if (RELEASE_FLOW.test(command) || (seen.size === 1 && RUNNER_JOB.test(command))) return true;
    seen.add(pid);
  }
  return false;
}

export function releaseJob(command, env = process.env, { proven = startedByRelease, log = console.log } = {}) {
  if (env[RELEASE_ENV] !== "1") return null;
  const kind = releaseKind(command);
  if (!kind) return null;
  const found = proven();
  if (found) return kind;
  log(found === null
    ? "[heavy] 查不到这台机器的进程列表，认不出是不是发版启动的，这次照常排队。"
    : `[heavy] ${RELEASE_ENV} 只在 pnpm release:open 和 pnpm release 里生效，这次照常排队。`);
  return null;
}

export function claimRelease({ dir, kind, label, pid = process.pid, now = Date.now, isAlive }) {
  const passes = path.join(dir, "release");
  mkdirSync(passes, { recursive: true });
  readSlots(passes, { now, isAlive });
  const pass = path.join(passes, kind);
  try {
    mkdirSync(pass);
  } catch (error) {
    if (error.code === "EEXIST") return null;
    throw error;
  }
  writeFileSync(path.join(pass, "owner.json"), JSON.stringify({ pid, label, since: now() }));
  return () => rmSync(pass, { recursive: true, force: true });
}
