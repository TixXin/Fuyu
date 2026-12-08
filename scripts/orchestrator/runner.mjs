import { execFileSync, spawn, spawnSync } from "node:child_process";

export const DEFAULT_PRINT_TIMEOUT_MIN = 45;
export const DEFAULT_SILENCE_TIMEOUT_MS = 10 * 60_000;
export const DEFAULT_TOOL_SILENCE_TIMEOUT_MS = 25 * 60_000;
export const DEFAULT_MIN_QUOTA = 0.2;

const TOOL_EVENT_RE = /run_command|cargo|pnpm|test|build|verify/i;
const QUOTA_RE = /\b429\b|quota|rate[- ]?limit|resource[_ ]exhausted|usage limit/i;
const PERMISSION_RE = /permission[_ ]denied|pretooluse|not allowed|blocked by hook|approval required/i;

export function parseAgyUsage(rawText) {
  const parsed = typeof rawText === "string" ? JSON.parse(rawText) : rawText;
  const groups = parsed?.command?.data?.groups ?? [];
  const pools = {};
  for (const group of groups) {
    const name = String(group.name ?? "").toLowerCase();
    const key = name.includes("gemini") ? "gemini" : name.includes("claude") || name.includes("gpt") ? "3p" : name;
    const buckets = Array.isArray(group.buckets) ? group.buckets : [];
    let minFraction = 1;
    let earliestResetMs = null;
    const details = {};
    for (const bucket of buckets) {
      const frac = Number(bucket.remaining_fraction);
      if (Number.isFinite(frac)) {
        minFraction = Math.min(minFraction, frac);
        details[bucket.window ?? bucket.id] = frac;
      }
      const resetMs = Date.parse(bucket.reset_time ?? "");
      if (Number.isFinite(resetMs) && resetMs > 0) {
        earliestResetMs = earliestResetMs === null ? resetMs : Math.min(earliestResetMs, resetMs);
      }
    }
    pools[key] = {
      name: group.name,
      minFraction: buckets.length ? minFraction : 0,
      buckets: details,
      resetAt: earliestResetMs,
    };
  }
  return { status: parsed?.status ?? "UNKNOWN", pools };
}

function resolveCommand(command, args, platform = process.platform) {
  if (platform === "win32" && !/[\\/]/.test(command) && !/\.(exe|com)$/i.test(command)) {
    return { file: "cmd.exe", args: ["/d", "/s", "/c", command, ...args] };
  }
  return { file: command, args };
}

