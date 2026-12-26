import { chmodSync, cpSync, existsSync, lstatSync, mkdirSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { buildAdapter } from "../../../../../scripts/macos/mediaremote-adapter.mjs";
import { askAboutDataFormat } from "../format.mjs";
import { refuseOlder } from "../newer.mjs";
import { copy, filesUnder, packaging } from "../package.mjs";
import { contentProblems, found, programProblem } from "./contents.mjs";
import { FINISHING, finishProblem, finishSteps } from "./finish.mjs";
import { entitlements, IDENTITIES, infoPlist, LANGUAGES, MINIMUM_SYSTEM, places, texts, toPlist, toStrings } from "./identity.mjs";

const given = { app: { type: "string" }, cli: { type: "string" }, bundled: { type: "string" }, adapter: { type: "string" } };
const { values, identity, targets, out, stage, source, cleaned, run, cargo, takeCommit, bundledPlugins, buildPlugins, workspaceVersion, stampOf, keepTwo, refuseLeaks } = packaging(IDENTITIES, { ...given, ...FINISHING });

if (process.platform !== "darwin" || process.arch !== "arm64") throw new Error("the Mac app is packed on a Mac with Apple silicon");
const refused = finishProblem(values);
if (refused) throw new Error(refused);

function settled(path) {
  return existsSync(path) ? realpathSync.native(path) : join(settled(dirname(path)), basename(path));
}

function refuseCleaned(name, path) {
  const folder = cleaned.find((folder) => relative(settled(folder), settled(path)).split("/")[0] !== "..");
  if (folder) throw new Error(`--${name}: ${path} is in ${folder}, which is cleaned up on every run`);
}

for (const name of Object.keys(given)) {
  if (values[name] === undefined) continue;
  values[name] = resolve(values[name]);
  if (!existsSync(values[name])) throw new Error(`--${name}: there is no ${values[name]}`);
  refuseCleaned(name, values[name]);
}
refuseCleaned("out", out);

function copyTree(from, to) {
  cpSync(from, to, { recursive: true, verbatimSymlinks: true });
}

function ofThisIdentity(path) {
  const mistaken = programProblem(identity, path);
  if (mistaken) throw new Error(mistaken);
  return path;
}

function sizeOf(path) {
  const about = lstatSync(path);
  return about.isDirectory() ? readdirSync(path).reduce((sum, name) => sum + sizeOf(join(path, name)), 0) : about.size;
}

const commit = takeCommit();
if (identity.replacesOld) {
  askAboutDataFormat();
  await refuseOlder(workspaceVersion());
}
const compiling = { env: { MACOSX_DEPLOYMENT_TARGET: MINIMUM_SYSTEM } };
const program = ofThisIdentity(values.app ?? join(cargo("src/fuyu/app/Cargo.toml", "app-fuyu", join(targets, "app"), compiling), "fuyu"));
const cli = ofThisIdentity(values.cli ?? join(cargo("src/fuyu/Cargo.toml", "fuyu-command", join(targets, "sdk"), compiling), "fuyu"));
const adapter = values.adapter ?? join(await buildAdapter(), "MediaRemoteAdapter.framework");

const emptyStage = () => rmSync(stage, { recursive: true, force: true });
process.on("exit", emptyStage);
emptyStage();
mkdirSync(out, { recursive: true });

const version = workspaceVersion();
const name = `${identity.productName}.app`;
const app = join(stage, name);
const at = places(identity);
const inApp = (path) => join(app, path);

if (values.bundled) copyTree(values.bundled, inApp(at.plugins));
else buildPlugins(cli, inApp(at.plugins));
for (const [from, to] of [[program, at.program], [cli, at.command]]) {
  copy(from, inApp(to));
  chmodSync(inApp(to), 0o755);
}
copyTree(adapter, inApp(at.adapter));
copy(join(source, "src/fuyu/app/fuyu/icons/icon.icns"), inApp(at.icon));
writeFileSync(inApp(at.description), toPlist(infoPlist(identity, version)));
writeFileSync(inApp(at.kind), "APPL????");
for (const language of LANGUAGES) {
  mkdirSync(resolve(inApp(at.texts[language]), ".."), { recursive: true });
  writeFileSync(inApp(at.texts[language]), toStrings(texts(identity)[language]));
}
const allowed = join(stage, "Entitlements.plist");
writeFileSync(allowed, toPlist(entitlements()));

run("plutil", ["-lint", inApp(at.description), allowed, ...LANGUAGES.map((language) => inApp(at.texts[language]))]);
const problems = contentProblems(identity, bundledPlugins(), found(app));
if (problems.length > 0) throw new Error(`the app is not as it should be:\n${problems.join("\n")}`);
refuseLeaks(filesUnder(app).map((file) => join(app, file)));

const kind = Object.keys(given).some((name) => values[name]) ? "_aarch64-handmade" : "_aarch64";
const stamp = `${stampOf(version, commit)}${kind}`;
const image = join(stage, `${stamp}.dmg`);
for (const { command, args, said } of finishSteps({ identity, app, entitlements: allowed, work: stage, image }, values)) {
  run(command, args, { said });
}

const folder = join(out, stamp);
rmSync(folder, { recursive: true, force: true });
copyTree(app, join(folder, name));
if (values.dmg) copy(image, `${folder}.dmg`);
for (const suffix of [kind, `${kind}.dmg`]) keepTwo(suffix);

for (const made of [program, cli, join(folder, name), ...(values.dmg ? [`${folder}.dmg`] : [])]) console.log(`${(sizeOf(made) / 1048576).toFixed(2)} MB  ${made}`);
