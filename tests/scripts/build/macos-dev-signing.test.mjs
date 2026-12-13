import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { planInvocation } from "../../../scripts/macos/dev-cargo.mjs";
import { cargoOriginal, replaceWithCopy, signViaTemp, DEV_IDENTIFIER, DEV_IDENTITY, devSigningDir, parseSha1Fingerprint, pickAppleDevelopment, signedBy } from "../../../scripts/macos/dev-signing.mjs";
import { IDENTITY } from "../../../scripts/macos/self-signed-cert.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const cwd = "/repo/src/desktop/tauri";
const mac = { env: {}, cwd, platform: "darwin" };

test("tauri dev's run and a debug build are signed, the binary found in cargo's target dir", () => {
  const dev = planInvocation(["run", "--no-default-features", "--color", "always", "--", "--flag"], mac);
  assert.equal(dev.mode, "run");
  assert.deepEqual(dev.buildArgs, ["build", "--no-default-features", "--color", "always", "--bin", "fuyu"], "built like cargo run builds it, so the signed copy is the one that runs");
  assert.deepEqual(planInvocation(["run", "--bin", "fuyu"], mac).buildArgs, ["build", "--bin", "fuyu"]);
  assert.equal(dev.binary, path.resolve(cwd, "target/debug/fuyu"));
  assert.equal(planInvocation(["build", "--features", "x"], mac).mode, "build");
  assert.equal(planInvocation(["build", "--profile", "dev"], mac).mode, "build");
  assert.equal(planInvocation(["run", "--", "--release"], mac).mode, "run", "arguments for the app are not cargo's");
});

test("release builds, other profiles, other binaries and other platforms pass straight through", () => {
  for (const args of [
    ["build", "--release"],
    ["build", "-r"],
    ["run", "--release", "--", "x"],
    ["build", "--profile", "release"],
    ["build", "--profile=bench"],
    ["build", "--bin", "other"],
    ["build", "--example", "qq_probe"],
    ["test"],
    ["check"],
    [],
  ]) {
    assert.equal(planInvocation(args, mac).mode, "passthrough", args.join(" "));
  }
  assert.equal(planInvocation(["run"], { ...mac, platform: "win32" }).mode, "passthrough");
});

test("the binary path follows --target-dir, CARGO_TARGET_DIR and --target", () => {
  assert.equal(planInvocation(["build", "--target-dir", "/t"], mac).binary, path.resolve("/t/debug/fuyu"));
  assert.equal(planInvocation(["build"], { ...mac, env: { CARGO_TARGET_DIR: "target/agents" } }).binary, path.resolve(cwd, "target/agents/debug/fuyu"));
  assert.equal(planInvocation(["build", "--target", "aarch64-apple-darwin"], mac).binary, path.resolve(cwd, "target/aarch64-apple-darwin/debug/fuyu"));
});

test("the development identity is its own certificate, apart from the release one", () => {
  assert.notEqual(DEV_IDENTITY, IDENTITY);
  assert.equal(devSigningDir("/home/.tauri/fuyu"), path.join("/home/.tauri/fuyu", "macos-dev"));
  assert.equal(parseSha1Fingerprint("sha1 Fingerprint=AB:cd:01\n"), "ABCD01");
  assert.throws(() => parseSha1Fingerprint("nothing"));
});

const APPLE = "Apple Development: dev@example.com (ABCDE12345)";

test("an Apple Development identity is picked first, so the keychain partition records the team and not the cdhash", () => {
  const listing = [
    '  1) 1111111111111111111111111111111111111111 "Fuyu Self-Signed Code Signing"',
    `  2) 2222222222222222222222222222222222222222 "${APPLE}"`,
    '  3) 3333333333333333333333333333333333333333 "Apple Development: other@example.com (FFFFF00000)"',
    "     3 valid identities found",
  ].join("\n");
  assert.deepEqual(pickAppleDevelopment(listing), { sha1: "2222222222222222222222222222222222222222", name: APPLE }, "the first valid one in the listing");
  assert.equal(pickAppleDevelopment('  1) 1111111111111111111111111111111111111111 "Developer ID Application: X (Y)"\n     1 valid identities found'), null);
  assert.equal(pickAppleDevelopment("     0 valid identities found"), null);
});

