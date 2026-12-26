import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { applyAutoSince } from "../../../scripts/build/settings-search-index.mjs";
import { channelProblems, darwinProblems, finishedIssues, parseTask, RELEASED_MARKER, releasedComment, shippedIssues } from "../../../scripts/release/after-release.mjs";
import { commandLine, quoteArg } from "../../../scripts/release/command-line.mjs";
import { baseTag, commitNotes, commitPlatform, downloadLinks, DRAFT_MARKER, draftNotes, isNewAppCommit, userFacingCommits } from "../../../scripts/release/notes-draft.mjs";
import { expiredSinceVersions, findSourceNextSince, parsePruneSinceVersion, pruneSinceText, pruneSourceSince, sourceNextSinceProblem, stampNextSince, stampSinceText } from "../../../scripts/release/since.mjs";
import { versionCommitProblem } from "../../../scripts/release/open-pr.mjs";
import { bumpProblem, readVersion, VERSION_FILES, writeVersion } from "../../../scripts/release/versions.mjs";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const BUMP_SCRIPT = path.join(REPO_ROOT, "scripts/release/bump.mjs");
const SINCE_SCRIPT = path.join(REPO_ROOT, "scripts/release/since.mjs");

function cleanGitEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_")));
}

test("the four version files of this repository agree and can be read", () => {
  const found = Object.entries(VERSION_FILES).map(([kind, path]) => readVersion(kind, readFileSync(path, "utf8")));
  assert.ok(found.every((version) => version && version === found[0]), found.join(", "));
});

test("setting a version changes only the version text", () => {
  const lock = "[[package]]\r\nname = \"fnv\"\r\nversion = \"1.0.7\"\r\n\r\n[[package]]\r\nname = \"fuyu\"\r\nversion = \"0.3.3\"\r\ndependencies = [\r\n";
  assert.equal(writeVersion("cargoLock", lock, "0.3.4-beta.1"), lock.replace('version = "0.3.3"', 'version = "0.3.4-beta.1"'));
  const toml = '[package]\nname = "fuyu"\nversion = "0.3.3"\n\n[dependencies]\nserde = { version = "1" }\n';
  assert.equal(writeVersion("cargo", toml, "0.3.4"), toml.replace('"0.3.3"', '"0.3.4"'));
  const json = '{\n  "name": "fly-island",\n  "version": "0.3.3",\n  "dependencies": { "x": "1.0.0" }\n}\n';
  assert.equal(writeVersion("package", json, "0.3.4"), json.replace("0.3.3", "0.3.4"));
  assert.throws(() => writeVersion("cargoLock", "[[package]]\nname = \"other\"\nversion = \"1\"\n", "0.3.4"));
});

test("the next version must be a version and newer than every release", () => {
  const tags = ["v0.3.2", "v0.3.3-beta.1", "v0.3.3", "sdk-v0.4.0"];
  assert.equal(bumpProblem("0.3.4", tags), null);
  assert.equal(bumpProblem("0.3.4-beta.1", tags), null);
  assert.match(bumpProblem("0.3.3", tags), /not newer/);
  assert.match(bumpProblem("0.3.3-beta.2", tags), /not newer/);
  assert.match(bumpProblem("v1", tags), /not a version/);
});

test("notes count from the last release, a final one from the last final one", () => {
  const tags = ["v0.3.2", "v0.3.3-beta.1", "v0.3.3-beta.2", "v0.3.3", "v0.3.4-beta.1"];
  assert.equal(baseTag("0.3.4-beta.2", tags), "v0.3.4-beta.1");
  assert.equal(baseTag("0.3.4", tags), "v0.3.3");
  assert.equal(baseTag("0.3.3", ["v0.3.2", "v0.3.3-beta.1"]), "v0.3.2");
  assert.equal(baseTag("0.1.0", []), null);
});

test("commits of the Rust rewrite stay out of the notes of the old app", () => {
  const left = ["feat(next): a", "fix(next/todos): b", "docs(rewrite): c", "docs(rust-rewrite)!: d"];
  const kept = ["feat(island): e", "fix(nextcloud): f", "feat: g", "merge: h next"];
  assert.deepEqual([...left, ...kept].filter((subject) => !isNewAppCommit({ subject })), kept);
});

