import { spawnSync } from "node:child_process";

export const PWSH_START_MS = 20_000;
export const PWSH_RUN_MS = 60_000;

export function probePwsh(run = spawnSync, platform = process.platform) {
  const result = run("pwsh", ["-NoProfile", "-NonInteractive", "-Command", "exit 0"], { timeout: PWSH_START_MS, stdio: "ignore" });
  if (result.status === 0) return { skip: false, broken: null };
  const why = result.error?.code === "ETIMEDOUT" ? `pwsh did not start within ${PWSH_START_MS / 1000} s` : result.error?.code === "ENOENT" ? "pwsh is not installed" : `pwsh exited with ${result.status ?? result.signal}`;
  if (platform === "win32" && result.error?.code !== "ENOENT") return { skip: false, broken: why };
  return { skip: `needs PowerShell 7 (pwsh), which the remote Windows runner and Windows CI have (${why})`, broken: null };
}

export const PWSH = probePwsh();

export function assertPwshStarts(assert) {
  assert.equal(PWSH.broken, null, `PowerShell is broken on this machine, failing fast instead of waiting: ${PWSH.broken}`);
}

export function deadline(ms, what) {
  const until = Date.now() + ms;
  return () => {
    if (Date.now() > until) throw new Error(`${what} after ${Math.round(ms / 1000)} s`);
  };
}