test("a binary counts as signed only by the identity that would sign it now", () => {
  const selfSigned = `Identifier=${DEV_IDENTIFIER}\nAuthority=${DEV_IDENTITY}\nTeamIdentifier=not set\n`;
  const apple = `Identifier=${DEV_IDENTIFIER}\nAuthority=${APPLE}\nAuthority=Apple Worldwide Developer Relations Certification Authority\nTeamIdentifier=RDQ7JWUGXY\n`;
  assert.equal(signedBy(selfSigned, DEV_IDENTITY), true);
  assert.equal(signedBy(apple, APPLE), true);
  assert.equal(signedBy(selfSigned, APPLE), false, "a certificate set up later replaces the self-signed signature");
  assert.equal(signedBy("Identifier=fuyu-2f0e931a\nSignature=adhoc\n", DEV_IDENTITY), false);
  assert.equal(signedBy(`Identifier=${DEV_IDENTIFIER}.other\nAuthority=${APPLE}\n`, APPLE), false);
});

test("the original that cargo copies the binary from is found in deps, so the copy it makes again is signed", () => {
  const debug = mkdtempSync(path.join(tmpdir(), "fuyu-deps-"));
  mkdirSync(path.join(debug, "deps"));
  const binary = path.join(debug, "fuyu");
  writeFileSync(binary, "second");
  writeFileSync(path.join(debug, "deps", "fuyu-0123456789abcdef"), "first!");
  writeFileSync(path.join(debug, "deps", "fuyu-fedcba9876543210"), "second");
  writeFileSync(path.join(debug, "deps", "fuyu-fedcba9876543210.d"), "second");
  assert.equal(cargoOriginal(binary), path.join(debug, "deps", "fuyu-fedcba9876543210"));
  writeFileSync(binary, "other!");
  assert.equal(cargoOriginal(binary), null);
});

test("the original is also found where Cargo 1.100 keeps it, under build/<package>/<unit>/out", () => {
  const debug = mkdtempSync(path.join(tmpdir(), "fuyu-units-"));
  const unit = (id, content) => {
    const out = path.join(debug, "build", "fuyu", id, "out");
    mkdirSync(out, { recursive: true });
    writeFileSync(path.join(out, "fuyu"), content);
    return path.join(out, "fuyu");
  };
  mkdirSync(path.join(debug, "deps"));
  mkdirSync(path.join(debug, "build", "fuyu", "0000000000000000"), { recursive: true });
  const binary = path.join(debug, "fuyu");
  writeFileSync(binary, "second");
  writeFileSync(path.join(debug, "deps", "fuyu-0123456789abcdef"), "first!");
  unit("aaaaaaaaaaaaaaaa", "third!");
  const original = unit("bbbbbbbbbbbbbbbb", "second");
  assert.equal(cargoOriginal(binary), original);
  writeFileSync(binary, "other!");
  assert.equal(cargoOriginal(binary), null);
});

test("the signed copy replaces the binary as a new file, so macOS does not reuse a cached signature", { skip: process.platform === "win32" }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-replace-"));
  const source = path.join(dir, "original");
  const target = path.join(dir, "fuyu");
  writeFileSync(source, "signed");
  chmodSync(source, 0o755);
  writeFileSync(target, "old");
  const before = statSync(target).ino;
  replaceWithCopy(source, target);
  assert.notEqual(statSync(target).ino, before);
  assert.equal(readFileSync(target, "utf8"), "signed");
  assert.equal(statSync(target).mode & 0o777, 0o755);
  assert.deepEqual(readdirSync(dir).sort(), ["fuyu", "original"]);
});

