import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { signUpdate } from "./ci-build.mjs";
import { macArchiveProblem, macFiles, verifyMacResources } from "./mac-build.mjs";
import { appNotarizedProblem, developerIdentity, notarizeDmg, notaryProblem } from "./mac-notarize.mjs";
import { releaseClock } from "./timing.mjs";
import { loadSigningEnvironment } from "./release-signing.mjs";
import { readVersion, VERSION_FILES } from "./versions.mjs";
import { lockHeld, takeLock } from "../build/build-exe.mjs";
import { mainCheckout, PUBLISH_DIR, targetDir } from "../build/build-dirs.mjs";

export const SETUP_DOC = "docs/features/updater.md「在本机编 Mac 版」";
const BUNDLE_CONFIGS = ["--config", "src/desktop/tauri/tauri.bundle-macos.conf.json", "--config", "src/desktop/tauri/tauri.release.conf.json"];

export function findDeveloperId(run) {
  const found = run("security", ["find-identity", "-v", "-p", "codesigning"], { capture: true, allowFailure: true });
  return found.status === 0 ? developerIdentity(found.stdout) : null;
}

export function localMacProblem(run, { platform = process.platform, arch = process.arch, env = process.env } = {}) {
  if (platform !== "darwin" || arch !== "arm64") return "this machine is not an Apple Silicon Mac";
  if (!findDeveloperId(run)) {
    return `no "Developer ID Application" certificate in this Mac's keychain, so the app would not be signed and notarized like the GitHub build; set it up once as in ${SETUP_DOC}`;
  }
  return notaryProblem(env);
}

export function signatureProblem(run, app, identity) {
  const verified = run("codesign", ["--verify", "--deep", "--strict", app], { capture: true, allowFailure: true });
  if (verified.status !== 0) return `codesign does not accept ${app}: ${`${verified.stderr ?? ""}`.trim()}`;
  const details = run("codesign", ["-dv", "--verbose=2", app], { capture: true, allowFailure: true });
  if (!`${details.stdout ?? ""}${details.stderr ?? ""}`.includes(`Authority=${identity}\n`)) {
    return `${app} is not signed with "${identity}", so Mac users would have to grant Fuyu its permissions again`;
  }
  return null;
}

export function buildMacHere(run, { version, dir, target, clock = releaseClock, verify = verifyMacResources, verifyArchive = macArchiveProblem, sign = signUpdate, env = process.env }) {
  const identity = findDeveloperId(run);
  if (!identity) return localMacProblem(run, { env });
  if (run("node", ["scripts/release/mac-build.mjs", "config"], { allowFailure: true }).status !== 0) return "could not write the macOS release config";
  const built = run("pnpm", ["tauri", "build", "--ci", "--bundles", "app,dmg", ...BUNDLE_CONFIGS], { allowFailure: true, env: { CARGO_TARGET_DIR: target, APPLE_SIGNING_IDENTITY: identity } });
  if (built.status !== 0) return "the macOS build on this machine failed";
  const bundle = join(target, "release", "bundle");
  const app = join(bundle, "macos", "Fuyu.app");
  const dmgDir = join(bundle, "dmg");
  const dmg = existsSync(dmgDir) ? readdirSync(dmgDir).find((name) => name.endsWith(".dmg") && name.includes(`_${version}_`)) : undefined;
  if (!existsSync(app) || !dmg) return `the macOS build on this machine has no ${app} or no dmg for ${version} in ${dmgDir}`;
  const unsigned = signatureProblem(run, app, identity);
  if (unsigned) return unsigned;
  const unnotarized = appNotarizedProblem(run, app) ?? notarizeDmg(run, join(dmgDir, dmg), { identity, env });
  if (unnotarized) return unnotarized;
  try {
    verify(app);
  } catch (error) {
    return error.message;
  }
  const files = macFiles(dir, version);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  if (run("tar", ["-czf", files.archive, "-C", join(bundle, "macos"), "Fuyu.app"], { allowFailure: true, env: { COPYFILE_DISABLE: "1" } }).status !== 0) return `could not pack ${app}`;
  const badArchive = verifyArchive(files.archive);
  if (badArchive) return badArchive;
  copyFileSync(join(dmgDir, dmg), files.dmg);
  clock.done("macOS local build", `Built the macOS app and dmg on this machine, signed with "${identity}" and notarized by Apple.`);
  if (!sign(files.archive, version) || !existsSync(files.signature)) return "could not sign the macOS update package with the updater key";
  clock.done("macOS signing", "The macOS update package is signed for the updater.");
  return null;
}

function cliRun(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: "utf8", stdio: options.capture ? "pipe" : "inherit", env: options.env ? { ...process.env, ...options.env } : process.env });
  return { status: result.status, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
}

function packedProblem(run, files) {
  const badArchive = macArchiveProblem(files.archive);
  if (badArchive) return badArchive;
  if (run("hdiutil", ["verify", files.dmg], { capture: true }).status !== 0) return `hdiutil does not accept ${files.dmg}`;
  return null;
}

function buildHere(argv) {
  const targetFlag = argv.indexOf("--target");
  const target = targetFlag >= 0 ? argv[targetFlag + 1] : targetDir(mainCheckout(), PUBLISH_DIR);
  const lock = join(targetDir(mainCheckout(), PUBLISH_DIR), ".release.lock");
  let holder = null;
  try {
    holder = JSON.parse(readFileSync(lock, "utf8"));
  } catch {
  }
  if (lockHeld(holder)) return `a pnpm release (pid ${holder.pid}) is running; try again after it`;
  const why = localMacProblem(cliRun);
  if (why) return why;
  Object.assign(process.env, loadSigningEnvironment());
  const version = readVersion("tauri", readFileSync(VERSION_FILES.tauri, "utf8"));
  const dir = join(mkdtempSync(join(tmpdir(), "fuyu-mac-local-")), "macos");
  takeLock(lock);
  process.on("exit", () => rmSync(lock, { force: true }));
  console.log(`Building v${version} for macOS on this machine into ${dir} (cargo target ${target}); nothing is uploaded or published.`);
  const problem = buildMacHere(cliRun, { version, dir, target }) ?? packedProblem(cliRun, macFiles(dir, version));
  if (problem) return problem;
  for (const name of readdirSync(dir)) console.log(`  ${name}  ${(statSync(join(dir, name)).size / 1048576).toFixed(1)} MB`);
  return null;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, ...rest] = process.argv.slice(2);
  if (command === "check") {
    const problem = localMacProblem(cliRun);
    console.log(problem ? `✗ ${problem}` : `✓ "${findDeveloperId(cliRun)}" and the notarization key are ready; pnpm release can build the Mac version on this machine.`);
    process.exit(problem ? 1 : 0);
  }
  if (command !== "build") {
    console.error("usage: node scripts/release/mac-local.mjs check | build [--target <cargo target dir>]");
    process.exit(2);
  }
  const problem = buildHere(rest);
  console.log(problem ? `✗ ${problem}` : "✓ Built, signed, packed and verified the Mac version on this machine (dry run, nothing uploaded).");
  process.exit(problem ? 1 : 0);
}
