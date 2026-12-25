import { readFileSync } from "node:fs";
import { join, posix } from "node:path";
import { APP_DIR, NEXT_DIR, RUST_WORKSPACES, workspaceMembers } from "./rust-roots.mjs";
import { parseToml } from "./toml.mjs";

const DEPENDENCY_TABLES = ["dependencies", "dev-dependencies", "build-dependencies"];
export const CLI_DIR = `${NEXT_DIR}/sdk/cli`;
export const COMPARED = { [`${APP_DIR}/fuyu/src/places.rs`]: CLI_DIR, [`${APP_DIR}/kernel/src/home.rs`]: CLI_DIR };

export function readManifest(root, file) {
  let text;
  try {
    text = readFileSync(join(root, file), "utf8");
  } catch {
    return null;
  }
  try {
    return parseToml(text);
  } catch (error) {
    throw new Error(`${file}：${error.message}`);
  }
}

const asTable = (spec) => (typeof spec === "string" ? { version: spec } : (spec ?? {}));

function dependenciesOf(manifest, dir, shared, rootDir) {
  const tables = [manifest, ...Object.values(manifest.target ?? {})];
  return tables.flatMap((table) =>
    DEPENDENCY_TABLES.flatMap((kind) =>
      Object.entries(table[kind] ?? {}).map(([key, written]) => {
        const own = asTable(written);
        const spec = own.workspace ? asTable(shared[key]) : own;
        const from = own.workspace ? rootDir : dir;
        return { key, kind, name: spec.package ?? key, path: spec.path ? posix.join(from, spec.path) : null, version: spec.version ?? null };
      }),
    ),
  );
}

export function readPackages(root, workspace) {
  const top = readManifest(root, workspace.manifest);
  if (!top) return [];
  const shared = top.workspace?.dependencies ?? {};
  const members = [...(top.package ? [""] : []), ...workspaceMembers(root, workspace.dir)];
  return members.flatMap((member) => {
    const dir = member ? posix.join(workspace.dir, member) : workspace.dir;
    const manifest = readManifest(root, `${dir}/Cargo.toml`);
    if (!manifest?.package) return [];
    return [{
      workspace: workspace.name,
      dir,
      name: manifest.package.name,
      lib: manifest.lib?.name ?? null,
      manifest,
      inherited: top.workspace?.package ?? {},
      deps: dependenciesOf(manifest, dir, shared, workspace.dir),
    }];
  });
}

export function packageField(found, field) {
  const own = found.manifest.package[field];
  return own?.workspace === true ? found.inherited[field] : own;
}

export const nextPackages = (root) => RUST_WORKSPACES.filter((workspace) => workspace.name !== "desktop").flatMap((workspace) => readPackages(root, workspace));

const ownerOf = (packages, file) => packages.filter((found) => file.startsWith(`${found.dir}/`)).sort((a, b) => b.dir.length - a.dir.length)[0];

export function affectedPackages(files, packages) {
  const hit = new Set();
  const whole = (name) => {
    for (const found of packages) if (!name || found.workspace === name) hit.add(found.dir);
  };
  for (const file of files.map((entry) => entry.replaceAll("\\", "/"))) {
    if (file.endsWith(".md")) continue;
    if (file === "rust-toolchain.toml" || file.startsWith(".cargo/")) whole();
    else if (file === `${NEXT_DIR}/Cargo.toml` || file === `${NEXT_DIR}/Cargo.lock`) whole("next");
    else if (file === `${APP_DIR}/Cargo.toml` || file === `${APP_DIR}/Cargo.lock` || file.startsWith(`${APP_DIR}/assets/`)) whole("app");
    else {
      const owner = ownerOf(packages, file);
      if (owner) hit.add(owner.dir);
      if (COMPARED[file]) hit.add(COMPARED[file]);
    }
  }
  for (let grew = true; grew; ) {
    grew = false;
    for (const found of packages) {
      if (hit.has(found.dir) || !found.deps.some((dep) => dep.path && hit.has(dep.path))) continue;
      hit.add(found.dir);
      grew = true;
    }
  }
  return packages.filter((found) => hit.has(found.dir));
}

export const namesOf = (packages, workspace) => packages.filter((found) => found.workspace === workspace).map((found) => found.name).sort();

export const touchesNext = (files) => files.some((file) => (file.startsWith(`${NEXT_DIR}/`) && !file.endsWith(".md")) || file === "rust-toolchain.toml");

export const nextRuns = (files, root) => (touchesNext(files) ? cargoRuns(affectedPackages(files, nextPackages(root))) : []);

export function cargoRuns(packages) {
  return RUST_WORKSPACES.flatMap((workspace) => {
    const names = namesOf(packages, workspace.name);
    return names.length ? [{ manifest: workspace.manifest, target: workspace.target, picks: names.flatMap((name) => ["-p", name]) }] : [];
  });
}