test("the draft lists user-facing commits and carries the marker", () => {
  const commits = [
    { hash: "a1", subject: "feat(mail): links open" },
    { hash: "b2", subject: "fix: crash on start" },
    { hash: "c3", subject: "feat(tooling): task board" },
    { hash: "d4", subject: "docs(design): notes" },
    { hash: "e5", subject: "chore(release): 0.3.3" },
  ];
  assert.deepEqual(userFacingCommits(commits).map(({ hash }) => hash), ["a1", "b2"]);
  const beta = draftNotes("0.3.4-beta.2", "v0.3.4-beta.1", commits);
  assert.ok(beta.startsWith(DRAFT_MARKER) && beta.includes("这是 0.3.4 的第二个测试版") && beta.includes("the second beta of 0.3.4"));
  assert.ok(beta.includes("- a1 feat(mail): links open") && !beta.includes("task board"));
  const final = draftNotes("0.3.4", "v0.3.3", commits);
  assert.ok(final.includes("0.3.4 正式版，包含 v0.3.3 以来的全部改动") && final.includes("Fuyu_0.3.4_x64-setup.exe") && !final.includes("numeric"));
});

test("both halves of the notes open with links to the Windows and Mac installers", () => {
  const links = downloadLinks("0.3.4-beta.2");
  const base = "https://github.com/TixXin/fuyu/releases/download/v0.3.4-beta.2";
  assert.ok(links.zh.includes(`(${base}/Fuyu_0.3.4-beta.2_x64-setup.exe)`) && links.zh.includes(`(${base}/Fuyu_0.3.4-beta.2_aarch64.dmg)`));
  assert.ok(links.zh.includes(`(https://gh-proxy.org/${base}/Fuyu_0.3.4-beta.2_aarch64.dmg)`));
  assert.ok(links.en.includes(`(${base}/Fuyu_0.3.4-beta.2_x64-setup.exe)`) && !links.en.includes("gh-proxy"));
  const notes = draftNotes("0.3.4-beta.2", "v0.3.4-beta.1", []);
  assert.ok(notes.includes(`## 关于这个版本\n\n${links.zh}\n\n`) && notes.includes(`## About this release\n\n${links.en}\n\n`));
  assert.ok(!links.zh.includes("apps.microsoft.com") && !links.en.includes("apps.microsoft.com"));
  const stableLinks = downloadLinks("0.3.16");
  assert.ok(stableLinks.zh.includes("https://apps.microsoft.com/detail/9NBVDB94KX37"));
  assert.ok(stableLinks.en.includes("https://apps.microsoft.com/detail/9NBVDB94KX37"));
  const stableNotes = draftNotes("0.3.16", "v0.3.15", []);
  assert.ok(stableNotes.includes(`## 关于这个版本\n\n${stableLinks.zh}\n\n`) && stableNotes.includes(`## About this release\n\n${stableLinks.en}\n\n`));
});

test("a Windows-only release opens its notes with links that leave the Mac installer out", () => {
  const full = downloadLinks("0.3.4-beta.2");
  const windowsOnly = downloadLinks("0.3.4-beta.2", { mac: false });
  assert.ok(!windowsOnly.zh.includes(".dmg") && !windowsOnly.en.includes(".dmg"));
  assert.equal(windowsOnly.zh, full.zh.replace(/ · \[Mac[^\]]*\]\([^)]*\.dmg\)/g, ""));
  assert.equal(windowsOnly.en, full.en.replace(/ · \[Mac[^\]]*\)\]\([^)]*\.dmg\)/g, ""));
});

test("after a release both channels must offer what they should", () => {
  assert.deepEqual(channelProblems("0.3.4", { stable: "0.3.4", beta: "0.3.4" }), []);
  assert.deepEqual(channelProblems("0.3.4-beta.1", { stable: "0.3.3", beta: "0.3.4-beta.1" }), []);
  assert.equal(channelProblems("0.3.4", { stable: "0.3.3", beta: "0.3.4" }).length, 1);
  assert.equal(channelProblems("0.3.4-beta.1", { stable: "0.3.4-beta.1", beta: null }).length, 2);
});

