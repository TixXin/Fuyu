import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

export function localPlaces({ root, targets, source }, env = process.env, home = homedir()) {
  return [
    [home, "/home"],
    [env.CARGO_HOME || join(home, ".cargo"), "/cargo"],
    [env.RUSTUP_HOME || join(home, ".rustup"), "/rustup"],
    [root, "/fuyu"],
    [targets, "/target"],
    [source, "/source"],
  ].map(([from, to]) => [resolve(from), to]);
}

export function remapFlags(places) {
  return places.map(([from, to]) => `--remap-path-prefix=${from}=${to}`);
}

export function cFlags(places, platform = process.platform) {
  const plain = places.filter(([from]) => !/\s/.test(from));
  if (platform === "win32") return plain.map(([from]) => `/d1trimfile:${from}\\`).join(" ");
  return plain.map(([from, to]) => `-ffile-prefix-map=${from}=${to}`).join(" ");
}

function spellings(path) {
  return [...new Set([path, path.replaceAll("\\", "/"), path.replaceAll("/", "\\")])];
}

function folded(bytes) {
  return bytes.toString("latin1").toLowerCase();
}

export function leaksIn(data, places) {
  const held = folded(data);
  return places
    .map(([from]) => from)
    .filter((from) => from.length > 3)
    .filter((from) =>
      spellings(from).some((spelling) => ["utf8", "utf16le"].some((encoding) => held.includes(folded(Buffer.from(spelling, encoding))))),
    );
}

export function refuseLocalPaths(files, places) {
  const found = files.flatMap((file) => leaksIn(readFileSync(file), places).map((path) => `${file} holds ${path}`));
  if (found.length > 0) throw new Error(`the package would carry paths of this machine:\n${found.join("\n")}`);
}