export function readAgyUsage({ execFn = execFileSync, command = "agy", timeoutMs = 15_000 } = {}) {
  try {
    const resolved = resolveCommand(command, ["usage", "--json"]);
    const stdout = execFn(resolved.file, resolved.args, {
      encoding: "utf8",
      timeout: timeoutMs,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    return { ok: true, ...parseAgyUsage(stdout) };
  } catch (error) {
    return { ok: false, error: error?.message ?? String(error), pools: {} };
  }
}

export function chooseModelPool(usage, { minFraction = DEFAULT_MIN_QUOTA, preferred = "gemini" } = {}) {
  if (!usage?.ok) {
    return { allowed: true, pool: preferred, degraded: true, reason: "usage-unavailable" };
  }
  const order = preferred === "3p" ? ["3p", "gemini"] : ["gemini", "3p"];
  for (const pool of order) {
    const info = usage.pools?.[pool];
    if (info && info.minFraction >= minFraction) {
      return {
        allowed: true,
        pool,
        remainingFraction: info.minFraction,
        switched: pool !== preferred,
      };
    }
  }
  const resets = order
    .map((pool) => usage.pools?.[pool]?.resetAt)
    .filter((ts) => Number.isFinite(ts) && ts > 0);
  return {
    allowed: false,
    reason: "quota_exhausted",
    resetAt: resets.length ? Math.min(...resets) : null,
  };
}

export function parseStreamLine(line) {
  const trimmed = String(line ?? "").trim();
  if (!trimmed || !trimmed.startsWith("{")) return null;
  try {
    const obj = JSON.parse(trimmed);
    return {
      raw: obj,
      type: obj.type ?? (obj.status ? "result" : "event"),
      conversationId: obj.conversation_id ?? obj.conversationId ?? null,
      toolName: obj.tool_name ?? obj.toolName ?? obj.tool ?? null,
      status: obj.status ?? null,
      error: obj.error ?? obj.message ?? null,
      usage: obj.usage ?? null,
    };
  } catch {
    return null;
  }
}

export function buildAgyArgs({
  prompt,
  model = null,
  printTimeoutMinutes = DEFAULT_PRINT_TIMEOUT_MIN,
  conversationId = null,
  settingsPath = null,
}) {
  const args = ["-p", prompt, "--output-format", "stream-json", "--print-timeout", `${printTimeoutMinutes}m`];
  if (model) args.push("--model", model);
  if (conversationId) args.push("--conversation", conversationId);
  if (settingsPath) args.push("--settings", settingsPath);
  return args;
}

export function classifyExecution({ exitCode, resultEvent, timedOut, silenceTimedOut, stderr = "" }) {
  const combined = `${resultEvent?.error ?? ""} ${stderr}`;
  if (timedOut || silenceTimedOut) {
    return { outcome: "timeout", reason: silenceTimedOut ? "silence-timeout" : "print-timeout" };
  }
  if (QUOTA_RE.test(combined)) {
    return { outcome: "quota_exhausted", reason: "quota-or-429" };
  }
  if (resultEvent?.status === "WAITING" || PERMISSION_RE.test(combined)) {
    return { outcome: "permission_denied", reason: resultEvent?.status === "WAITING" ? "headless-waiting" : "permission-denied" };
  }
  if (exitCode === 0 && (!resultEvent?.status || resultEvent.status === "SUCCESS")) {
    return { outcome: "done", reason: null };
  }
  return {
    outcome: exitCode === null ? "crash" : "failed",
    reason: resultEvent?.error ?? (stderr.trim().slice(0, 200) || `exit-code-${exitCode}`),
  };
}

export function killProcessTree(pid, { platform = process.platform, spawnSyncFn = spawnSync } = {}) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    if (platform === "win32") {
      spawnSyncFn("taskkill", ["/PID", String(pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" });
      return true;
    }
    process.kill(pid, "SIGTERM");
    return true;
  } catch {
    return false;
  }
}

export async function runHeadlessTask({
  task,
  prompt,
  workdir,
  model = null,
  command = "agy",
  printTimeoutMinutes = DEFAULT_PRINT_TIMEOUT_MIN,
  silenceTimeoutMs = DEFAULT_SILENCE_TIMEOUT_MS,
  toolSilenceTimeoutMs = DEFAULT_TOOL_SILENCE_TIMEOUT_MS,
  dryRun = true,
  onStart = null,
  onHeartbeat = null,
  spawnFn = spawn,
  killFn = killProcessTree,
}) {
  if (dryRun) {
    return {
      outcome: "dry_run",
      reason: null,
      exitCode: 0,
      conversationId: null,
      usage: null,
      events: 0,
      command: [command, ...buildAgyArgs({ prompt, model, printTimeoutMinutes })],
      taskId: task.task_id,
    };
  }

  const rawArgs = buildAgyArgs({ prompt, model, printTimeoutMinutes });
  const resolved = spawnFn === spawn ? resolveCommand(command, rawArgs) : { file: command, args: rawArgs };
  return new Promise((resolve) => {
    const child = spawnFn(resolved.file, resolved.args, {
      cwd: workdir,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    if (onStart) onStart({ pid: child.pid ?? null });

    let buffer = "";
    let stderr = "";
    let events = 0;
    let conversationId = null;
    let resultEvent = null;
    let inTool = false;
    let timedOut = false;
    let silenceTimedOut = false;
    let lastEventAt = Date.now();
    const hardDeadline = Date.now() + printTimeoutMinutes * 60_000 + 30_000;

    const timer = setInterval(() => {
      const now = Date.now();
      const limit = inTool ? toolSilenceTimeoutMs : silenceTimeoutMs;
      if (now >= hardDeadline) {
        timedOut = true;
        if (child.pid) killFn(child.pid);
      } else if (now - lastEventAt >= limit) {
        silenceTimedOut = true;
        if (child.pid) killFn(child.pid);
      }
    }, Math.min(5000, Math.max(50, Math.floor(silenceTimeoutMs / 4))));

    const handleLine = (line) => {
      const parsed = parseStreamLine(line);
      if (!parsed) return;
      events += 1;
      lastEventAt = Date.now();
      if (parsed.conversationId) conversationId = parsed.conversationId;
      if (parsed.toolName) inTool = TOOL_EVENT_RE.test(parsed.toolName);
      if (parsed.type === "result" || parsed.status) resultEvent = parsed;
      if (onHeartbeat) onHeartbeat({ event: parsed, conversationId, pid: child.pid ?? null });
    };

    child.stdout?.setEncoding("utf8");
    child.stdout?.on("data", (chunk) => {
      buffer += chunk;
      let idx = buffer.indexOf("\n");
      while (idx >= 0) {
        handleLine(buffer.slice(0, idx));
        buffer = buffer.slice(idx + 1);
        idx = buffer.indexOf("\n");
      }
    });

    child.stderr?.setEncoding("utf8");
    child.stderr?.on("data", (chunk) => {
      stderr += chunk;
    });

    child.on("error", (error) => {
      clearInterval(timer);
      resolve({
        outcome: "crash",
        reason: error.message,
        exitCode: null,
        conversationId,
        usage: resultEvent?.usage ?? null,
        events,
      });
    });

    child.on("close", (code) => {
      clearInterval(timer);
      if (buffer.trim()) handleLine(buffer);
      const classified = classifyExecution({ exitCode: code, resultEvent, timedOut, silenceTimedOut, stderr });
      resolve({
        ...classified,
        exitCode: code,
        conversationId,
        usage: resultEvent?.usage ?? null,
        events,
      });
    });
  });
}