test("signing happens on a temp copy, so a failed or interrupted codesign never corrupts the deps binary", { skip: process.platform === "win32" }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-stage-"));
  const original = path.join(dir, "fuyu-0123456789abcdef");
  const binary = path.join(dir, "fuyu");
  writeFileSync(original, "ad-hoc");
  chmodSync(original, 0o755);
  writeFileSync(binary, "ad-hoc");
  const originalIno = statSync(original).ino;
  const binaryIno = statSync(binary).ino;
  assert.throws(() => signViaTemp(original, [binary, original], (file) => {
    writeFileSync(file, "half-signed");
    throw new Error("interrupted");
  }), /interrupted/);
  assert.equal(readFileSync(original, "utf8"), "ad-hoc");
  assert.equal(readFileSync(binary, "utf8"), "ad-hoc");
  assert.deepEqual(readdirSync(dir).sort(), ["fuyu", "fuyu-0123456789abcdef"]);
  signViaTemp(original, [binary, original], (file) => writeFileSync(file, "signed"));
  assert.equal(readFileSync(original, "utf8"), "signed");
  assert.equal(readFileSync(binary, "utf8"), "signed");
  assert.notEqual(statSync(original).ino, originalIno);
  assert.notEqual(statSync(binary).ino, binaryIno);
  assert.deepEqual(readdirSync(dir).sort(), ["fuyu", "fuyu-0123456789abcdef"]);
});

test("the runner builds before run, then hands over to cargo run, and passes exit codes back", { skip: process.platform === "win32" }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-dev-cargo-"));
  const log = path.join(dir, "cargo.log");
  const cargo = path.join(dir, "cargo");
  writeFileSync(cargo, `#!/bin/sh\necho "$*" >> "${log}"\n[ "$1" = check ] && exit 3\nexit 0\n`);
  chmodSync(cargo, 0o755);
  const runner = path.join(root, "scripts/macos/dev-cargo.sh");
  const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, CARGO_TARGET_DIR: path.join(dir, "target") };
  const call = (args) => spawnSync(runner, args, { env, encoding: "utf8" });
  assert.equal(call(["run", "--color", "always", "--", "--x"]).status, 0);
  assert.equal(call(["build", "--release"]).status, 0);
  assert.equal(call(["check"]).status, 3);
  const expected = process.platform === "darwin"
    ? ["build --color always --bin fuyu", "run --color always -- --x", "build --release", "check"]
    : ["run --color always -- --x", "build --release", "check"];
  assert.deepEqual(readFileSync(log, "utf8").trim().split("\n"), expected);
});

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

async function waitFor(check, ms) {
  const deadline = Date.now() + ms;
  while (!check()) {
    if (Date.now() > deadline) return false;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  return true;
}

test("a runner tauri kills mid-build takes its build down with it, so the next run does not wait on cargo's lock", { skip: process.platform !== "darwin" }, async () => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-dev-cargo-kill-"));
  const pids = path.join(dir, "pids");
  const cargo = path.join(dir, "cargo");
  writeFileSync(cargo, `#!/bin/sh\nsleep 60 &\necho "$$ $!" > "${pids}"\nwait\n`);
  chmodSync(cargo, 0o755);
  const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, CARGO_TARGET_DIR: path.join(dir, "target") };
  const runner = spawn(path.join(root, "scripts/macos/dev-cargo.sh"), ["run", "--color", "always", "--"], { env, stdio: "ignore" });
  let build = [];
  try {
    assert.ok(await waitFor(() => existsSync(pids) && readFileSync(pids, "utf8").includes(" "), 10_000), "the build started");
    build = readFileSync(pids, "utf8").trim().split(" ").map(Number);
    runner.kill("SIGKILL");
    assert.ok(await waitFor(() => !build.some(alive), 5_000), "cargo and the rustc it started are gone");
  } finally {
    runner.kill("SIGKILL");
    for (const pid of build) if (alive(pid)) process.kill(pid, "SIGKILL");
  }
});
