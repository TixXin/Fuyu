import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";
import { downloadCiBuild, signUpdate, startCiBuild } from "./ci-build.mjs";
import { isPrerelease } from "./channel.mjs";
import { releaseClock } from "./timing.mjs";
import { msiNames, msiVersion } from "./msi-version.mjs";
import { prepareReleaseResources, releaseResources } from "../plugins-v3/release-resources.mjs";
import { buildCli, withCli } from "../fuyu-cli/bundle.mjs";
import { packMsix } from "../msix/package.mjs";
import { portableName, writePortableZip } from "./portable-zip.mjs";
import { checkExe } from "./comctl32-check.mjs";

export const WINDOWS_WORKFLOW = "release-windows.yml";

export function windowsArtifact(version) {
  return `fuyu-windows-${version}`;
}

export function windowsOverlay(config, version) {
  const pubkey = (config.plugins?.updater?.pubkey ?? "").trim();
  if (!pubkey) throw new Error("src/desktop/tauri/tauri.conf.json has no plugins.updater.pubkey; the built app would reject every update.");
  if (config.version !== version) throw new Error(`src/desktop/tauri/tauri.conf.json is ${config.version}, not ${version}.`);
  const wix = msiVersion(version);
  return {
    plugins: { updater: { pubkey } },
    bundle: withCli({ createUpdaterArtifacts: false, resources: releaseResources(), ...(wix ? { windows: { wix: { version: wix } } } : {}) }, "win32"),
  };
}

export function windowsFiles(releaseDir, version) {
  const nsis = join(releaseDir, "bundle", "nsis");
  const msiDir = join(releaseDir, "bundle", "msi");
  const msixDir = join(releaseDir, "bundle", "msix");
  const msi = existsSync(msiDir) ? readdirSync(msiDir).find((name) => msiNames(version).some((suffix) => name.endsWith(suffix))) : undefined;
  const msix = existsSync(msixDir) ? readdirSync(msixDir).find((name) => name.endsWith(".msix")) : undefined;
  return {
    installer: join(nsis, `Fuyu_${version}_x64-setup.exe`),
    msi: msi ? join(msiDir, msi) : null,
    exe: join(releaseDir, "fuyu.exe"),
    portable: join(releaseDir, "bundle", "portable", portableName(version)),
    msix: msix ? join(msixDir, msix) : null,
  };
}

export function portableResources() {
  return withCli({ resources: releaseResources() }, "win32").resources;
}

export function writeWindowsPortable(releaseDir, version, tauriDir = "src/desktop/tauri") {
  const files = windowsFiles(releaseDir, version);
  return writePortableZip({ exe: files.exe, resources: portableResources(), tauriDir, out: files.portable });
}

export async function writeWindowsMsix(releaseDir, version, cwd = process.cwd()) {
  if (isPrerelease(version)) return null;
  const files = windowsFiles(releaseDir, version);
  return packMsix({ exe: files.exe, out: join(releaseDir, "bundle", "msix"), cwd });
}

export function stageWindowsMsix(releaseDir, version, outDir) {
  if (isPrerelease(version)) return null;
  const msix = windowsFiles(releaseDir, version).msix;
  if (!msix || !existsSync(msix)) return null;
  mkdirSync(outDir, { recursive: true });
  const dest = join(outDir, basename(msix));
  copyFileSync(msix, dest);
  if (existsSync(`${msix}.sha256`)) copyFileSync(`${msix}.sha256`, `${dest}.sha256`);
  return dest;
}

export function startWindowsBuild(run, { repo, revision, version }) {
  return startCiBuild(run, { workflow: WINDOWS_WORKFLOW, repo, revision, version });
}

export function clearWindowsBuild(releaseDir) {
  for (const dir of ["nsis", "msi", "portable", "msix"]) rmSync(join(releaseDir, "bundle", dir), { recursive: true, force: true });
  rmSync(join(releaseDir, "fuyu.exe"), { force: true });
}