test("a channel that offers this version must carry a Mac entry with a real signature", () => {
  const entry = { signature: "sig", url: "https://github.com/o/r/releases/download/v0.3.4/Fuyu_0.3.4_aarch64.app.tar.gz" };
  const good = { version: "0.3.4", platforms: { "darwin-aarch64": entry, "darwin-aarch64-app": entry } };
  assert.deepEqual(darwinProblems("0.3.4", { stable: good, beta: good }), []);
  assert.deepEqual(darwinProblems("0.3.4-beta.1", { stable: { version: "0.3.3", platforms: {} }, beta: { ...good, version: "0.3.4-beta.1", platforms: { "darwin-aarch64": { ...entry, url: entry.url.replaceAll("0.3.4", "0.3.4-beta.1") }, "darwin-aarch64-app": { ...entry, url: entry.url.replaceAll("0.3.4", "0.3.4-beta.1") } } } }), []);
  assert.equal(darwinProblems("0.3.4", { stable: { version: "0.3.4", platforms: {} }, beta: good }).length, 2);
  assert.equal(darwinProblems("0.3.4", { stable: good, beta: { ...good, platforms: { ...good.platforms, "darwin-aarch64": { ...entry, signature: "" } } } }).length, 1);
});

test("issues whose task has a commit in the release are told, once per release", () => {
  const task = parseTask("---\nid: D13\ntitle: x\nstatus: 已完成\nissue: 18\n---\n\n## 说明\n\ny\n\n## 提交\n\n- `fix(mail): links in a mail open again when clicked`\n- 88b47ae\n\n## 备注\n\n- `not a commit`\n");
  assert.deepEqual(task, { id: "D13", status: "已完成", issue: 18, keepOpen: false, commits: ["fix(mail): links in a mail open again when clicked", "88b47ae"] });
  assert.equal(parseTask("---\nid: D14\nstatus: 已完成\nissue: 19\nkeep-open: 等真机验证\n---\n").keepOpen, true);
  assert.equal(parseTask("---\nid: D15\nstatus: 已完成\nissue: 20\nkeep-open: false\n---\n").keepOpen, false);
  const other = { id: "C12", issue: 17, commits: ["feat(island): something else"] };
  const none = { id: "F1", issue: null, commits: ["fix(mail): links in a mail open again when clicked"] };
  const bySubject = shippedIssues([task, other, none], [{ hash: "ffff", subject: "fix(mail): links in a mail open again when clicked" }]);
  assert.deepEqual([...bySubject.keys()], [18]);
  const byHash = shippedIssues([{ ...task, commits: ["88b47ae"] }], [{ hash: "88b47ae0123", subject: "rebased: another subject" }]);
  assert.deepEqual([...byHash.keys()], [18]);
  const comment = releasedComment({ tag: "v0.3.4-beta.1", url: "https://example.com/r", tasks: [{ id: "D13", path: "docs/tasks/0-archive/D/D13.md" }], repo: "TixXin/fuyu" });
  assert.ok(comment.includes("测试版") && comment.includes("docs/tasks/0-archive/D/D13.md") && comment.trimEnd().endsWith(RELEASED_MARKER("v0.3.4-beta.1")));
});

test("an issue is finished only when all its tasks are done or dropped, one is done, and none is keep-open", () => {
  const t = (id, issue, status, keepOpen = false) => ({ id, issue, status, keepOpen, commits: [] });
  const finished = finishedIssues([
    t("A1", 1, "已完成"),
    t("A2", 1, "不做"),
    t("B1", 2, "已完成"),
    t("B2", 2, "进行中"),
    t("C1", 3, "不做"),
    t("D1", null, "已完成"),
    t("E1", 4, "已完成", true),
    t("F1", 5, "已完成"),
    t("F2", 5, "已完成", true),
  ]);
  assert.deepEqual([...finished], [1]);
});

test("commands go through the Windows shell as one quoted line", () => {
  assert.equal(commandLine("gh", ["release", "edit", "v0.3.4", "--latest=false"]), "gh release edit v0.3.4 --latest=false");
  assert.equal(quoteArg(".[].body"), '".[].body"');
  assert.equal(quoteArg("C:\\a folder\\notes.md"), '"C:\\a folder\\notes.md"');
  assert.throws(() => quoteArg('say "hi"'));
});

