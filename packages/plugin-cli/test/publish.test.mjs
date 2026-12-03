import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { publicKeyOf, verifyCommit } from "@fuyu/plugin-market";
import { run } from "../src/index.mjs";
import { createGitHub } from "../src/publish/github.mjs";
import { PublishError, mergeSubmission, publish, submissionPath } from "../src/publish.mjs";
import { capture, copyFixture, editJson, gitRepo, tempDir } from "./helpers.mjs";

const { privateKey } = generateKeyPairSync("ed25519");
const KEY = publicKeyOf(privateKey);

function repository({ push = true } = {}) {
  const root = tempDir("repo");
  const dir = copyFixture("hello", () => {}, root);
  const repo = gitRepo(root);
  const sha = repo.commit("first");
  if (push) {
    const remote = join(tempDir("remote"), "hello.git");
    spawnSync("git", ["init", "-q", "--bare", remote]);
    repo.run("remote", "add", "origin", remote);
    repo.run("push", "-q", "origin", "HEAD:main");
    repo.run("fetch", "-q", "origin");
  }
  return { root, dir, repo, sha };
}

function fakeGitHub({ available = true, pushed = true, existing = null, push = false } = {}) {
  const calls = [];
  const note = (...entry) => calls.push(entry);
  return {
    calls,
    available: () => available,
    login: () => "someone",
    canPush: () => push,
    hasCommit: (repo, sha) => (note("hasCommit", repo, sha), pushed),
    readFile: (repo, path, ref) => (note("readFile", repo, path, ref), existing ? { sha: `${ref}-blob`, text: existing } : null),
    fork: async (repo) => (note("fork", repo), "someone/fuyu-plugins"),
    branchSha: (repo, branch) => (note("branchSha", repo, branch), "base-sha"),
    createBranch: (...args) => note("createBranch", ...args),
    putFile: (...args) => note("putFile", ...args),
    openPullRequest: (repo, request) => (note("openPullRequest", repo, request), "https://github.com/TixXin/fuyu-plugins/pull/99"),
  };
}

const listed = (version, keyId = "0000000000000000") => ({
  name: "@someone/fuyu-hello",
  path: "hello",
  authorKeys: [{ keyId, publicKey: "old" }],
  versions: [{ version, repository: "https://github.com/someone/fuyu-hello", commit: "a".repeat(40), authorSignature: { keyId, signature: "x" } }],
});

test("the market file is plugins/v3/<scope>/<name>.json, and a new version is appended without touching listed rows", () => {
  assert.equal(submissionPath("@someone/fuyu-hello"), "plugins/v3/someone/fuyu-hello.json");
  assert.throws(() => submissionPath("plain"), PublishError);
  const signed = { name: "@someone/fuyu-hello", version: "1.1.0", repository: "https://github.com/someone/fuyu-hello", commit: "b".repeat(40), authorSignature: { keyId: KEY.keyId, signature: "s" }, publicKey: KEY.publicKey };
  const first = mergeSubmission(null, signed, "");
  assert.deepEqual(Object.keys(first.file), ["name", "authorKeys", "versions"]);
  assert.equal(first.first, true);
  const old = listed("1.0.0", KEY.keyId);
  const next = mergeSubmission(old, signed, "hello");
  assert.deepEqual(next.file.versions[0], old.versions[0]);
  assert.equal(next.file.versions[1].commit, "b".repeat(40));
  assert.deepEqual(next.notes, []);
  const rekeyed = mergeSubmission(listed("1.0.0"), signed, "hello");
  assert.equal(rekeyed.file.authorKeys.length, 2);
  assert.match(rekeyed.notes[0], /new to this plugin/);
  assert.throws(() => mergeSubmission(listed("1.1.0", KEY.keyId), signed, "hello"), /already in the market file/);
  assert.throws(() => mergeSubmission(listed("1.0.0", KEY.keyId), signed, "elsewhere"), /moving it is a change for the maintainers/);
});

test("a dry run checks, signs and prints the first submission without writing anything", async () => {
  const { dir, sha } = repository();
  const github = fakeGitHub();
  const result = await publish(dir, { privateKey, github, dryRun: true });
  assert.equal(result.ok, true);
  assert.equal(result.target, "plugins/v3/someone/fuyu-hello.json");
  const file = JSON.parse(result.text);
  assert.equal(file.path, "hello");
  assert.deepEqual(file.authorKeys, [{ keyId: KEY.keyId, publicKey: KEY.publicKey }]);
  assert.equal(file.versions[0].commit, sha);
  assert.equal(verifyCommit({ name: file.name, version: "1.0.0", repository: file.versions[0].repository, commit: sha }, file.versions[0].authorSignature, [KEY]), KEY.keyId);
  assert.match(result.request.title, /^上架 你好 1\.0\.0 \/ List Hello 1\.0\.0$/);
  assert.match(result.request.body, /`fuyu-plugin check --market`: 0 error\(s\)/);
  assert.deepEqual(github.calls.map(([name]) => name), ["hasCommit", "readFile"]);
});

