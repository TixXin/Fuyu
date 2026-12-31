import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { gzipSync } from "node:zlib";
import { finishMacBuild } from "../../../scripts/release/mac-build.mjs";
import { buildMacHere, localMacProblem, signatureProblem } from "../../../scripts/release/mac-local.mjs";
import { releaseArgsProblem, RELEASE_USAGE } from "../../../scripts/release/release-args.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";

const NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts";
const IDENTITY = "Developer ID Application: Someone (ABCDE12345)";
const FIND_IDENTITY = `  1) 0123456789ABCDEF0123456789ABCDEF01234567 "${IDENTITY}"\n     1 valid identities found\n`;
const ISSUER = "69a6de70-03db-47e3-e053-5b8c7c11a4d1";
const NOTARY = { APPLE_API_ISSUER: ISSUER, APPLE_API_KEY: "ABCDE12345", APPLE_API_KEY_PATH: "/k/AuthKey_ABCDE12345.p8" };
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

test("only an Apple Silicon Mac with a Developer ID certificate and the notarization key builds the Mac version itself", () => {
  const found = (stdout, status = 0) => () => ({ status, stdout, stderr: "" });
  const arm = { platform: "darwin", arch: "arm64", env: NOTARY };
  assert.equal(localMacProblem(found(FIND_IDENTITY), arm), null);
  assert.match(localMacProblem(found(FIND_IDENTITY), { ...arm, platform: "win32", arch: "x64" }), /not an Apple Silicon Mac/);
  assert.match(localMacProblem(found(FIND_IDENTITY), { ...arm, arch: "x64" }), /not an Apple Silicon Mac/);
  const missing = localMacProblem(found("     0 valid identities found\n"), arm);
  assert.match(missing, /no "Developer ID Application" certificate/);
  assert.match(missing, /docs\/features\/updater\.md「在本机编 Mac 版」/);
  assert.match(localMacProblem(found("", 1), arm), /no "Developer ID Application"/);
  assert.match(localMacProblem(found(FIND_IDENTITY), { ...arm, env: {} }), /APPLE_API_ISSUER, APPLE_API_KEY, APPLE_API_KEY_PATH not set/);
  assert.match(localMacProblem(found(FIND_IDENTITY), { ...arm, env: { ...NOTARY, APPLE_API_ISSUER: "M6G54448K7" } }), /not an Issuer ID/);
});

