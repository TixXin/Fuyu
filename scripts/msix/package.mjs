import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { mainCheckout, targetDir } from "../build/build-dirs.mjs";
import { buildCli, WINDOWS_SHIPPED, WINDOWS_STAGED, withCli } from "../fuyu-cli/bundle.mjs";
import { prepareReleaseResources, releaseResources, verifyShippedResources } from "../plugins-v3/release-resources.mjs";
import { fillManifest, packageFileName, resolveIdentity, sdkVersionsNewestFirst, storeVersion } from "./manifest.mjs";

const ASSETS = ["Square44x44Logo.png", "Square150x150Logo.png", "StoreLogo.png"];
const LANGUAGES = ["zh-CN", "en-US"];

export function msixResources() {
  return withCli({ resources: releaseResources() }, "win32").resources;
}

function sdkTool(name) {
  const root = path.join(process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)", "Windows Kits", "10", "bin");
  if (!existsSync(root)) throw new Error(`Windows SDK not found under ${root}. Install the Windows 10/11 SDK (MakeAppx, MakePri, SignTool).`);
  for (const version of sdkVersionsNewestFirst(readdirSync(root))) {
    const tool = path.join(root, version, "x64", name);
    if (existsSync(tool)) return tool;
  }
  throw new Error(`${name} not found in any Windows SDK under ${root}.`);
}

function runTool(tool, args) {
  const result = spawnSync(tool, args, { stdio: "inherit" });
  if (result.error) throw new Error(`${path.basename(tool)} could not start: ${result.error.message}`);
  if (result.status !== 0) throw new Error(`${path.basename(tool)} exited with ${result.status}.`);
}

export function stageMsixFiles({ exe, msixDir, iconsDir, tauriDir, stage, identity, version, resources = msixResources() }) {
  if (!existsSync(exe)) throw new Error(`${exe} does not exist. Run pnpm build:exe first.`);
  rmSync(stage, { recursive: true, force: true });
  mkdirSync(path.join(stage, "Assets"), { recursive: true });
  copyFileSync(exe, path.join(stage, "fuyu.exe"));
  for (const asset of ASSETS) copyFileSync(path.join(iconsDir, asset), path.join(stage, "Assets", asset));
  for (const language of LANGUAGES) cpSync(path.join(msixDir, "Strings", language), path.join(stage, "Strings", language), { recursive: true });
  for (const [source, dest] of Object.entries(resources)) {
    const from = path.join(tauriDir, source);
    if (!existsSync(from)) throw new Error(`Missing MSIX bundled resource: ${from}`);
    const to = path.join(stage, dest);
    if (statSync(from).isDirectory()) {
      cpSync(from, to, { recursive: true });
    } else {
      mkdirSync(path.dirname(to), { recursive: true });
      copyFileSync(from, to);
    }
  }
  verifyShippedResources(stage);
  const cliPath = path.join(stage, WINDOWS_SHIPPED);
  if (!existsSync(cliPath)) throw new Error(`Missing MSIX bundled CLI: ${cliPath}`);
  const template = readFileSync(path.join(msixDir, "AppxManifest.xml.in"), "utf8");
  writeFileSync(path.join(stage, "AppxManifest.xml"), fillManifest(template, identity, version));
}

