import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { IDENTITY } from "../../../scripts/macos/self-signed-cert.mjs";
import { finishMacBuild } from "../../../scripts/release/mac-build.mjs";
import { buildMacHere, localMacProblem, signatureProblem } from "../../../scripts/release/mac-local.mjs";
import { releaseArgsProblem, RELEASE_USAGE } from "../../../scripts/release/release-args.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";

const NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts";
const FIND_IDENTITY = `  1) 0123456789ABCDEF0123456789ABCDEF01234567 "${IDENTITY}"\n     1 valid identities found\n`;
const SIGNED = `Executable=/x/Fuyu.app/Contents/MacOS/fuyu\nIdentifier=com.tixxin.fuyu\nAuthority=${IDENTITY}\nSignature size=1234\n`;
const ok = (stdout = "", stderr = "") => ({ status: 0, stdout, stderr });

function quietly(action) {
  const log = console.log;
  console.log = () => {};
  try {
    return action();
  } finally {
    console.log = log;
  }
}

test("pnpm release takes --mac-local and says what it does", () => {
  assert.equal(releaseArgsProblem(["--mac-local", "--no-upload"]), null);
  assert.match(RELEASE_USAGE, /--mac-local {12}build the Mac version on this Mac/);
});

test("only an Apple Silicon Mac whose keychain trusts the Fuyu certificate builds the Mac version itself", () => {
  const found = (stdout, status = 0) => () => ({ status, stdout, stderr: "" });
  assert.equal(localMacProblem(found(FIND_IDENTITY), { platform: "darwin", arch: "arm64" }), null);
  assert.match(localMacProblem(found(FIND_IDENTITY), { platform: "win32", arch: "x64" }), /not an Apple Silicon Mac/);
  assert.match(localMacProblem(found(FIND_IDENTITY), { platform: "darwin", arch: "x64" }), /not an Apple Silicon Mac/);
  const missing = localMacProblem(found("     0 valid identities found\n"), { platform: "darwin", arch: "arm64" });
  assert.match(missing, /no trusted "Fuyu Self-Signed Code Signing" certificate/);
  assert.match(missing, /docs\/features\/updater\.md「在本机编 Mac 版」/);
  assert.match(localMacProblem(found("", 1), { platform: "darwin", arch: "arm64" }), /no trusted/);
});

test("an app signed ad hoc or by another certificate is refused, since users would grant permissions again", () => {
  assert.equal(signatureProblem((_command, args) => ok("", args[0] === "-dv" ? SIGNED : ""), "/x/Fuyu.app"), null);
  assert.match(signatureProblem((_command, args) => ok("", args[0] === "-dv" ? SIGNED.replace(`Authority=${IDENTITY}\n`, "Signature=adhoc\n") : ""), "/x/Fuyu.app"), /is not signed with "Fuyu Self-Signed Code Signing"/);
  assert.match(signatureProblem(() => ({ status: 1, stdout: "", stderr: "a sealed resource is missing or invalid" }), "/x/Fuyu.app"), /codesign does not accept \/x\/Fuyu\.app: a sealed resource/);
});

function fakeMac(root, version, { signedBy = IDENTITY } = {}) {
  const calls = [];
  const run = (command, args, options = {}) => {
    calls.push({ command, args, env: options.env });
    if (command === "pnpm") {
      const bundle = join(options.env.CARGO_TARGET_DIR, "release", "bundle");
      mkdirSync(join(bundle, "macos", "Fuyu.app", "Contents"), { recursive: true });
      mkdirSync(join(bundle, "dmg"), { recursive: true });
      writeFileSync(join(bundle, "dmg", "Fuyu_0.3.16_aarch64.dmg"), "an older dmg");
      writeFileSync(join(bundle, "dmg", `Fuyu_${version}_aarch64.dmg`), "dmg");
    }
    if (command === "tar") writeFileSync(args[1], "archive");
    if (command === "codesign" && args[0] === "-dv") return ok("", `Authority=${signedBy}\n`);
    return ok();
  };
  return { run, calls };
}