test("release notes drafts cover both systems and tag commits that change only one", () => {
  assert.equal(commitPlatform("feat(macos): screenshots on macOS"), "Mac");
  assert.equal(commitPlatform("fix(windows): taskbar button"), "Windows");
  assert.equal(commitPlatform("feat(clipboard): previews"), null);
  const notes = draftNotes("0.3.9-beta.1", "v0.3.8", [
    { hash: "a1", subject: "feat(macos): QQ unread counts" },
    { hash: "b2", subject: "feat(clipboard): previews" },
  ]);
  assert.ok(notes.includes("- a1 [Mac] feat(macos): QQ unread counts") && notes.includes("- b2 feat(clipboard): previews"));
  assert.ok(notes.includes("Fuyu_0.3.9-beta.1_x64-setup.exe") && notes.includes("Fuyu_0.3.9-beta.1_aarch64.dmg"));
  assert.ok(notes.includes("Mac 把新的 Fuyu 拖进「应用程序」") && notes.includes("已通过苹果公证") && notes.includes("notarized by Apple"));
  assert.ok(!notes.includes("仍要打开") && !notes.includes("Open Anyway"), "a notarized build no longer needs a manual approval");
});

test("Release note and Manual check lines in commit bodies seed the draft", () => {
  const commits = [
    { hash: "aaa1111", subject: "feat(island): widgets", body: "Body text.\nRelease note: **组件页**：展开后是一页小组件。\nRelease note (en): **Widget page**: the island opens on widgets.\nManual check: drag a widget on Windows" },
    { hash: "bbb2222", subject: "fix(ui): spacing", body: "No note here." },
  ];
  assert.deepEqual(commitNotes(commits), {
    zh: ["**组件页**：展开后是一页小组件。"],
    en: ["**Widget page**: the island opens on widgets."],
    checks: ["aaa1111 drag a widget on Windows"],
  });
  const notes = draftNotes("0.3.4-beta.2", "v0.3.4-beta.1", commits);
  assert.match(notes, /## 更新内容\n\n- \*\*组件页\*\*：展开后是一页小组件。/);
  assert.match(notes, /## What's New\n\n- \*\*Widget page\*\*/);
  assert.match(notes, /Manual checks the commits asked for[^\n]*\n- aaa1111 drag a widget on Windows/);
  assert.match(draftNotes("0.3.4-beta.2", "v0.3.4-beta.1", [commits[1]]), /## 更新内容\n\n-\n/);
});

test("release bumping updates since only in settings indices, never source files, while pruneSourceSince cleans source files separately", () => {
  assert.deepEqual(stampSinceText('<SettingsRow since="next" /><SettingsToggleRow since={"next"} /><SettingsRow since="0.3.13" />', "0.3.14"), {
    text: '<SettingsRow since="0.3.14" /><SettingsToggleRow since="0.3.14" /><SettingsRow since="0.3.13" />',
    count: 2,
  });
  assert.deepEqual(pruneSinceText('<SettingsRow title="Old" since="0.3.10" /><SettingsRow title="Keep" since="0.3.13" />', new Set(["0.3.10"])), {
    text: '<SettingsRow title="Old" /><SettingsRow title="Keep" since="0.3.13" />',
    count: 1,
  });
  assert.deepEqual(expiredSinceVersions(["0.3.10", "0.3.11", "0.3.12", "0.3.13", "0.3.14-beta.1", "0.3.14"], "0.3.14", 3), ["0.3.10", "0.3.11"]);
  assert.match(parsePruneSinceVersion([]).error, /Missing version/);
  assert.match(parsePruneSinceVersion(["not-a-version"]).error, /Invalid version/);
  assert.deepEqual(parsePruneSinceVersion(["v0.3.14-beta.2"]), { version: "0.3.14-beta.2" });

  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-since-"));
  try {
    mkdirSync(path.join(dir, "src/desktop/ui/windows/settings/sections"), { recursive: true });
    const demoPath = path.join(dir, "src/desktop/ui/windows/settings/sections/Demo.tsx");
    const demoInitial = '<SettingsRow title="A" since="next" /><SettingsRow title="Old" since="0.3.10" />\n';
    writeFileSync(demoPath, demoInitial);
    writeFileSync(
      path.join(dir, "src/desktop/ui/windows/settings/searchIndex.json"),
      JSON.stringify({
        version: 1,
        entries: [
          { page: "general", since: "next" },
          { page: "themeStyle", since: "next" },
          { page: "music", since: "0.3.13" },
          { page: "clipboard", since: "0.3.12" },
          { page: "shelf", since: "0.3.10" },
        ],
      }),
    );
    writeFileSync(
      path.join(dir, "src/desktop/ui/windows/settings/whatsNewIndex.json"),
      JSON.stringify({
        version: 1,
        entries: [
          { page: "general", since: "next" },
          { page: "themeStyle", since: "next" },
          { page: "music", since: "0.3.13" },
          { page: "clipboard", since: "0.3.12" },
          { page: "shelf", since: "0.3.10" },
        ],
      }),
    );
    const result = stampNextSince(dir, "0.3.14-beta.2");
    assert.equal(result.count, 2);
    assert.deepEqual(result.expired, ["0.3.10"]);
    assert.equal(result.prunedCount, 1);
    assert.deepEqual(result.files, ["src/desktop/ui/windows/settings/searchIndex.json", "src/desktop/ui/windows/settings/whatsNewIndex.json"]);
    assert.deepEqual(result.sourceFiles, ["src/desktop/ui/windows/settings/sections/Demo.tsx"]);
    assert.equal(readFileSync(demoPath, "utf8"), demoInitial);
    assert.equal(
      versionCommitProblem({
        subject: "chore(release): 0.3.14-beta.2",
        files: [...Object.values(VERSION_FILES), "docs/releases/v0.3.14-beta.2.md", ...result.files],
        version: "0.3.14-beta.2",
      }),
      null,
    );
    const searchAfter = JSON.parse(readFileSync(path.join(dir, "src/desktop/ui/windows/settings/searchIndex.json"), "utf8"));
    const whatsNewAfter = JSON.parse(readFileSync(path.join(dir, "src/desktop/ui/windows/settings/whatsNewIndex.json"), "utf8"));
    assert.equal(searchAfter.entries[0].since, "0.3.14-beta.2");
    assert.equal(searchAfter.entries[1].since, "0.3.14-beta.2");
    assert.equal(searchAfter.entries[4].since, undefined);
    assert.deepEqual(whatsNewAfter.entries.map((entry) => [entry.page, entry.since]), [
      ["general", "0.3.14-beta.2"],
      ["themeStyle", "0.3.14-beta.2"],
      ["music", "0.3.13"],
      ["clipboard", "0.3.12"],
    ]);

    const searchSnapshot = readFileSync(path.join(dir, "src/desktop/ui/windows/settings/searchIndex.json"), "utf8");
    assert.deepEqual(findSourceNextSince(dir), ["src/desktop/ui/windows/settings/sections/Demo.tsx"]);
    assert.match(sourceNextSinceProblem(dir, "0.3.14-beta.2"), /pnpm settings:prune-since 0\.3\.14-beta\.2/);
    const pruned = pruneSourceSince(dir, "0.3.14-beta.2");
    assert.deepEqual(pruned.files, ["src/desktop/ui/windows/settings/sections/Demo.tsx"]);
    assert.equal(pruned.stampedCount, 1);
    assert.equal(pruned.prunedCount, 1);
    assert.deepEqual(pruned.expired, ["0.3.10"]);
    const demoText = readFileSync(demoPath, "utf8");
    assert.match(demoText, /since="0\.3\.14-beta\.2"/);
    assert.doesNotMatch(demoText, /0\.3\.10/);
    assert.equal(sourceNextSinceProblem(dir, "0.3.14-beta.2"), null);
    assert.equal(readFileSync(path.join(dir, "src/desktop/ui/windows/settings/searchIndex.json"), "utf8"), searchSnapshot);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("release:version fails when source has explicit since=\"next\", requires explicit prune-since version, and keeps stamped version across settings:index", () => {
  const base = mkdtempSync(path.join(tmpdir(), "fuyu-bump-next-"));
  const originDir = path.join(base, "origin.git");
  const repoDir = path.join(base, "repo");
  const env = cleanGitEnv();
  const runGit = (cwd, args) => {
    const res = spawnSync("git", args, { cwd, env, encoding: "utf8", windowsHide: true });
    assert.equal(res.status, 0, `git ${args.join(" ")} failed: ${res.stderr}`);
  };
  try {
    mkdirSync(originDir, { recursive: true });
    mkdirSync(path.join(repoDir, "src/desktop/tauri"), { recursive: true });
    mkdirSync(path.join(repoDir, "src/desktop/ui/windows/settings/sections"), { recursive: true });
    mkdirSync(path.join(repoDir, "docs/releases"), { recursive: true });
    runGit(originDir, ["init", "--bare"]);
    runGit(repoDir, ["init"]);
    runGit(repoDir, ["config", "user.name", "tester"]);
    runGit(repoDir, ["config", "user.email", "tester@example.com"]);
    runGit(repoDir, ["config", "commit.gpgsign", "false"]);
    runGit(repoDir, ["remote", "add", "origin", originDir]);

    const pkgPath = path.join(repoDir, "package.json");
    const demoPath = path.join(repoDir, "src/desktop/ui/windows/settings/sections/Demo.tsx");
    const searchPath = path.join(repoDir, "src/desktop/ui/windows/settings/searchIndex.json");
    const whatsNewPath = path.join(repoDir, "src/desktop/ui/windows/settings/whatsNewIndex.json");
    writeFileSync(pkgPath, '{\n  "name": "fuyu",\n  "version": "0.3.13"\n}\n');
    writeFileSync(path.join(repoDir, "src/desktop/tauri/tauri.conf.json"), '{\n  "version": "0.3.13"\n}\n');
    writeFileSync(path.join(repoDir, "src/desktop/tauri/Cargo.toml"), '[package]\nname = "fuyu"\nversion = "0.3.13"\n');
    writeFileSync(path.join(repoDir, "src/desktop/tauri/Cargo.lock"), '[[package]]\nname = "fuyu"\nversion = "0.3.13"\n');
    writeFileSync(demoPath, '<SettingsRow title="New Row" since="next" />\n');
    const initialSearch = JSON.stringify({
      version: 1,
      entries: [{ page: "general", since: "next", "zh-CN": { group: "常规", title: "新选项" }, en: { group: "General", title: "New Row" } }],
    }, null, 2) + "\n";
    writeFileSync(searchPath, initialSearch);
    writeFileSync(whatsNewPath, initialSearch);
    runGit(repoDir, ["add", "."]);
    runGit(repoDir, ["commit", "-m", "chore: seed"]);
    runGit(repoDir, ["tag", "v0.3.13"]);
    runGit(repoDir, ["push", "origin", "HEAD", "--tags"]);

    const noVersionPrune = spawnSync(process.execPath, [SINCE_SCRIPT], { cwd: repoDir, env, encoding: "utf8", windowsHide: true });
    assert.notEqual(noVersionPrune.status, 0);
    assert.match(noVersionPrune.stderr, /Missing version/);

    const blocked = spawnSync(process.execPath, [BUMP_SCRIPT, "0.3.14-beta.2"], { cwd: repoDir, env, encoding: "utf8", windowsHide: true });
    assert.notEqual(blocked.status, 0);
    assert.match(blocked.stderr, /pnpm settings:prune-since 0\.3\.14-beta\.2/);
    assert.match(blocked.stderr, /chore\(settings\): stamp since="0\.3\.14-beta\.2"/);
    assert.equal(readVersion("package", readFileSync(pkgPath, "utf8")), "0.3.13");
    assert.equal(readFileSync(searchPath, "utf8"), initialSearch);

    const pruned = spawnSync(process.execPath, [SINCE_SCRIPT, "0.3.14-beta.2"], { cwd: repoDir, env, encoding: "utf8", windowsHide: true });
    assert.equal(pruned.status, 0, pruned.stderr);
    const stampedDemo = readFileSync(demoPath, "utf8");
    assert.match(stampedDemo, /since="0\.3\.14-beta\.2"/);
    assert.doesNotMatch(stampedDemo, /since="next"/);
    runGit(repoDir, ["add", "src/desktop/ui/windows/settings/sections/Demo.tsx"]);
    runGit(repoDir, ["commit", "-m", 'chore(settings): stamp since="0.3.14-beta.2"']);

    const bumped = spawnSync(process.execPath, [BUMP_SCRIPT, "0.3.14-beta.2"], { cwd: repoDir, env, encoding: "utf8", windowsHide: true });
    assert.equal(bumped.status, 0, bumped.stderr);
    assert.equal(readVersion("package", readFileSync(pkgPath, "utf8")), "0.3.14-beta.2");
    const searchDoc = JSON.parse(readFileSync(searchPath, "utf8"));
    assert.equal(searchDoc.entries[0].since, "0.3.14-beta.2");

    const explicitAfterStamp = stampedDemo.match(/since="([^"]+)"/)?.[1];
    const reindexed = applyAutoSince(
      [{ page: "general", since: explicitAfterStamp, "zh-CN": { group: "常规", title: "新选项" }, en: { group: "General", title: "New Row" } }],
      { baseEntries: searchDoc.entries, currentEntries: searchDoc.entries, currentVersion: "0.3.14-beta.2" },
    );
    assert.equal(reindexed.entries[0].since, "0.3.14-beta.2");
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});
