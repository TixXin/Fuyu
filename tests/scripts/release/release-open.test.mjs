import assert from "node:assert/strict";
import test from "node:test";
import { RELEASE_ENV } from "../../../scripts/heavy/releasePass.mjs";
import { ensurePr, onlyVersionBump, skipsRustMacos, verifyHere } from "../../../scripts/release/open-pr.mjs";

const cargoToml = (version, extra = "") => `[package]\nname = "fuyu"\nversion = "${version}"\nedition = "2021"\n\n[dependencies]\nserde = "1"\n${extra}`;
const cargoLock = (fuyu, serde) => `[[package]]\nname = "fuyu"\nversion = "${fuyu}"\ndependencies = [\n "serde",\n]\n\n[[package]]\nname = "serde"\nversion = "${serde}"\n`;
const packageJson = (version, extra = "") => `{\n  "name": "fuyu",\n  "version": "${version}",\n  "scripts": {${extra}}\n}\n`;

const releaseOnly = [
  "package.json",
  "src/desktop/tauri/tauri.conf.json",
  "src/desktop/tauri/Cargo.toml",
  "src/desktop/tauri/Cargo.lock",
  "docs/releases/v1.2.0-beta.1.md",
  "docs/assets/community/wechat-group.png",
  "src/desktop/ui/windows/settings/searchIndex.json",
  "src/desktop/ui/windows/settings/whatsNewIndex.json",
  "tests/regression/snapshots/release/version-history.html",
];

test("a version file counts as a bump only when the version is all that changed", () => {
  assert.equal(onlyVersionBump("cargo", cargoToml("1.1.0"), cargoToml("1.2.0-beta.1")), true);
  assert.equal(onlyVersionBump("cargo", cargoToml("1.1.0"), cargoToml("1.2.0-beta.1", "tokio = \"1\"\n")), false, "a new dependency changes what rust-macos builds");
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200"), cargoLock("1.2.0-beta.1", "1.0.200")), true);
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200"), cargoLock("1.2.0-beta.1", "1.0.201")), false, "a dependency bumped in Cargo.lock still needs the macOS tests");
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200").replaceAll("\n", "\r\n"), cargoLock("1.2.0-beta.1", "1.0.200").replaceAll("\n", "\r\n")), true);
  assert.equal(onlyVersionBump("package", packageJson("1.1.0"), packageJson("1.2.0-beta.1", "\"x\": \"y\"")), false);
  assert.equal(onlyVersionBump("cargo", "", cargoToml("1.2.0-beta.1")), false, "a version file missing on main is not a bump");
});

test("a release PR skips rust-macos only when its batch is the version bump plus docs, the settings indices and the snapshot", () => {
  const bumps = () => true;
  assert.equal(skipsRustMacos(releaseOnly, bumps), true);
  assert.equal(skipsRustMacos(["docs/architecture/overview.md"], bumps), true);
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/tauri/src/lib.rs"], bumps), false);
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/tauri/src/macos/AGENTS.md"], bumps), false, "only docs/ is free, not Markdown anywhere");
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/ui/main.tsx"], bumps), false);
  assert.equal(skipsRustMacos(releaseOnly, (kind) => kind !== "cargoLock"), false, "Cargo.lock changing more than the fuyu version keeps rust-macos");
  assert.equal(skipsRustMacos([], bumps), false);
});

test("the bump check is asked about each version file by its kind", () => {
  const asked = [];
  skipsRustMacos(releaseOnly, (kind, file) => asked.push([kind, file]) > 0);
  assert.deepEqual(asked, [
    ["package", "package.json"],
    ["tauri", "src/desktop/tauri/tauri.conf.json"],
    ["cargo", "src/desktop/tauri/Cargo.toml"],
    ["cargoLock", "src/desktop/tauri/Cargo.lock"],
  ]);
});

const URL = "https://github.com/TixXin/fuyu/pull/1887";
const GATEWAY_TIMEOUT = "HTTP 504: 504 Gateway Timeout (https://api.github.com/graphql)";

function fakeGh({ listed, create }) {
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    if (args[1] === "list") return { status: 0, stdout: `${listed.shift() ?? ""}\n`, stderr: "" };
    if (args[1] === "create") return create;
    return { status: 0, stdout: "", stderr: "" };
  };
  return { gh, calls, verbs: () => calls.map((args) => args.slice(1, 2).concat(args.filter((arg) => arg.endsWith("-label"))).join(" ")) };
}

const request = { branch: "land/TixXin/release-1.2.0-beta.1", version: "1.2.0-beta.1", body: "body.md" };

test("a 504 on PR create is not the end when the PR was made anyway: it is looked up by branch and used", (t) => {
  t.mock.method(console, "warn", () => {});
  const fake = fakeGh({ listed: ["", "", URL], create: { status: 1, stdout: "", stderr: GATEWAY_TIMEOUT } });
  const waits = [];
  const result = ensurePr({ ...request, label: true, gh: fake.gh, wait: (ms) => waits.push(ms) });
  assert.deepEqual(result, { url: URL, created: false });
  assert.deepEqual(fake.verbs(), ["list", "create --label", "list", "list", "edit --add-label"], "the label the failed create may have dropped is added again");
  assert.equal(waits.length, 1, "GitHub may list the new PR a moment late, so the lookup is retried");
  assert.ok(fake.calls.slice(2, 4).every((args) => args.includes("--head") && args.includes(request.branch) && args.includes("open")));
});

test("a failed create with no PR on the branch still stops release:open with GitHub's error", (t) => {
  t.mock.method(console, "warn", () => {});
  const fake = fakeGh({ listed: [], create: { status: 1, stdout: "", stderr: GATEWAY_TIMEOUT } });
  const waits = [];
  assert.throws(() => ensurePr({ ...request, label: false, gh: fake.gh, wait: (ms) => waits.push(ms), lookups: 3 }), /Could not open the PR: HTTP 504/);
  assert.equal(waits.length, 2);
  assert.deepEqual(fake.verbs(), ["list", "create", "list", "list", "list"]);
});

test("a created PR is used as is, and an open one is updated with the label added or removed", () => {
  const made = fakeGh({ listed: [""], create: { status: 0, stdout: `Creating pull request\n${URL}\n`, stderr: "" } });
  assert.deepEqual(ensurePr({ ...request, label: true, gh: made.gh }), { url: URL, created: true });
  assert.deepEqual(made.verbs(), ["list", "create --label"]);
  const open = fakeGh({ listed: [URL], create: { status: 1, stdout: "", stderr: "unused" } });
  assert.deepEqual(ensurePr({ ...request, label: false, gh: open.gh }), { url: URL, created: false });
  assert.deepEqual(open.verbs(), ["list", "edit", "edit --remove-label"]);
});

test("the verification of a release carries the mark that puts it first in the queue", () => {
  const calls = [];
  verifyHere("abc123", (command, args, env) => calls.push([command, args, env[RELEASE_ENV]]));
  assert.deepEqual(calls, [["pnpm", ["mq:verify", "abc123", "--no-ci"], "1"]]);
  assert.equal(process.env[RELEASE_ENV], undefined);
});
