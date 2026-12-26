import { execFileSync } from "node:child_process";
import { readFileSync, rmSync, statSync } from "node:fs";
import { alive } from "../heavy/queue.mjs";
import { heldMain, refLocks } from "./indexLock.mjs";
import { takeJournal } from "./syncJournal.mjs";

export const DEAD_LOCK_MS = 5 * 60_000;
const START_SLACK_MS = 2_000;
const FILE_WATCHER = String.raw`^"?(?:(?:(?!\s-).)*[\\/])?git(?:\.exe)?"?\s+fsmonitor--daemon\s+run(?:\s+--[\w-]+(?:=\S*)?)*\s*$`;
const WINDOWS_GITS = `Get-CimInstance Win32_Process -Filter "Name LIKE 'git%'" -ErrorAction Stop | Where-Object { $_.CommandLine -notmatch '${FILE_WATCHER}' } | ForEach-Object { "$($_.ProcessId) $([DateTimeOffset]::new($_.CreationDate).ToUnixTimeMilliseconds())" }`;

const run = (file, args) => execFileSync(file, args, { encoding: "utf8", env: { ...process.env, LC_ALL: "C" }, stdio: ["ignore", "pipe", "ignore"], timeout: 30_000, windowsHide: true });

export function sinceElapsed(etime, now) {
  const [, days = 0, hours = 0, minutes, seconds] = /^(?:(?:(\d+)-)?(\d+):)?(\d+):(\d+)$/.exec(etime).map((part) => part && Number(part));
  return now - (((days * 24 + hours) * 60 + minutes) * 60 + seconds) * 1000;
}

export function gitsListed(names, commands, now) {
  const watcher = new RegExp(FILE_WATCHER, "i");
  const watching = new Set(commands.split("\n").map((line) => /^\s*(\d+)\s+(.*)$/.exec(line)).filter((found) => found && watcher.test(found[2])).map(([, pid]) => pid));
  return names.split("\n").map((line) => /^\s*(\d+)\s+(\S+)\s+(?:.*\/)?git[^/]*$/.exec(line)).filter((found) => found && !watching.has(found[1])).map(([, pid, etime]) => ({ pid: Number(pid), started: sinceElapsed(etime, now) }));
}

export function runningGits(platform = process.platform) {
  if (platform === "win32") {
    return run("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_GITS]).split(/\r?\n/).filter(Boolean).map((line) => {
      const [pid, started] = line.split(" ").map(Number);
      return { pid, started };
    });
  }
  const now = Date.now();
  return gitsListed(run("ps", ["-A", "-o", "pid=,etime=,comm="]), run("ps", ["-ww", "-A", "-o", "pid=,command="]), now);
}

function look(file) {
  try {
    const { mtimeMs, ino } = statSync(file);
    return { mtimeMs, ino, text: readFileSync(file, "utf8").trim() };
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

function leftBy(journal, [head, main]) {
  if (main?.text !== journal.merged || main.mtimeMs < journal.since) return false;
  return !head || (head.text === "" && head.mtimeMs >= journal.since);
}

function whyUnsure(journal, [headFile, mainFile], main, running) {
  const byHand = (look) => `。要手动处理：先看${look}，确认没有 git 在写这个仓库，再把 ${mainFile} 和 ${headFile} 一起删掉`;
  if (alive(journal.pid)) return `写它的进程（pid ${journal.pid}）还在，没动它${byHand(`pid ${journal.pid} 是什么程序`)}`;
  if (!(Date.now() - main.mtimeMs >= DEAD_LOCK_MS)) return `放了还不到 ${DEAD_LOCK_MS / 60_000} 分钟，没动它；到时候再跑一次会自己清掉`;
  let gits;
  try {
    gits = running();
  } catch {
    return `查不到有哪些 git 在跑，没动它${byHand("有哪些 git 在跑")}`;
  }
  const older = gits.filter(({ started }) => !(started > main.mtimeMs + START_SLACK_MS)).map(({ pid }) => pid).join("、");
  return older ? `有比它更早开始、还没退出的 git（pid ${older}），认不准是不是在用它，没动它${byHand(`pid ${older} 是什么程序`)}` : null;
}

export function clearDeadLock(cwd, journal, { running = runningGits } = {}) {
  const files = refLocks(cwd);
  let seen = files.map(look);
  if (!leftBy(journal, seen)) return { ok: true };
  if (Date.now() - seen[1].mtimeMs < DEAD_LOCK_MS) {
    heldMain(cwd);
    seen = files.map(look);
    if (!leftBy(journal, seen)) return { ok: true };
  }
  const why = whyUnsure(journal, files, seen[1], running);
  if (why) return { ok: false, failed: `${files[1]} 像是上一轮同步被强杀留下的，但${why}` };
  if (!takeJournal(cwd, journal)) return { ok: false, busy: "另一轮同步" };
  if (JSON.stringify(files.map(look)) !== JSON.stringify(seen)) return { ok: false, failed: `${files[1]} 刚刚变了，没动它` };
  for (const file of files) rmSync(file, { force: true });
  return { ok: true };
}