export function checkWindowsBuild(releaseDir, version, { clock = releaseClock, sign = signUpdate } = {}) {
  const files = windowsFiles(releaseDir, version);
  for (const path of [files.installer, files.msi, files.exe, files.portable]) {
    if (!path || !existsSync(path)) return `the Windows build has no ${path ?? "MSI installer"}`;
  }
  if (!isPrerelease(version) && (!files.msix || !existsSync(files.msix))) {
    return "the Windows build has no MSIX package";
  }
  for (const path of [files.installer, files.msi]) {
    if (!sign(path, version) || !existsSync(`${path}.sig`)) return `could not sign ${path} with the updater key`;
  }
  clock.done("Windows signing", "The Windows installers are signed for the updater.");
  return null;
}

export function finishWindowsBuild(run, { repo, version, revision, since, runId, releaseDir, clock = releaseClock, onBuilt = null }) {
  clearWindowsBuild(releaseDir);
  const problem = downloadCiBuild(run, { workflow: WINDOWS_WORKFLOW, label: "Windows", repo, artifact: windowsArtifact(version), since, runId, revision, version, dir: releaseDir, clock, onBuilt });
  if (problem) return problem;
  return checkWindowsBuild(releaseDir, version, { clock });
}

async function writeConfig(version) {
  const config = JSON.parse(readFileSync("src/desktop/tauri/tauri.conf.json", "utf8"));
  writeFileSync("src/desktop/tauri/tauri.release.conf.json", `${JSON.stringify(windowsOverlay(config, version), null, 2)}\n`);
  await prepareReleaseResources();
  buildCli({ platform: "win32" });
}

export const REMOTE_BUILD = { command: "pnpm", args: ["tauri", "build", "--ci", "--config", "src/desktop/tauri/tauri.release.conf.json", "--bundles", "nsis,msi"] };
export const REMOTE_MANIFEST_CHECK = { command: "powershell", args: ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/ci/windows-release-smoke.ps1", "-Exe", "out/fuyu.exe", "-ManifestOnly"] };

async function buildForRemote(version, dest, spawn = spawnSync) {
  if (!dest) throw new Error("usage: node scripts/release/windows-build.mjs remote <version> <dest>");
  const env = { ...process.env };
  delete env.CARGO_TARGET_DIR;
  rmSync("out", { recursive: true, force: true });
  await writeConfig(version);
  const step = ({ command, args }) => {
    const result = spawn(command, args, { stdio: "inherit", env, shell: process.platform === "win32" });
    if (result.status !== 0) throw new Error(`${command} ${args.join(" ")} failed (exit ${result.status ?? result.error?.message})`);
  };
  step(REMOTE_BUILD);
  await collect(version);
  step(REMOTE_MANIFEST_CHECK);
  rmSync(dest, { recursive: true, force: true });
  cpSync("out", dest, { recursive: true });
  console.log(`windows build for ${version} is in ${dest}`);
}

async function collect(version) {
  const built = windowsFiles("src/desktop/tauri/target/release", version);
  const problems = checkExe(built.exe);
  if (problems.length) throw new Error(`${built.exe}: ${problems.join("; ")}`);
  writeWindowsPortable("src/desktop/tauri/target/release", version);
  const out = "out";
  for (const [path, dest] of [
    [built.installer, join(out, "bundle", "nsis")],
    [built.msi, join(out, "bundle", "msi")],
    [built.portable, join(out, "bundle", "portable")],
    [built.exe, out],
  ]) {
    if (!path || !existsSync(path)) throw new Error(`the build has no ${path ?? "MSI installer"}`);
    mkdirSync(dest, { recursive: true });
    copyFileSync(path, join(dest, path.split(/[\\/]/).pop()));
  }
  if (!isPrerelease(version)) {
    const msix = await packMsix({ exe: built.exe, out: join(out, "bundle", "msix"), cwd: process.cwd() });
    console.log(`msix: ${msix.packagePath}`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, version] = process.argv.slice(2);
  try {
    if (command === "config") {
      await writeConfig(version);
    } else if (command === "collect") {
      await collect(version);
    } else if (command === "remote") {
      await buildForRemote(version, process.argv[4]);
    } else {
      throw new Error("usage: node scripts/release/windows-build.mjs config|collect <version>, or remote <version> <dest>");
    }
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
