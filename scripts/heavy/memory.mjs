import { execFileSync } from "node:child_process";

const READ_TIMEOUT_MS = 15_000;
const READ_EVERY_MS = 10_000;
const SETTLE_MS = 60_000;
const DEFAULT_ENTRY_GB = 3;
const WINDOWS_COMMIT = "(Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory";

const askWindows = () => execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_COMMIT], {
  encoding: "utf8",
  stdio: ["ignore", "pipe", "ignore"],
  timeout: READ_TIMEOUT_MS,
  windowsHide: true,
});

export function freeCommitGB({ platform = process.platform, ask = askWindows } = {}) {
  if (platform !== "win32") return null;
  try {
    const kilobytes = Number(ask().trim() || NaN);
    return Number.isFinite(kilobytes) ? kilobytes / (1024 ** 2) : null;
  } catch (error) {
    return error.code === "ETIMEDOUT" ? 0 : null;
  }
}

export function commitReader({ read = freeCommitGB, now = Date.now } = {}) {
  let at = -Infinity;
  let value = null;
  return () => {
    if (now() - at >= READ_EVERY_MS) {
      value = read();
      at = now();
    }
    return value;
  };
}

export function bookedGB(entries) {
  return entries.reduce((sum, entry) => sum + (entry.ramGB > 0 ? entry.ramGB : DEFAULT_ENTRY_GB), 0);
}

export function settlingGB(running, now) {
  return bookedGB(running.filter((entry) => now - entry.since < SETTLE_MS));
}
