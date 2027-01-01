import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { notaryProblem, notarizedProblem } from "../../../../../scripts/release/mac-notarize.mjs";
import { MINIMUM_SYSTEM } from "../mac/identity.mjs";
import { copy, packaging } from "../package.mjs";
import { archiveOf, folderOf, LICENSES, pack, pinOf, programIn, versionIn } from "./archive.mjs";
import { licensesOf } from "./licenses.mjs";

const PAGE = { productName: "fuyu-page", identifier: "com.tixxin.fuyu-next.page", released: true };
const MANIFEST = "src/fuyu/page/Cargo.toml";
const UNNAMED = "-";

const { values, identity, targets, out, stage, source, run, cargo, takeCommit, refuseLeaks } = packaging(
  { dev: PAGE },
  { sign: { type: "string", default: UNNAMED }, notarize: { type: "boolean", default: false } },
);
const windows = process.platform === "win32";
const target = windows ? "win-x64" : "darwin-arm64";
if (!windows && !(process.platform === "darwin" && process.arch === "arm64")) throw new Error("the page program is packed on Windows or on a Mac with Apple silicon");
if (values.notarize) {
  const problem = values.sign === UNNAMED ? "--notarize needs --sign: Apple only notarizes what is signed with a Developer ID" : notaryProblem(process.env);
  if (problem) throw new Error(problem);
}

takeCommit();
const version = versionIn(readFileSync(join(source, MANIFEST), "utf8"));
const compiling = windows
  ? { flags: ["-Ctarget-feature=+crt-static", "-Clink-arg=/PDBALTPATH:%_PDB%"] }
  : { env: { MACOSX_DEPLOYMENT_TARGET: MINIMUM_SYSTEM } };
const made = join(cargo(MANIFEST, "fuyu-page", join(targets, "page"), compiling), windows ? "fuyu-page.exe" : "fuyu-page");
refuseLeaks([made]);

const emptyStage = () => rmSync(stage, { recursive: true, force: true });
process.on("exit", emptyStage);
emptyStage();
mkdirSync(out, { recursive: true });
const folder = join(stage, folderOf(version, target));
const program = join(folder, programIn(target));
copy(made, program);
writeFileSync(join(folder, LICENSES), licensesOf(MANIFEST, windows ? "x86_64-pc-windows-msvc" : "aarch64-apple-darwin", source));

if (!windows) {
  chmodSync(program, 0o755);
  const stamped = values.sign === UNNAMED ? [] : ["--timestamp"];
  run("codesign", ["--force", "--sign", values.sign, ...stamped, "--options", "runtime", "--identifier", identity.identifier, program]);
  run("codesign", ["--verify", "--strict", program]);
}
if (values.notarize) {
  const sent = join(stage, "notarize.zip");
  run("ditto", ["-c", "-k", program, sent]);
  const asked = (command, args) => spawnSync(command, args, { encoding: "utf8" });
  const problem = notarizedProblem(asked, sent, process.env);
  if (problem) throw new Error(problem);
}

const archive = join(out, archiveOf(version, target));
rmSync(archive, { force: true });
pack(folder, target, archive);
console.log(JSON.stringify(pinOf(archive, version, target)));
console.log(`${(readFileSync(archive).length / 1048576).toFixed(2)} MB  ${archive}`);
