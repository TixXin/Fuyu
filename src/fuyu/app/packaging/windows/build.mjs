import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createZip } from "../../../../../packages/plugin-manifest/src/zip.mjs";
import { askAboutDataFormat } from "../format.mjs";
import { refuseOlder } from "../newer.mjs";
import { copy, filesUnder, packaging, root } from "../package.mjs";
import { hooks, IDENTITIES, portableMarker, stubManifest, tauriConfig } from "./identity.mjs";

const { identity, targets, out, stage, source, run, cargo, takeCommit, buildPlugins, workspaceVersion, stampOf, keepTwo, refuseLeaks } =
  packaging(IDENTITIES);
const payload = join(stage, "payload");
const compiling = { flags: ["-Ctarget-feature=+crt-static", "-Clink-arg=/PDBALTPATH:%_PDB%"] };

const commit = takeCommit();
if (identity.replacesOld) {
  askAboutDataFormat();
  await refuseOlder(workspaceVersion());
}

const app = join(cargo("src/fuyu/app/Cargo.toml", "app-fuyu", join(targets, "app"), compiling), "fuyu.exe");
const cli = join(cargo("src/fuyu/Cargo.toml", "fuyu-command", join(targets, "sdk"), compiling), "fuyu.exe");

rmSync(stage, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

buildPlugins(cli, join(payload, "bundled"));
copy(cli, join(payload, "bin", "fuyu.exe"));

const version = workspaceVersion();
writeFileSync(join(payload, "files.txt"), `${filesUnder(payload).join("\n")}\n`);
const shipped = filesUnder(payload);
refuseLeaks([app, cli, ...shipped.map((file) => join(payload, file))]);
const resources = Object.fromEntries(shipped.map((file) => [`payload/${file}`, file]));
const built = join(stage, "target");
copy(app, join(built, "release", `${identity.binary}.exe`));
copy(join(source, "src/fuyu/app/packaging/windows/installer.nsi"), join(stage, "installer.nsi"));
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
const folder = identity.productName;
const stamp = stampOf(version, commit);
const installer = join(out, `${stamp}_x64-setup.exe`);
copy(join(bundles, installers[0]), installer);

const entries = [
  { path: `${folder}/${identity.binary}.exe`, data: readFileSync(app) },
  ...shipped.map((file) => ({ path: `${folder}/${file}`, data: readFileSync(join(payload, file)) })),
  { path: `${folder}/fuyu-portable.txt`, data: Buffer.from(portableMarker(identity), "utf8") },
];
const portable = join(out, `${stamp}_x64-portable.zip`);
writeFileSync(portable, createZip(entries));
for (const suffix of ["_x64-setup.exe", "_x64-portable.zip"]) keepTwo(suffix);

for (const file of [app, cli, installer, portable]) console.log(`${(statSync(file).size / 1048576).toFixed(2)} MB  ${file}`);
