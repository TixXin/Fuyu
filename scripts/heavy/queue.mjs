import { mkdirSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { TARGET_ROOT_ENV } from "../build/build-dirs.mjs";
import { workspaceAt } from "../check/rust-roots.mjs";
import { bookedGB, settlingGB } from "./memory.mjs";

export const HEAVY_ENV = "FUYU_HEAVY";
const NOTE_EVERY_MS = 30_000;
const UNCLAIMED_SLOT_MS = 30_000;
const SILENT_TICKET_MS = 60_000;

export function queueDir(env = process.env) {
  return env.FUYU_HEAVY_DIR || path.join(os.homedir(), ".cache", "fuyu-heavy");
}

export function availableRamGB() {
  return process.availableMemory() / (1024 ** 3);
}

export function loadLimit(env = process.env, { platform = process.platform, cpus = os.availableParallelism() } = {}) {
  if (platform !== "darwin") return null;
  const set = env.FUYU_HEAVY_MAX_LOAD?.trim();
  if (set === "0" || set === "off") return null;
  const limit = Number(set);
  return Number.isFinite(limit) && limit > 0 ? limit : cpus * 1.5;
}

export function slotCount(env = process.env, cpus = os.availableParallelism()) {
  const set = Number(env.FUYU_HEAVY_SLOTS);
  if (Number.isInteger(set) && set > 0) return set;
  return Math.max(1, Math.floor(cpus / 5));
}

export function alive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

export function sleepSync(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function readJson(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

function list(dir) {
  try {
    return readdirSync(dir).filter((name) => !name.startsWith(".")).sort();
  } catch {
    return [];
  }
}

function silent(file) {
  try {
    return Date.now() - statSync(file).mtimeMs > SILENT_TICKET_MS;
  } catch {
    return false;
  }
}

export function readTickets(dir, isAlive = alive) {
  const tickets = [];
  for (const name of list(dir)) {
    const file = path.join(dir, name);
    const data = readJson(file);
    if (!data) continue;
    if (!isAlive(data.pid) || (data.refreshed && silent(file))) {
      rmSync(file, { force: true });
      continue;
    }
    tickets.push({ name, ...data });
  }
  return tickets;
}

export function readSlots(dir, { isAlive = alive, now = Date.now } = {}) {
  const held = [];
  for (const name of list(dir)) {
    const slot = path.join(dir, name);
    const owner = readJson(path.join(slot, "owner.json"));
    if (owner && !isAlive(owner.pid)) {
      rmSync(slot, { recursive: true, force: true });
      continue;
    }
    if (!owner) {
      let age = 0;
      try {
        age = now() - statSync(slot).mtimeMs;
      } catch {
        continue;
      }
      if (age > UNCLAIMED_SLOT_MS) {
        rmSync(slot, { recursive: true, force: true });
        continue;
      }
    }
    held.push({ name, ...(owner ?? { label: "?", since: now() }) });
  }
  return held;
}

export function canRun({ slots, held, ahead, laneBusy = false }) {
  const free = slots - held;
  return !laneBusy && free > 0 && ahead < free;
}

export function usedResources(held) {
  let cpu = 0;
  let ramGB = 0;
  for (const entry of held) {
    cpu += Number.isFinite(entry.cpu) && entry.cpu > 0 ? entry.cpu : 4;
    ramGB += Number.isFinite(entry.ramGB) && entry.ramGB > 0 ? entry.ramGB : 3;
  }
  return { cpu, ramGB };
}

export function canRunWeighted({
  cpuBudget,
  ramBudgetGB,
  minFreeRamGB = 4,
  held = [],
  needCpu = 2,
  needRamGB = 1.5,
  freeRamGB = 16,
  browserRamGB = 0,
  laneBusy = false,
}) {
  if (laneBusy) return false;
  if (held.length === 0 && browserRamGB === 0) return true;
  if (freeRamGB < minFreeRamGB) return false;
  if (held.length === 0) return true;
  const used = usedResources(held);
  return used.cpu + needCpu <= cpuBudget && used.ramGB + browserRamGB + needRamGB <= ramBudgetGB;
}

export const STARVED_AFTER_MS = 5 * 60 * 1000;

export function starvedAhead({ earlier, held, now, afterMs = STARVED_AFTER_MS }) {
  return earlier.find(
    (entry, at) =>
      now - entry.since >= afterMs &&
      ![...held, ...earlier.slice(0, at)].some((other) => sameLane(other, entry)),
  ) ?? null;
}

export const DEFAULT_CARGO_TARGET_DIR = "src/desktop/tauri/target/agents";
const CARGO_BIN = /(^|[\\/])cargo(\.exe)?$/i;
const CARGO_SUBCOMMANDS = new Set(["build", "test", "check", "clippy", "nextest", "run", "bench"]);

const FUYU_BIN = /(^|[\\/])(fuyu|fuyu-cli|fuyu-command)(\.exe|\.cmd)?$/i;
const PLUGIN_SUBCOMMANDS = new Set(["build", "dev"]);

export function isPluginBuild(command) {
  const words = command.map(String);
  const at = words.findIndex((word) => FUYU_BIN.test(word));
  return at !== -1 && words[at + 1] === "plugin" && PLUGIN_SUBCOMMANDS.has(words[at + 2]);
}

export function manifestPathOf(command) {
  const words = command.map(String);
  const at = words.findIndex((word) => word === "--manifest-path" || word.startsWith("--manifest-path="));
  if (at === -1) return null;
  return (words[at].includes("=") ? words[at].slice(words[at].indexOf("=") + 1) : words[at + 1]) || null;
}

export function otherTargetDir(command, { cwd = process.cwd() } = {}) {
  const manifest = manifestPathOf(command);
  const from = path.resolve(cwd, manifest ?? ".");
  const found = workspaceAt(from);
  if (found && found.workspace.name !== "desktop") {
    return { dir: path.join(found.root || path.parse(from).root, found.workspace.target, "agents"), set: true };
  }
  if (isPluginBuild(command)) return { dir: path.resolve(cwd, "src/fuyu/target/agents"), set: true };
  if (!found && manifest) return { dir: path.join(path.dirname(from), "target"), set: false };
  return null;
}

export function isCargoBuild(command) {
  const words = command.map(String);
  if (isPluginBuild(words)) return true;
  const cargoAt = words.findIndex((word) => CARGO_BIN.test(word));
  if (cargoAt === -1) return false;
  for (let index = cargoAt + 1; index < words.length; index += 1) {
    const word = words[index];
    if (word.startsWith("+") || word.startsWith("-")) continue;
    return CARGO_SUBCOMMANDS.has(word);
  }
  return false;
}

export function explicitCargoTargetDir(command, env = process.env) {
  const words = command.map(String);
  const at = words.findIndex((word) => word === "--target-dir" || word.startsWith("--target-dir="));
  if (at !== -1) {
    return words[at].includes("=") ? words[at].slice(words[at].indexOf("=") + 1) : words[at + 1];
  }
  return env.CARGO_TARGET_DIR || null;
}

export function laneOf(command, env = process.env, { cwd = process.cwd() } = {}) {
  const words = command.map(String);
  if (!words.some((word) => CARGO_BIN.test(word)) && !isPluginBuild(words)) return null;
  const dir = explicitCargoTargetDir(words, env) ?? (isCargoBuild(words) ? (otherTargetDir(words, { cwd })?.dir ?? DEFAULT_CARGO_TARGET_DIR) : null);
  const base = dir ? path.basename(path.resolve(dir)) : "target";
  const release = words.includes("--release") || words.includes("-r");
  if (base === "target") return `target:${release ? "release" : "debug"}`;
  return `target:${base}${release ? "/release" : ""}`;
}

export function targetRootOf(command, env = process.env, { cwd = process.cwd(), real = realpathSync } = {}) {
  const shared = env[TARGET_ROOT_ENV]?.trim();
  const explicit = explicitCargoTargetDir(command, env);
  const dir = path.resolve(cwd, explicit || otherTargetDir(command, { cwd })?.dir || shared || DEFAULT_CARGO_TARGET_DIR);
  const root = path.basename(dir) === "target" ? dir : path.dirname(dir);
  try {
    return real(root);
  } catch {
    return root;
  }
}

export function sameLane(a, b) {
  return Boolean(a.lane) && a.lane === b.lane && (!a.targetRoot || !b.targetRoot || a.targetRoot === b.targetRoot);
}

const minutes = (since, now) => Math.max(0, Math.round((now - since) / 60_000));

export function waitingNote({ slots, held, ahead, now, lane = null, laneBusy = false, budget = null, cost = null, freeRamGB = null, commitGB = null, browserRamGB = 0, load = null, maxLoad = null, reserved = [] }) {
  const running = held.map((entry) => `${entry.label}（${minutes(entry.since, now)} 分钟，pid ${entry.pid ?? "?"}）`).join("、") || "无";
  const why = laneBusy
    ? `正在跑的任务里有一个和你用同一个构建目录（${lane}），cargo 只能一个一个编，等它结束`
    : maxLoad !== null && held.length > 0 && load >= maxLoad
      ? `本机 1 分钟负载 ${load.toFixed(1)} 不低于上限 ${maxLoad}，等负载回落`
      : budget && freeRamGB !== null && freeRamGB < budget.minFreeRamGB
      ? `空闲内存 ${freeRamGB.toFixed(1)} GB 低于底线 ${budget.minFreeRamGB} GB，等内存回落`
      : budget && commitGB !== null
      ? `可提交内存 ${commitGB.toFixed(1)} GB 低于底线 ${budget.minFreeRamGB} GB，等内存回落`
      : reserved.length
      ? `发版的 ${reserved.map((entry) => entry.label).join("、")} 在等，空出来的先留给它`
      : `你排在第 ${ahead + 1} 位`;
  if (budget) {
    const used = usedResources(held);
    const need = cost ? `，本任务需 ${cost.cpu} CPU / ${cost.ramGB} GB` : "";
    return `[heavy] 资源预算 ${used.cpu}/${budget.cpuBudget} CPU、${(used.ramGB + browserRamGB).toFixed(1)}/${budget.ramBudgetGB} GB${need}。正在跑：${running}；${why}，轮到了会自动开始。`;
  }
  return `[heavy] 这台机器同时最多跑 ${slots} 个重任务。正在跑：${running}；${why}，轮到了会自动开始。`;
}

export function writeTicket(dir, ticket) {
  const since = ticket.release ? ticket.since - STARVED_AFTER_MS : ticket.since;
  const name = `${ticket.release ? "!" : ""}${String(since).padStart(15, "0")}-${ticket.pid}.json`;
  const temp = path.join(dir, `.${name}`);
  writeFileSync(temp, JSON.stringify({ ...ticket, since, refreshed: true }));
  renameSync(temp, path.join(dir, name));
  return name;
}

export function refreshTicket(dir, name, ticket) {
  const at = new Date();
  try {
    utimesSync(path.join(dir, name), at, at);
  } catch (error) {
    if (error.code === "ENOENT") writeTicket(dir, ticket);
  }
}

function claimSlot(dir, slots, owner) {
  for (let index = 0; index < slots; index += 1) {
    const slot = path.join(dir, `slot-${index}`);
    try {
      mkdirSync(slot);
    } catch {
      continue;
    }
    writeFileSync(path.join(slot, "owner.json"), JSON.stringify(owner));
    return slot;
  }
  return null;
}

export function acquire({
  label,
  lane = null,
  targetRoot = null,
  release = false,
  dir = queueDir(),
  slots = slotCount(),
  budget = null,
  cost = null,
  freeRam = availableRamGB,
  freeCommit = () => null,
  browsers = () => [],
  maxLoad = null,
  readLoad = () => os.loadavg()[0],
  isAlive = alive,
  now = Date.now,
  sleep = sleepSync,
  log = console.log,
  pollMs = 2000,
  pid = process.pid,
} = {}) {
  const queue = path.join(dir, "queue");
  const slotDir = path.join(dir, "slots");
  mkdirSync(queue, { recursive: true });
  mkdirSync(slotDir, { recursive: true });
  const needCpu = cost?.cpu ?? 4;
  const needRamGB = cost?.ramGB ?? 3;
  const owner = { pid, label, lane, targetRoot, cpu: needCpu, ramGB: needRamGB, cwd: process.cwd(), since: now(), ...(release ? { release } : {}) };
  const ticket = writeTicket(queue, owner);
  const maxSlotFiles = budget ? Math.max(slots, Math.ceil(budget.cpuBudget / 2) + 2) : slots;
  let noted = 0;
  try {
    for (;;) {
      refreshTicket(queue, ticket, owner);
      const held = readSlots(slotDir, { isAlive, now });
      const earlier = readTickets(queue, isAlive).filter((entry) => entry.name < ticket);
      const laneBusy = [...held, ...earlier].some((entry) => sameLane(entry, owner));
      const ahead = earlier.filter((entry) => !held.some((busy) => sameLane(busy, entry))).length;
      const freeRamGB = budget ? freeRam() : null;
      const reserved = budget ? earlier.filter((entry) => entry.release) : [];
      const kept = [...held, ...reserved];
      const starved = budget ? starvedAhead({ earlier: earlier.filter((entry) => !entry.release), held: kept, now: now() }) : null;
      const load = maxLoad === null ? null : readLoad();
      const overloaded = load !== null && held.length > 0 && load >= maxLoad;
      const pages = budget ? browsers(held) : [];
      const browserRamGB = bookedGB(pages);
      const fits = !overloaded && (budget
        ? canRunWeighted({ ...budget, held: starved ? [...kept, starved] : kept, needCpu, needRamGB, freeRamGB, browserRamGB, laneBusy })
        : canRun({ slots, held: held.length, ahead, laneBusy }));
      const running = [...held, ...pages];
      const commit = fits && budget && running.length ? freeCommit() : null;
      const commitGB = commit === null ? null : commit - settlingGB(running, now()) - bookedGB(starved ? [...reserved, starved] : reserved);
      const shortOfCommit = commitGB !== null && commitGB < budget.minFreeRamGB;
      if (fits && !shortOfCommit) {
        const slot = claimSlot(slotDir, maxSlotFiles, { ...owner, since: now() });
        if (slot) return () => rmSync(slot, { recursive: true, force: true });
      }
      if (now() - noted >= NOTE_EVERY_MS) {
        log(waitingNote({ slots, held, ahead, now: now(), lane, laneBusy, budget, cost: budget ? { cpu: needCpu, ramGB: needRamGB } : null, freeRamGB, commitGB: shortOfCommit ? commitGB : null, browserRamGB, load, maxLoad, reserved }));
        noted = now();
      }
      sleep(pollMs);
    }
  } finally {
    rmSync(path.join(queue, ticket), { force: true });
  }
}