test("an app signed ad hoc or by another certificate is refused, since users would grant permissions again", () => {
  assert.equal(signatureProblem((_command, args) => ok("", args[0] === "-dv" ? SIGNED : ""), "/x/Fuyu.app", IDENTITY), null);
  assert.match(signatureProblem((_command, args) => ok("", args[0] === "-dv" ? SIGNED.replace(`Authority=${IDENTITY}\n`, "Signature=adhoc\n") : ""), "/x/Fuyu.app", IDENTITY), /is not signed with "Developer ID Application: Someone/);
  assert.match(signatureProblem(() => ({ status: 1, stdout: "", stderr: "a sealed resource is missing or invalid" }), "/x/Fuyu.app", IDENTITY), /codesign does not accept \/x\/Fuyu\.app: a sealed resource/);
});

function tarGzWith(names) {
  const blocks = names.map((name) => {
    const header = Buffer.alloc(512);
    header.write(name, 0, 100, "utf8");
    header.write("0000755\0", 100, 8, "ascii");
    header.write("0000000\0", 108, 8, "ascii");
    header.write("0000000\0", 116, 8, "ascii");
    header.write("00000000000\0", 124, 12, "ascii");
    header.write("00000000000\0", 136, 12, "ascii");
    header.fill(0x20, 148, 156);
    header.write(name.endsWith("/") ? "5" : "0", 156, 1, "ascii");
    header.write("ustar\0", 257, 6, "ascii");
    header.write("00", 263, 2, "ascii");
    let sum = 0;
    for (let i = 0; i < 512; i += 1) sum += header[i];
    header.write(`${sum.toString(8).padStart(6, "0")}\0 `, 148, 8, "ascii");
    return header;
  });
  return gzipSync(Buffer.concat([...blocks, Buffer.alloc(1024)]));
}

function fakeMac(root, version, { signedBy = IDENTITY, notary = "Accepted", archiveEntries = ["Fuyu.app/", "Fuyu.app/Contents/MacOS/fuyu"] } = {}) {
  const calls = [];
  const run = (command, args, options = {}) => {
    calls.push({ command, args, env: options.env });
    if (command === "security") return ok(FIND_IDENTITY);
    if (command === "xcrun" && args[0] === "notarytool") return ok(JSON.stringify({ id: "sub-1", status: notary }));
    if (command === "pnpm") {
      const bundle = join(options.env.CARGO_TARGET_DIR, "release", "bundle");
      mkdirSync(join(bundle, "macos", "Fuyu.app", "Contents"), { recursive: true });
      mkdirSync(join(bundle, "dmg"), { recursive: true });
      writeFileSync(join(bundle, "dmg", "Fuyu_0.3.16_aarch64.dmg"), "an older dmg");
      writeFileSync(join(bundle, "dmg", `Fuyu_${version}_aarch64.dmg`), "dmg");
    }
    if (command === "tar") writeFileSync(args[1], tarGzWith(archiveEntries));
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
      env: NOTARY,
    });
    assert.equal(problem, null);
    const build = calls.find((call) => call.command === "pnpm");
    assert.deepEqual(build.args, ["tauri", "build", "--ci", "--bundles", "app,dmg", "--config", "src/desktop/tauri/tauri.bundle-macos.conf.json", "--config", "src/desktop/tauri/tauri.release.conf.json"]);
    assert.deepEqual(build.env, { CARGO_TARGET_DIR: target, APPLE_SIGNING_IDENTITY: IDENTITY });
    assert.deepEqual(calls.find((call) => call.command === "node").args, ["scripts/release/mac-build.mjs", "config"]);
    const dmg = join(target, "release", "bundle", "dmg", "Fuyu_0.3.17-beta.5_aarch64.dmg");
    const steps = calls.filter((call) => call.command === "xcrun" || (call.command === "codesign" && call.args[0] === "--force")).map((call) => [call.command, ...call.args.slice(0, 2)].join(" "));
    assert.deepEqual(steps, ["xcrun stapler validate", "codesign --force --sign", "xcrun notarytool submit", "xcrun stapler staple"]);
    assert.equal(calls.find((call) => call.command === "codesign" && call.args[0] === "--force").args.at(-1), dmg);
    assert.deepEqual(calls.find((call) => call.args[0] === "notarytool").args.slice(3), ["--key", NOTARY.APPLE_API_KEY_PATH, "--key-id", NOTARY.APPLE_API_KEY, "--issuer", ISSUER, "--wait", "--timeout", "45m", "--output-format", "json"]);
    assert.equal(verified[0], join(target, "release", "bundle", "macos", "Fuyu.app"));
    assert.deepEqual(calls.find((call) => call.command === "tar").env, { COPYFILE_DISABLE: "1" });
    assert.equal(readFileSync(join(dir, "Fuyu_0.3.17-beta.5_aarch64.dmg"), "utf8"), "dmg");
    assert.deepEqual(signed, [join(dir, "Fuyu_0.3.17-beta.5_aarch64.app.tar.gz")]);
    assert.equal(existsSync(join(dir, "stale.dmg")), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("an archive containing AppleDouble metadata is refused before signing", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-mac-local-"));
  try {
    const target = join(root, "publish");
    const { run } = fakeMac(root, "0.3.17-beta.5", { archiveEntries: ["._Fuyu.app", "Fuyu.app/", "Fuyu.app/Contents/MacOS/fuyu"] });
    const signed = [];
    const problem = buildMacHere(run, { version: "0.3.17-beta.5", dir: join(root, "macos"), target, clock: createClock({ log: () => {} }), verify: () => {}, sign: (file) => signed.push(file), env: NOTARY });
    assert.match(problem, /macOS metadata entry "\._Fuyu\.app"/);
    assert.deepEqual(signed, []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a dmg Apple rejects is not shipped", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-mac-local-"));
  try {
    const target = join(root, "publish");
    const { run } = fakeMac(root, "0.3.17-beta.5", { notary: "Invalid" });
    const signed = [];
    const problem = buildMacHere(run, { version: "0.3.17-beta.5", dir: join(root, "macos"), target, clock: createClock({ log: () => {} }), verify: () => {}, sign: (file) => signed.push(file), env: NOTARY });
    assert.match(problem, /Apple did not accept .*Fuyu_0\.3\.17-beta\.5_aarch64\.dmg \(status: Invalid, submission sub-1/);
    assert.deepEqual(signed, []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a local build that codesign does not tie to the Developer ID certificate is not shipped", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-mac-local-"));
  try {
    const target = join(root, "publish");
    const { run } = fakeMac(root, "0.3.17-beta.5", { signedBy: "Apple Development: someone" });
    const signed = [];
    const problem = buildMacHere(run, { version: "0.3.17-beta.5", dir: join(root, "macos"), target, clock: createClock({ log: () => {} }), verify: () => {}, sign: (file) => signed.push(file), env: NOTARY });
    assert.match(problem, /is not signed with "Developer ID Application: Someone/);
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
