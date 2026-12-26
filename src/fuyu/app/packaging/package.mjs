import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { cFlags, localPlaces, refuseLocalPaths, remapFlags } from "./paths.mjs";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "..");

export const NAMES = {
  dev: {
    productName: "Fuyu Next",
    identifier: "com.tixxin.fuyu-next.dev",
    binary: "fuyu-next",
    replacesOld: false,
  },
  release: {
    productName: "Fuyu",
    identifier: "com.tixxin.fuyu",
    binary: "fuyu",
    replacesOld: true,
  },
};

export function copy(from, to) {
  mkdirSync(dirname(to), { recursive: true });
  copyFileSync(from, to);
}

export function filesUnder(dir) {
  return readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dir, join(entry.parentPath, entry.name)).split(sep).join("/"))
    .sort();
}

function today() {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((part) => String(part).padStart(2, "0")).join("");
}

function git(...args) {
  const result = spawnSync("git", args, { cwd: root, encoding: "utf8" });
  if (result.status !== 0) throw new Error(`git ${args.join(" ")} failed: ${result.stderr}`);
  return result.stdout.trim();
}

export function packaging(identities, more = {}) {
  const { values } = parseArgs({
    options: {
      "target-dir": { type: "string", default: join(root, "src/fuyu/app/target/package") },
      out: { type: "string" },
      identity: { type: "string", default: "dev" },
      commit: { type: "string", default: "HEAD" },
      ...more,
    },
  });
  const identity = identities[values.identity];
  if (!identity) throw new Error(`unknown identity ${values.identity}; use ${Object.keys(identities).join(" or ")}`);
  const targets = resolve(values["target-dir"]);
  const out = resolve(values.out ?? join(targets, "dist"));
  const stage = join(targets, "stage");
  const source = join(targets, "source");
  const fresh = join(targets, "export");
  const places = localPlaces({ root, targets, source });

  function run(command, args, { said = args, ...options } = {}) {
    console.log(`> ${command} ${said.join(" ")}`);
    const result = spawnSync(command, args, { stdio: "inherit", cwd: source, ...options });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error(`${command} failed with ${result.status}`);
  }

  const triple = process.platform === "win32" ? "x86_64_pc_windows_msvc" : "aarch64_apple_darwin";
  const inC = { [`CFLAGS_${triple}`]: cFlags(places), [`CXXFLAGS_${triple}`]: cFlags(places) };

  function cargo(manifest, name, dir, { flags = [], env = {} } = {}) {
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
    ], { env: {
      ...process.env,
      FUYU_RELEASE_NAME: identity.replacesOld ? identity.identifier : undefined,
      CARGO_ENCODED_RUSTFLAGS: [...flags, ...remapFlags(places)].join("\x1f"),
      ...inC,
      ...env,
    } });
    return join(dir, "release");
  }

  function checkOut(commit) {
    rmSync(fresh, { recursive: true, force: true });
    mkdirSync(fresh, { recursive: true });
    git("archive", "--format=tar", "-o", join(fresh, "export.tar"), commit, "src/fuyu", "vendor/wasmi_core", "rust-toolchain.toml");
    run("tar", ["-xf", "export.tar"], { cwd: fresh });
    rmSync(join(fresh, "export.tar"));
    const wanted = new Set(filesUnder(fresh));
    if (existsSync(source)) {
      for (const file of filesUnder(source)) if (!wanted.has(file)) rmSync(join(source, file));
    }
    for (const file of wanted) {
      const to = join(source, file);
      if (!existsSync(to) || !readFileSync(to).equals(readFileSync(join(fresh, file)))) copy(join(fresh, file), to);
    }
    rmSync(fresh, { recursive: true, force: true });
  }

  function takeCommit() {
    const commit = git("rev-parse", "--short=9", values.commit);
    checkOut(commit);
    return commit;
  }

  function bundledPlugins() {
    return JSON.parse(readFileSync(join(source, "src/fuyu/app/packaging/bundled.json"), "utf8")).plugins;
  }

  function buildPlugins(cli, into) {
    for (const name of bundledPlugins()) {
      const from = join("src/fuyu/plugins", name);
      const env = { ...process.env, CARGO_ENCODED_RUSTFLAGS: remapFlags(places).join("\x1f") };
      run(cli, ["plugin", "build", from, "--out", join(into, name), "--target-dir", join(targets, "wasm")], { env });
    }
  }

  function workspaceVersion() {
    const text = readFileSync(join(source, "src/fuyu/app/Cargo.toml"), "utf8");
    const found = /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(text);
    if (!found) throw new Error("no version in src/fuyu/app/Cargo.toml");
    return found[1];
  }

  const prefix = `${identity.productName.replaceAll(" ", "-")}_`;

  function stampOf(version, commit) {
    return `${prefix}${version}_${today()}-${commit}`;
  }

  function keepTwo(suffix) {
    const made = readdirSync(out)
      .filter((name) => name.startsWith(prefix) && name.endsWith(suffix))
      .map((name) => ({ name, at: statSync(join(out, name)).mtimeMs }))
      .sort((a, b) => b.at - a.at);
    for (const { name } of made.slice(2)) rmSync(join(out, name), { recursive: true });
  }

  const refuseLeaks = (files) => refuseLocalPaths(files, places);

  return { refuseLeaks, values, identity, targets, out, stage, source, cleaned: [stage, source, fresh], run, cargo, takeCommit, bundledPlugins, buildPlugins, workspaceVersion, stampOf, keepTwo };
}