test("publishing forks the market, branches from it, writes the file and opens the pull request", async () => {
  const { dir } = repository();
  const github = fakeGitHub({ existing: `${JSON.stringify(listed("0.9.0", KEY.keyId), null, 2)}\n` });
  const result = await publish(dir, { privateKey, github, check: false });
  assert.equal(result.url, "https://github.com/TixXin/fuyu-plugins/pull/99");
  assert.equal(result.first, false);
  const steps = github.calls.map(([name, ...args]) => [name, ...args.slice(0, 2)]);
  assert.deepEqual(steps.map(([name]) => name), ["hasCommit", "readFile", "fork", "branchSha", "createBranch", "readFile", "putFile", "openPullRequest"]);
  const put = github.calls.find(([name]) => name === "putFile");
  assert.deepEqual([put[1], put[2], put[3].branch, put[3].sha], ["someone/fuyu-plugins", "plugins/v3/someone/fuyu-hello.json", "publish/someone-fuyu-hello-1.0.0", "publish/someone-fuyu-hello-1.0.0-blob"]);
  assert.deepEqual(JSON.parse(put[3].text).versions.map((entry) => entry.version), ["0.9.0", "1.0.0"]);
  const opened = github.calls.find(([name]) => name === "openPullRequest");
  assert.deepEqual([opened[1], opened[2].head, opened[2].base], ["TixXin/fuyu-plugins", "someone:publish/someone-fuyu-hello-1.0.0", "main"]);
  assert.match(opened[2].title, /^更新 你好 到 1\.0\.0 \/ Update Hello to 1\.0\.0$/);
});

test("it refuses what the market would not take: uncommitted changes, an unpushed commit, a failing check", async () => {
  const { dir, repo } = repository();
  writeFileSync(join(dir, "README.md"), "# Hello\n\nchanged\n");
  await assert.rejects(publish(dir, { privateKey, github: fakeGitHub() }), /changes that are not committed/);
  repo.commit("second");
  await assert.rejects(publish(dir, { privateKey, github: fakeGitHub({ pushed: false }), check: false }), /is not on GitHub in someone\/fuyu-hello; push it first/);
  editJson(join(dir, "package.json"), (pkg) => (pkg.name = "@fuyu/hello"));
  await assert.rejects(publish(dir, { privateKey, github: fakeGitHub(), check: false }), /official @fuyu plugins are listed by the maintainers/);
  editJson(join(dir, "package.json"), (pkg) => {
    pkg.name = "@someone/fuyu-hello";
    pkg.fuyu.slots = ["island.nowhere/v1"];
  });
  repo.commit("third");
  const failed = await publish(dir, { privateKey, github: fakeGitHub() });
  assert.equal(failed.ok, false);
  assert.ok(failed.checked.errors.some((issue) => issue.code === "unknown-slot"));
});

test("without gh it checks the push with git and writes the file for a manual pull request", async () => {
  const local = repository({ push: false });
  await assert.rejects(publish(local.dir, { privateKey, github: fakeGitHub({ available: false }), check: false }), /on no remote branch; push it first/);
  const { dir } = repository();
  const out = capture(dir);
  out.io.github = fakeGitHub({ available: false });
  out.io.env = { FUYU_PLUGIN_SIGNING_KEY: privateKey.export({ format: "pem", type: "pkcs8" }) };
  assert.equal(await run(["publish", "--no-check"], out.io), 0, out.stderr());
  assert.match(out.stderr(), /gh\) is not installed or not logged in.*\[publish:gh\]/);
  assert.match(out.stdout(), /wrote build[\\/]fuyu-hello\.json: put it at plugins\/v3\/someone\/fuyu-hello\.json in https:\/\/github\.com\/TixXin\/fuyu-plugins/);
  assert.equal(JSON.parse(readFileSync(join(dir, "build", "fuyu-hello.json"), "utf8")).name, "@someone/fuyu-hello");
});

test("the GitHub client goes through gh api, sends bodies on stdin and treats 404 as missing", async () => {
  const seen = [];
  const answers = {
    "api -X GET repos/o/r/contents/p.json?ref=main": { status: 0, stdout: JSON.stringify({ sha: "s1", content: Buffer.from("hi").toString("base64") }) },
    "api -X GET repos/o/r/contents/q.json?ref=main": { status: 1, stdout: "", stderr: "gh: Not Found (HTTP 404)" },
    "api -X POST repos/o/r/forks --input -": { status: 0, stdout: JSON.stringify({ full_name: "me/r" }) },
    "api -X POST repos/me/r/merge-upstream --input -": { status: 0, stdout: "{}" },
    "api -X PUT repos/me/r/contents/p.json --input -": { status: 0, stdout: "{}" },
    "pr create --repo o/r --base main --head me:b --title T --body-file -": { status: 0, stdout: "https://example.test/pull/1\n" },
  };
  const github = createGitHub((args, input) => {
    seen.push([args.join(" "), input]);
    return answers[args.join(" ")] ?? { status: 1, stdout: "", stderr: `unexpected ${args.join(" ")}` };
  });
  assert.deepEqual(github.readFile("o/r", "p.json"), { sha: "s1", text: "hi" });
  assert.equal(github.readFile("o/r", "q.json"), null);
  assert.equal(await github.fork("o/r"), "me/r");
  github.putFile("me/r", "p.json", { text: "x\n", message: "m", branch: "b", sha: "s1" });
  assert.deepEqual(JSON.parse(seen.at(-1)[1]), { message: "m", branch: "b", content: Buffer.from("x\n").toString("base64"), sha: "s1" });
  assert.equal(github.openPullRequest("o/r", { head: "me:b", base: "main", title: "T", body: "body" }), "https://example.test/pull/1");
  assert.equal(seen.at(-1)[1], "body");
});
