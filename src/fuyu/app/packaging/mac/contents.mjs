import { closeSync, lstatSync, openSync, readdirSync, readFileSync, readSync } from "node:fs";
import { join, relative } from "node:path";
import { IDENTITIES, LANGUAGES, places } from "./identity.mjs";

const MACHINE_CODE = new Set(["cffaedfe", "cafebabe", "cafebabf"]);
const ADAPTER = "MediaRemoteAdapter";
const LONGEST_FIRST = Object.values(IDENTITIES).sort((a, b) => b.identifier.length - a.identifier.length);

export function programProblem(identity, program) {
  const held = readFileSync(program);
  const made = LONGEST_FIRST.find(({ identifier }) => held.includes(identifier));
  if (!made) return `${program} is not Fuyu: there is no identifier in it`;
  return made.identifier === identity.identifier ? null : `${program} is made for ${made.identifier}, not for ${identity.identifier}`;
}

export function expected(identity, plugins) {
  const at = places(identity);
  const adapter = ["Versions/A/Resources/Info.plist", "Versions/A/Resources/mediaremote-adapter.pl", "Versions/A/Resources/LICENSE", `Versions/A/${ADAPTER}`, "Versions/Current", ADAPTER, "Resources"];
  return {
    programs: [at.program, at.command],
    needed: [
      at.program,
      at.command,
      at.icon,
      at.description,
      at.kind,
      ...LANGUAGES.map((language) => at.texts[language]),
      ...plugins.flatMap((name) => ["plugin.toml", "plugin.wasm"].map((file) => `${at.plugins}/${name}/${file}`)),
      ...adapter.map((file) => `${at.adapter}/${file}`),
    ],
    roomy: [...plugins.map((name) => `${at.plugins}/${name}/`), `${at.adapter}/Versions/A/_CodeSignature/`],
  };
}

function isMachineCode(path) {
  const file = openSync(path, "r");
  try {
    const start = Buffer.alloc(4);
    return readSync(file, start, 0, 4, 0) === 4 && MACHINE_CODE.has(start.toString("hex"));
  } finally {
    closeSync(file);
  }
}

function entriesUnder(folder) {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? entriesUnder(join(folder, entry.name)) : [entry]));
}

export function found(app) {
  return entriesUnder(app)
    .map((entry) => {
      const path = join(entry.parentPath, entry.name);
      const plain = entry.isFile();
      return { path: relative(app, path), code: plain && isMachineCode(path), runs: plain && (lstatSync(path).mode & 0o111) === 0o111 };
    })
    .sort((a, b) => (a.path < b.path ? -1 : 1));
}

export function contentProblems(identity, plugins, files) {
  const { programs, needed, roomy } = expected(identity, plugins);
  const there = new Set(files.map((file) => file.path));
  const missing = needed.filter((path) => !there.has(path)).map((path) => `${path} is missing`);
  const odd = files.flatMap(({ path, code, runs }) => {
    if (programs.includes(path)) return code && runs ? [] : [`${path} is not a program that can be started`];
    if (path.startsWith("Contents/MacOS/")) return [`${path} does not belong among the programs`];
    if (!needed.includes(path) && !roomy.some((folder) => path.startsWith(folder))) return [`${path} is not in the list of what goes in`];
    return code && !path.startsWith(places(identity).adapter) ? [`${path} is machine code outside the places for it`] : [];
  });
  return [...missing, ...odd];
}
