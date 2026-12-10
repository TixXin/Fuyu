import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { IDENTITY } from "../macos/self-signed-cert.mjs";
import { signUpdate } from "./ci-build.mjs";
import { macFiles, verifyMacResources } from "./mac-build.mjs";
import { releaseClock } from "./timing.mjs";

export const SETUP_DOC = "docs/features/updater.md「在本机编 Mac 版」";
const BUNDLE_CONFIGS = ["--config", "src/desktop/tauri/tauri.bundle-macos.conf.json", "--config", "src/desktop/tauri/tauri.release.conf.json"];

export function localMacProblem(run, { platform = process.platform, arch = process.arch } = {}) {
  if (platform !== "darwin" || arch !== "arm64") return "this machine is not an Apple Silicon Mac";
  const found = run("security", ["find-identity", "-v", "-p", "codesigning"], { capture: true, allowFailure: true });
  if (found.status !== 0 || !found.stdout.includes(`"${IDENTITY}"`)) {
    return `no trusted "${IDENTITY}" certificate in this Mac's keychain, so the app would not be signed like the GitHub build; set it up once as in ${SETUP_DOC}`;
  }
  return null;
}

export function signatureProblem(run, app) {
  const verified = run("codesign", ["--verify", "--deep", "--strict", app], { capture: true, allowFailure: true });
  if (verified.status !== 0) return `codesign does not accept ${app}: ${`${verified.stderr ?? ""}`.trim()}`;
  const details = run("codesign", ["-dv", "--verbose=2", app], { capture: true, allowFailure: true });
  if (!`${details.stdout ?? ""}${details.stderr ?? ""}`.includes(`Authority=${IDENTITY}\n`)) {
    return `${app} is not signed with "${IDENTITY}", so Mac users would have to grant Fuyu its permissions again`;
  }
  return null;
}

export function buildMacHere(run, { version, dir, target, clock = releaseClock, verify = verifyMacResources, sign = signUpdate }) {
  if (run("node", ["scripts/release/mac-build.mjs", "config"], { allowFailure: true }).status !== 0) return "could not write the macOS release config";
  const built = run("pnpm", ["tauri", "build", "--ci", "--bundles", "app,dmg", ...BUNDLE_CONFIGS], { allowFailure: true, env: { CARGO_TARGET_DIR: target, APPLE_SIGNING_IDENTITY: IDENTITY } });
  if (built.status !== 0) return "the macOS build on this machine failed";
  const bundle = join(target, "release", "bundle");
  const app = join(bundle, "macos", "Fuyu.app");
  const dmgDir = join(bundle, "dmg");
  const dmg = existsSync(dmgDir) ? readdirSync(dmgDir).find((name) => name.endsWith(".dmg") && name.includes(`_${version}_`)) : undefined;
  if (!existsSync(app) || !dmg) return `the macOS build on this machine has no ${app} or no dmg for ${version} in ${dmgDir}`;
  const unsigned = signatureProblem(run, app);
  if (unsigned) return unsigned;
  try {
    verify(app);
  } catch (error) {
    return error.message;
  }
  const files = macFiles(dir, version);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  if (run("tar", ["-czf", files.archive, "-C", join(bundle, "macos"), "Fuyu.app"], { allowFailure: true }).status !== 0) return `could not pack ${app}`;
  copyFileSync(join(dmgDir, dmg), files.dmg);
  clock.done("macOS local build", `Built the macOS app and dmg on this machine, signed with "${IDENTITY}".`);
  if (!sign(files.archive) || !existsSync(files.signature)) return "could not sign the macOS update package with the updater key";
  clock.done("macOS signing", "The macOS update package is signed for the updater.");
  return null;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const run = (command, args) => {
    const result = spawnSync(command, args, { encoding: "utf8" });
    return { status: result.status, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
  };
  if (process.argv[2] !== "check") {
    console.error("usage: node scripts/release/mac-local.mjs check");
    process.exit(2);
  }
  const problem = localMacProblem(run);
  console.log(problem ? `✗ ${problem}` : `✓ "${IDENTITY}" is ready; pnpm release can build the Mac version on this machine.`);
  process.exit(problem ? 1 : 0);
}