export async function packMsix({
  exe,
  out,
  cwd = process.cwd(),
  testIdentity = false,
  allowPrerelease = false,
  testCert = "",
  prepare = true,
} = {}) {
  if (process.platform !== "win32") throw new Error("MSIX packages are built on Windows.");
  const main = mainCheckout(cwd);
  const tauriDir = path.join(cwd, "src", "desktop", "tauri");
  const msixDir = path.join(tauriDir, "msix");
  const iconsDir = path.join(tauriDir, "icons");
  const resolvedExe = path.resolve(exe ?? path.join(targetDir(main, "release"), "fuyu.exe"));
  if (!existsSync(resolvedExe)) throw new Error(`${resolvedExe} does not exist. Run pnpm build:exe first.`);

  const config = JSON.parse(readFileSync(path.join(tauriDir, "tauri.conf.json"), "utf8"));
  const version = storeVersion(config.version, { allowPrerelease });
  const identity = resolveIdentity(JSON.parse(readFileSync(path.join(msixDir, "store-identity.json"), "utf8")), { testIdentity });

  if (prepare) {
    const missingRelease = Object.keys(releaseResources()).some((source) => !existsSync(path.join(tauriDir, source)));
    if (missingRelease) await prepareReleaseResources();
    if (!existsSync(path.join(tauriDir, WINDOWS_STAGED))) buildCli({ root: cwd, platform: "win32" });
  }

  const resolvedOut = path.resolve(out ?? targetDir(main, "msix"));
  const work = path.join(resolvedOut, "work");
  const stage = path.join(work, "stage");
  const packagePath = path.join(resolvedOut, packageFileName(identity, version));
  rmSync(work, { recursive: true, force: true });
  try {
    stageMsixFiles({ exe: resolvedExe, msixDir, iconsDir, tauriDir, stage, identity, version });

    const makepri = sdkTool("makepri.exe");
    const priConfig = path.join(work, "priconfig.xml");
    runTool(makepri, ["createconfig", "/cf", priConfig, "/dq", LANGUAGES.join("_"), "/pv", "10.0.0", "/o"]);
    runTool(makepri, ["new", "/pr", stage, "/cf", priConfig, "/mn", path.join(stage, "AppxManifest.xml"), "/of", path.join(stage, "resources.pri"), "/o"]);

    const makeappx = sdkTool("makeappx.exe");
    runTool(makeappx, ["pack", "/d", stage, "/p", packagePath, "/o"]);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }

  if (testCert) {
    const signtool = sdkTool("signtool.exe");
    runTool(signtool, ["sign", "/fd", "SHA256", "/sha1", testCert, "/s", "My", packagePath]);
  }

  const sha256 = createHash("sha256").update(readFileSync(packagePath)).digest("hex");
  const checksumPath = `${packagePath}.sha256`;
  writeFileSync(checksumPath, `${sha256}  ${path.basename(packagePath)}\n`);
  return { packagePath, checksumPath, version, identity, sha256 };
}

async function main() {
  const { values } = parseArgs({
    options: {
      exe: { type: "string" },
      out: { type: "string" },
      "test-identity": { type: "boolean", default: false },
      "allow-prerelease": { type: "boolean", default: false },
      "test-cert": { type: "string" },
      help: { type: "boolean", default: false },
    },
  });

  if (values.help) {
    console.log(`pnpm msix [--exe <fuyu.exe>] [--out <dir>] [--test-identity] [--allow-prerelease] [--test-cert <thumbprint>]

Packs the release fuyu.exe, v3 plugin resources and CLI into an unsigned MSIX for Microsoft Store submission.
  --exe               defaults to src/desktop/tauri/target/release/fuyu.exe (build it first with pnpm build:exe)
  --out               defaults to src/desktop/tauri/target/msix
  --test-identity     use a local test identity instead of src/desktop/tauri/msix/store-identity.json
  --allow-prerelease  allow a beta version (local tests only, the Store takes stable versions)
  --test-cert         sign a copy with this certificate thumbprint from CurrentUser\\My for a local install`);
    process.exit(0);
  }

  const result = await packMsix({
    exe: values.exe,
    out: values.out,
    testIdentity: values["test-identity"],
    allowPrerelease: values["allow-prerelease"],
    testCert: values["test-cert"] ?? "",
  });
  console.log(`msix: ${result.packagePath}`);
  console.log(`msix: version ${result.version}, identity ${result.identity.name} (${result.identity.publisher})${values["test-cert"] ? ", signed for a local test" : ", unsigned for Store submission"}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(`msix: ${error.message}`);
    process.exit(1);
  });
}
