import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const LIST = "src/fuyu/app/migrate/src/legacy/tests/inventory.rs";
const OLD_RUST = ["src/desktop/tauri/src", "src/desktop/tauri/crates"];
const OLD_PLUGINS = "plugins/v3/official";
const OLD_FEATURES = "src/desktop/ui/features";
const SKIPPED = ["target", "tests", "node_modules"];
const PREFIX = '"com.tixxin.fuyu.';

export function listed(text, name) {
  const found = new RegExp(`const ${name}\\b[^=]*=\\s*\\[([^\\]]*)\\]`).exec(text);
  if (!found) throw new Error(`${LIST}: no list called ${name}`);
  return [...found[1].matchAll(/"([^"]*)"/g)].map((one) => one[1]);
}

export function services(text) {
  return text.split("\n").flatMap((line) => {
    if (!line.includes("Entry::new(") && !(line.includes("const ") && line.includes("SERVICE"))) return [];
    const at = line.indexOf(PREFIX);
    if (at < 0) return [];
    const name = line.slice(at + PREFIX.length).split('"')[0];
    return name.endsWith(".") ? [] : [name];
  });
}

export function differences(what, found, written) {
  const [old, list] = [new Set(found), new Set(written)];
  return [
    ...[...old].filter((name) => !list.has(name)).map((name) => `${what} ${name} is in the old code and not in ${LIST}`),
    ...[...list].filter((name) => !old.has(name)).map((name) => `${what} ${name} is in ${LIST} and not in the old code`),
  ];
}

const inside = (dir) => (existsSync(dir) ? readdirSync(dir, { withFileTypes: true }) : []);

function filesUnder(dir, ending) {
  return inside(dir).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return SKIPPED.includes(entry.name) ? [] : filesUnder(path, ending);
    return entry.name.endsWith(ending) && !entry.name.includes("test") ? [path] : [];
  });
}

const keepsSecrets = (file) => existsSync(file) && /secrets\/v1|secretsV1/.test(readFileSync(file, "utf8"));

export const compared = (names, written) => names.filter((name) => !name.startsWith("@") || written.includes(name));

function pluginsWithSecrets(root) {
  const official = inside(join(root, OLD_PLUGINS))
    .map((entry) => join(root, OLD_PLUGINS, entry.name, "package.json"))
    .filter(keepsSecrets)
    .map((manifest) => JSON.parse(readFileSync(manifest, "utf8")).name);
  const builtIn = inside(join(root, OLD_FEATURES))
    .filter((entry) => filesUnder(join(root, OLD_FEATURES, entry.name, "host"), ".mjs").some(keepsSecrets))
    .map((entry) => entry.name);
  return [...official, ...builtIn];
}

export function checkOldSecrets(root) {
  const folders = [...OLD_RUST, OLD_PLUGINS, OLD_FEATURES];
  if (!folders.every((folder) => existsSync(join(root, folder)))) return null;
  const list = readFileSync(join(root, LIST), "utf8");
  const found = OLD_RUST.flatMap((folder) => filesUnder(join(root, folder), ".rs")).flatMap((file) => services(readFileSync(file, "utf8")));
  const written = listed(list, "OLD_PLUGINS_WITH_SECRETS");
  return [
    ...differences("secret store", found, listed(list, "OLD_SERVICES")),
    ...differences("secrets of the old plugin", compared(pluginsWithSecrets(root), written), written),
  ];
}

function main() {
  const problems = checkOldSecrets(join(dirname(fileURLToPath(import.meta.url)), "..", ".."));
  if (problems === null) return console.log("[check:old-secrets] the old app is not here, nothing to compare.");
  for (const problem of problems) console.error(problem);
  if (problems.length) process.exitCode = 1;
  else console.log("[check:old-secrets] the list of old secret stores matches the old code.");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