test("the local Mac build is configured and signed like the GitHub one and hands over the same files", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-mac-local-"));
  try {
    const target = join(root, "publish");
    const dir = join(target, "release", "macos");
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "stale.dmg"), "from an earlier try");
    const { run, calls } = fakeMac(root, "0.3.17-beta.5");
    const verified = [];
    const signed = [];
    const problem = buildMacHere(run, {
      version: "0.3.17-beta.5", dir, target, clock: createClock({ log: () => {} }),
      verify: (app) => verified.push(app),
      sign: (file) => signed.push(file) && (writeFileSync(`${file}.sig`, "sig"), true),
    });
    assert.equal(problem, null);
    const build = calls.find((call) => call.command === "pnpm");
    assert.deepEqual(build.args, ["tauri", "build", "--ci", "--bundles", "app,dmg", "--config", "src/desktop/tauri/tauri.bundle-macos.conf.json", "--config", "src/desktop/tauri/tauri.release.conf.json"]);
    assert.deepEqual(build.env, { CARGO_TARGET_DIR: target, APPLE_SIGNING_IDENTITY: IDENTITY });
    assert.deepEqual(calls[0].args, ["scripts/release/mac-build.mjs", "config"]);
    assert.equal(verified[0], join(target, "release", "bundle", "macos", "Fuyu.app"));
    assert.equal(readFileSync(join(dir, "Fuyu_0.3.17-beta.5_aarch64.dmg"), "utf8"), "dmg");
    assert.deepEqual(signed, [join(dir, "Fuyu_0.3.17-beta.5_aarch64.app.tar.gz")]);
    assert.equal(existsSync(join(dir, "stale.dmg")), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a local build that codesign does not tie to the Fuyu certificate is not shipped", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-mac-local-"));
  try {
    const target = join(root, "publish");
    const { run } = fakeMac(root, "0.3.17-beta.5", { signedBy: "Apple Development: someone" });
    const signed = [];
    const problem = buildMacHere(run, { version: "0.3.17-beta.5", dir: join(root, "macos"), target, clock: createClock({ log: () => {} }), verify: () => {}, sign: (file) => signed.push(file) });
    assert.match(problem, /is not signed with "Fuyu Self-Signed Code Signing"/);
    assert.deepEqual(signed, []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

function cancelledOnce({ realFailureAfter = Infinity } = {}) {
  const reruns = [];
  let listed = 0;
  const run = (_command, args) => {
    const key = args.slice(0, 2).join(" ");
    if (key === "run watch") return { status: 1, stdout: "", stderr: "" };
    if (key === "run view") return ok(JSON.stringify({ status: "completed", conclusion: "cancelled" }));
    if (key === "run rerun") return reruns.push(args[2]) && ok();
    if (args[1] === "repos/o/r/actions/runs/8/jobs") return ok(JSON.stringify([{ id: (listed += 1) > realFailureAfter ? 2 : 1, name: "build" }]));
    if (args[1] === "repos/o/r/check-runs/1/annotations") return ok(JSON.stringify([NO_RUNNER]));
    if (args[1] === "repos/o/r/check-runs/2/annotations") return ok(JSON.stringify(["Process completed with exit code 101."]));
    return ok();
  };
  return { run, reruns };
}

test("on a Mac that can sign, the first cancellation for want of a runner hands the Mac build to this machine", () => {
  const { run, reruns } = cancelledOnce();
  const built = [];
  const local = { problem: () => null, build: () => built.push("here") && null };
  const problem = quietly(() => finishMacBuild(run, { repo: "o/r", version: "0.3.17-beta.5", runId: 8, dir: tmpdir(), clock: createClock({ log: () => {} }), wait: () => {}, local }));
  assert.equal(problem, null);
  assert.deepEqual(built, ["here"]);
  assert.deepEqual(reruns, [], "GitHub is not asked to queue it again");
});

test("without the certificate the Mac build stays on GitHub and is rerun, and a real failure is never handed over", () => {
  const starved = cancelledOnce({ realFailureAfter: 1 });
  const built = [];
  const said = [];
  const noCertificate = { problem: () => "no trusted certificate", build: () => built.push("here") && null };
  const log = console.log;
  console.log = (line) => said.push(line);
  let problem;
  try {
    problem = finishMacBuild(starved.run, { repo: "o/r", version: "0.3.17-beta.5", runId: 8, dir: tmpdir(), clock: createClock({ log: () => {} }), wait: () => {}, local: noCertificate });
  } finally {
    console.log = log;
  }
  assert.deepEqual(starved.reruns, ["8"]);
  assert.deepEqual(built, []);
  assert.match(problem, /the macOS build failed/);
  assert.equal(said.filter((line) => line.includes("Not building macOS on this machine: no trusted certificate")).length, 1);

  const broken = cancelledOnce({ realFailureAfter: 0 });
  const ready = { problem: () => null, build: () => built.push("here") && null };
  assert.match(quietly(() => finishMacBuild(broken.run, { repo: "o/r", version: "0.3.17-beta.5", runId: 8, dir: tmpdir(), clock: createClock({ log: () => {} }), wait: () => {}, local: ready })), /the macOS build failed/);
  assert.deepEqual(built, []);
});
