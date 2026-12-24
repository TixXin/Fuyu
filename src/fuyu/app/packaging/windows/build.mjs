import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { createZip } from "../../../../../packages/plugin-manifest/src/zip.mjs";
import { hooks, IDENTITIES, portableMarker, stubManifest, tauriConfig } from "./identity.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const packaging = dirname(here);
const root = resolve(packaging, "..", "..", "..", "..");

const { values } = parseArgs({
  options: {
    "target-dir": { type: "string", default: join(root, "src/fuyu/app/target/package") },
    out: { type: "string" },
    identity: { type: "string", default: "dev" },
    source: { type: "string", default: root },
  },
});

const identity = IDENTITIES[values.identity];
if (!identity) throw new Error(`unknown identity ${values.identity}; use ${Object.keys(IDENTITIES).join(" or ")}`);
const targets = resolve(values["target-dir"]);
const out = resolve(values.out ?? join(targets, "dist"));
const stage = join(targets, "stage");
const payload = join(stage, "payload");
const source = resolve(values.source);

function run(command, args, options = {}) {
  console.log(`> ${command} ${args.join(" ")}`);
  const result = spawnSync(command, args, { stdio: "inherit", cwd: source, ...options });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} failed with ${result.status}`);
}

function cargo(manifest, name, dir) {
  run("cargo", [
    "build",
    "--release",
    "--manifest-path",
    manifest,
    "-p",
    name,
    "--target-dir",
    dir,
    "--config",
    'profile.release.lto="thin"',
    "--config",
    "profile.release.strip=true",
    "--config",
    'target.x86_64-pc-windows-msvc.rustflags=["-C","target-feature=+crt-static"]',
  ]);
  return join(dir, "release", "fuyu.exe");
}

function copy(from, to) {
  mkdirSync(dirname(to), { recursive: true });
  copyFileSync(from, to);
}

function filesUnder(dir) {
  return readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dir, join(entry.parentPath, entry.name)).split(sep).join("/"))
    .sort();
}

function workspaceVersion() {
  const text = readFileSync(join(source, "src/fuyu/app/Cargo.toml"), "utf8");
  const found = /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(text);
  if (!found) throw new Error("no version in src/fuyu/app/Cargo.toml");
  return found[1];
}

const app = cargo("src/fuyu/app/Cargo.toml", "app-fuyu", join(targets, "app"));
const cli = cargo("src/fuyu/Cargo.toml", "fuyu-command", join(targets, "sdk"));

rmSync(stage, { recursive: true, force: true });
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const { plugins } = JSON.parse(readFileSync(join(packaging, "bundled.json"), "utf8"));
for (const name of plugins) {
  const from = join("src/fuyu/plugins", name);
  run(cli, ["plugin", "build", from, "--out", join(payload, "bundled", name), "--target-dir", join(targets, "wasm")]);
}
copy(cli, join(payload, "bin", "fuyu.exe"));

const version = workspaceVersion();
const shipped = filesUnder(payload);
const resources = Object.fromEntries(shipped.map((file) => [`payload/${file}`, file]));
const built = join(stage, "target");
copy(app, join(built, "release", `${identity.binary}.exe`));
copy(join(here, "installer.nsi"), join(stage, "installer.nsi"));
copy(join(source, "src/fuyu/app/fuyu/icons/icon.ico"), join(stage, "icon.ico"));
writeFileSync(join(stage, "hooks.nsh"), hooks(identity));
writeFileSync(join(stage, "Cargo.toml"), stubManifest(identity, version));
mkdirSync(join(stage, "src"), { recursive: true });
writeFileSync(join(stage, "src", "main.rs"), "fn main() {}\n");
writeFileSync(join(stage, "tauri.conf.json"), JSON.stringify(tauriConfig(identity, version, resources), null, 2));

const tauri = join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
run(process.execPath, [tauri, "bundle", "--bundles", "nsis", "--ci"], {
  cwd: stage,
  env: { ...process.env, CARGO_TARGET_DIR: built },
});

const bundles = join(built, "release", "bundle", "nsis");
const installers = readdirSync(bundles).filter((name) => name.endsWith("-setup.exe"));
if (installers.length !== 1) throw new Error(`expected one installer in ${bundles}, found ${installers.length}`);
const installer = join(out, installers[0]);
copy(join(bundles, installers[0]), installer);

const folder = identity.productName;
const entries = [
  { path: `${folder}/${identity.binary}.exe`, data: readFileSync(app) },
  ...shipped.map((file) => ({ path: `${folder}/${file}`, data: readFileSync(join(payload, file)) })),
  { path: `${folder}/fuyu-portable.txt`, data: Buffer.from(portableMarker(identity), "utf8") },
];
const portable = join(out, `${folder.replaceAll(" ", "-")}_${version}_x64-portable.zip`);
writeFileSync(portable, createZip(entries));

for (const file of [app, cli, installer, portable]) console.log(`${(statSync(file).size / 1048576).toFixed(2)} MB  ${file}`);
