import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const STAGE_DIR = "target/fuyu-cli";
export const WINDOWS_STAGED = `${STAGE_DIR}/fuyu.exe`;
export const WINDOWS_SHIPPED = "bin/fuyu.exe";
export const MAC_SIDECAR = `${STAGE_DIR}/fuyu-cli`;
export const MAC_SHIPPED = "Contents/MacOS/fuyu-cli";

export function cliBundle(platform) {
  if (platform === "win32") return { resources: { [WINDOWS_STAGED]: WINDOWS_SHIPPED } };
  if (platform === "darwin") return { externalBin: [MAC_SIDECAR] };
  return {};
}

export function withCli(bundle, platform) {
  const cli = cliBundle(platform);
  const next = { ...bundle };
  if (cli.resources) next.resources = { ...(bundle.resources ?? {}), ...cli.resources };
  if (cli.externalBin) next.externalBin = [...(bundle.externalBin ?? []), ...cli.externalBin];
  return next;
}

export function hostTriple(run = spawnSync) {
  const out = run("rustc", ["-vV"], { encoding: "utf8" }).stdout ?? "";
  const triple = out.match(/^host:\s*(\S+)/m)?.[1];
  if (!triple) throw new Error("could not read the host target from rustc -vV");
  return triple;
}

export function stagedFile(tauriDir, platform, triple) {
  return platform === "win32" ? join(tauriDir, WINDOWS_STAGED) : join(tauriDir, `${MAC_SIDECAR}-${triple}`);
}

export function buildCli({ root = ".", platform = process.platform, env = process.env, run = spawnSync } = {}) {
  const tauriDir = join(root, "src", "desktop", "tauri");
  const targetDir = env.CARGO_TARGET_DIR ? resolve(env.CARGO_TARGET_DIR) : join(tauriDir, "target");
  const args = ["build", "--release", "-p", "fuyu-cli", "--manifest-path", join(tauriDir, "Cargo.toml")];
  const status = run("cargo", args, { stdio: "inherit", env: { ...env, CARGO_TARGET_DIR: targetDir } }).status;
  if (status !== 0) throw new Error("building the fuyu command (cargo build -p fuyu-cli) failed");
  const built = join(targetDir, "release", platform === "win32" ? "fuyu-cli.exe" : "fuyu-cli");
  if (!existsSync(built)) throw new Error(`the fuyu command was not built at ${built}`);
  const staged = stagedFile(tauriDir, platform, platform === "win32" ? "" : hostTriple(run));
  mkdirSync(join(tauriDir, STAGE_DIR), { recursive: true });
  copyFileSync(built, staged);
  return staged;
}

export function verifyMacCli(appDir) {
  const file = join(appDir, MAC_SHIPPED);
  if (!existsSync(file)) throw new Error(`Missing the fuyu command: ${file}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    console.log(`fuyu command staged at ${buildCli()}`);
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
