import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { applyFakeGitCommand } from "../../../scripts/mobile/fake-desktop/git.mjs";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { createDemoClient } from "../../../src/mobile/src/core/demo/demoClient.ts";
import {
  blockedDiffCopyKeys,
  diffLinePrefix,
  formatBytesLabel,
  mergeGitDiffPage,
  normalizeGitDiff,
  normalizeGitStatus,
  shouldShowChangesEntry,
  splitFilePath,
  statusLabelKey,
  supportsGitChanges,
} from "../../../src/mobile/src/core/sessionGit.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-git-phone-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function git(cwd, args) {
  return execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: {
      ...process.env,
      GIT_AUTHOR_NAME: "Fuyu Test",
      GIT_AUTHOR_EMAIL: "test@fuyu.local",
      GIT_COMMITTER_NAME: "Fuyu Test",
      GIT_COMMITTER_EMAIL: "test@fuyu.local",
    },
  });
}

test("supportsGitChanges and shouldShowChangesEntry hide entry for old desktops, non-repos, and clean repos", () => {
  assert.equal(supportsGitChanges(null), false);
  assert.equal(supportsGitChanges({ methods: ["git.status"] }), false);
  assert.equal(supportsGitChanges({ methods: ["git.status", "git.diff"] }), true);

  const about = { methods: ["git.status", "git.diff"] };
  assert.equal(shouldShowChangesEntry(about, null), false);
  assert.equal(
    shouldShowChangesEntry(about, { provider: "claudeCode", sessionId: "s1", isGitRepo: false, files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 }),
    false,
  );
  assert.equal(
    shouldShowChangesEntry(about, { provider: "claudeCode", sessionId: "s1", isGitRepo: true, branch: "main", files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 }),
    false,
  );
  assert.equal(
    shouldShowChangesEntry(about, {
      provider: "claudeCode",
      sessionId: "s1",
      isGitRepo: true,
      branch: "main",
      files: [{ path: "a.ts", status: "modified", added: 3, removed: 1 }],
      totalFiles: 1,
      totalAdded: 3,
      totalRemoved: 1,
    }),
    true,
  );
  assert.equal(
    shouldShowChangesEntry({ methods: ["agents.sessions"] }, {
      provider: "claudeCode",
      sessionId: "s1",
      isGitRepo: true,
      branch: "main",
      files: [{ path: "a.ts", status: "modified", added: 3, removed: 1 }],
      totalFiles: 1,
      totalAdded: 3,
      totalRemoved: 1,
    }),
    false,
  );
});

test("normalizeGitStatus and normalizeGitDiff sanitize untrusted fields and merge paginated segments", () => {
  const status = normalizeGitStatus({
    provider: "claudeCode",
    sessionId: "s1",
    isGitRepo: true,
    branch: "feat/\u202etest",
    files: [
      { path: "src/\u0000app.ts", status: "modified", added: 5, removed: 2 },
      { path: "", status: "modified", added: 1, removed: 0 },
      { path: ".env", status: "untracked", added: 3, removed: 0, sensitive: true },
    ],
  });
  assert.ok(status);
  assert.equal(status.branch, "feat/test");
  assert.equal(status.files.length, 2);
  assert.equal(status.files[0].path, "src/app.ts");
  assert.equal(status.totalAdded, 8);
  assert.equal(status.totalRemoved, 2);

  const page1 = normalizeGitDiff({
    provider: "claudeCode",
    sessionId: "s1",
    path: "src/app.ts",
    lines: [
      { kind: "hunk", text: "@@ -1,2 +1,3 @@" },
      { kind: "add", text: "const a = 1;", newLine: 1 },
    ],
    cursor: 0,
    nextCursor: 2,
    hasMore: true,
    totalLines: 4,
  });
  const page2 = normalizeGitDiff({
    provider: "claudeCode",
    sessionId: "s1",
    path: "src/app.ts",
    lines: [
      { kind: "del", text: "const old = 0;", oldLine: 1 },
      { kind: "context", text: "export {};", oldLine: 2, newLine: 2 },
    ],
    cursor: 2,
    nextCursor: null,
    hasMore: false,
    totalLines: 4,
  });
  assert.ok(page1 && page2);
  const merged = mergeGitDiffPage(page1, page2);
  assert.equal(merged.lines.length, 4);
  assert.equal(merged.hasMore, false);
  assert.equal(merged.cursor, 0);
});

test("path splitting, diff prefixes, size labels, and status i18n keys cover every status", () => {
  assert.deepEqual(splitFilePath("src/mobile/app/session.tsx"), { name: "session.tsx", dir: "src/mobile/app" });
  assert.deepEqual(splitFilePath("README.md"), { name: "README.md", dir: "" });
  assert.equal(diffLinePrefix("add"), "+");
  assert.equal(diffLinePrefix("del"), "-");
  assert.equal(diffLinePrefix("context"), " ");
  assert.equal(diffLinePrefix("hunk"), "");
  assert.equal(formatBytesLabel(512), "512 B");
  assert.equal(formatBytesLabel(650 * 1024), "650 KB");
  assert.equal(formatBytesLabel(1.5 * 1024 * 1024), "1.5 MB");
  assert.equal(formatBytesLabel(undefined), null);

  for (const status of ["modified", "added", "deleted", "renamed", "copied", "untracked", "unmerged"]) {
    const key = statusLabelKey(status);
    assert.ok(zh[key], `zh missing ${key}`);
    assert.ok(en[key], `en missing ${key}`);
  }
});

test("Q-54 / Q-82: normalizeGitDiff and blockedDiffCopyKeys cover filtered, untracked-type, and symlink reasons in both zh and en", () => {
  for (const reason of ["filtered", "untracked-type", "symlink", "sensitive", "binary", "too-large", "not-changed", "not-repo", "not-found"]) {
    const diff = normalizeGitDiff({
      provider: "claudeCode",
      sessionId: "s1",
      path: "sample.dat",
      blocked: reason,
      lines: [],
      cursor: 0,
      nextCursor: null,
      hasMore: false,
      totalLines: 0,
    });
    assert.equal(diff?.blocked, reason, `normalizeGitDiff should keep blocked=${reason}`);
    const copy = blockedDiffCopyKeys(reason);
    assert.ok(copy, `missing copy keys for ${reason}`);
    assert.ok(zh[copy.titleKey], `zh missing ${copy.titleKey}`);
    assert.ok(en[copy.titleKey], `en missing ${copy.titleKey}`);
    assert.ok(zh[copy.bodyKey], `zh missing ${copy.bodyKey}`);
    assert.ok(en[copy.bodyKey], `en missing ${copy.bodyKey}`);
  }
});

test("DemoClient serves changed, clean, non-repo, sensitive, binary, oversized, and paginated diffs", async () => {
  const demo = createDemoClient({ lang: "zh" });
  try {
    const about = await demo.request("desktop.about");
    assert.equal(supportsGitChanges(about), true);

    const changed = await demo.request("git.status", { provider: "claudeCode", sessionId: "demo-need" });
    assert.equal(changed.isGitRepo, true);
    assert.ok(changed.files.length >= 5);

    const clean = await demo.request("git.status", { provider: "codex", sessionId: "demo-ask" });
    assert.equal(clean.isGitRepo, true);
    assert.equal(clean.totalFiles, 0);

    const nonRepo = await demo.request("git.status", { provider: "opencode", sessionId: "demo-done" });
    assert.equal(nonRepo.isGitRepo, false);

    const sensitive = await demo.request("git.diff", { provider: "claudeCode", sessionId: "demo-need", path: ".env.local" });
    assert.equal(sensitive.blocked, "sensitive");
    assert.deepEqual(sensitive.lines, []);

    const binary = await demo.request("git.diff", { provider: "claudeCode", sessionId: "demo-need", path: "assets/preview-sidebar.png" });
    assert.equal(binary.blocked, "binary");

    const huge = await demo.request("git.diff", { provider: "claudeCode", sessionId: "demo-need", path: "dist/bundle-report.json" });
    assert.equal(huge.blocked, "too-large");

    const page1 = await demo.request("git.diff", { provider: "claudeCode", sessionId: "demo-need", path: "src/layout/panel.test.ts", cursor: 0, maxLines: 100 });
    assert.equal(page1.lines.length, 100);
    assert.equal(page1.hasMore, true);
    const page2 = await demo.request("git.diff", { provider: "claudeCode", sessionId: "demo-need", path: "src/layout/panel.test.ts", cursor: page1.nextCursor, maxLines: 200 });
    assert.equal(page2.lines.length, 145);
    assert.equal(page2.hasMore, false);
  } finally {
    demo.close();
  }
});

test("fake-desktop disables git methods by default, enables via gitEnabled switch, and keeps them off in old scenario", async () => {
  const noopEvents = { appended: () => undefined, closed: () => undefined, todos: () => undefined };
  const normalState = createState("normal", "Fake Mac");
  const normal = createFakeHandlers(normalState, noopEvents);
  const defaultAbout = await normal["desktop.about"]({}, {});
  assert.equal(supportsGitChanges(defaultAbout), false);
  assert.equal(defaultAbout.methods.includes("git.status"), false);
  assert.equal(defaultAbout.methods.includes("git.diff"), false);
  await assert.rejects(() => normal["git.status"]({ provider: "claudeCode", sessionId: "s-need" }, {}), (err) => err.code === "UNKNOWN_METHOD");
  await assert.rejects(() => normal["git.diff"]({ provider: "claudeCode", sessionId: "s-need", path: "src/window/resize.rs" }, {}), (err) => err.code === "UNKNOWN_METHOD");

  assert.equal(applyFakeGitCommand(normalState, "on").ok, true);
  assert.equal(normalState.gitEnabled, true);
  const about = await normal["desktop.about"]({}, {});
  assert.equal(supportsGitChanges(about), true);

  const sNeed = await normal["git.status"]({ provider: "claudeCode", sessionId: "s-need" }, {});
  assert.equal(sNeed.isGitRepo, true);
  assert.equal(sNeed.branch, "feat/mobile-diff-view");
  assert.ok(sNeed.files.some((item) => item.sensitive));
  assert.ok(sNeed.files.some((item) => item.binary));
  assert.ok(sNeed.files.some((item) => item.tooLarge));

  const sDone = await normal["git.status"]({ provider: "opencode", sessionId: "s-done" }, {});
  assert.equal(sDone.isGitRepo, false);

  assert.equal(applyFakeGitCommand(normalState, "many").ok, true);
  const many = await normal["git.status"]({ provider: "claudeCode", sessionId: "s-need" }, {});
  assert.equal(many.truncated, true);
  assert.equal(many.files.length, 200);
  assert.equal(many.totalFiles, 205);

  assert.equal(applyFakeGitCommand(normalState, "off").ok, true);
  assert.equal(normalState.gitEnabled, false);
  const offAbout = await normal["desktop.about"]({}, {});
  assert.equal(supportsGitChanges(offAbout), false);
  assert.equal(applyFakeGitCommand(normalState, "bogus").ok, false);

  const oldState = createState("old", "Old Mac");
  oldState.gitEnabled = true;
  const oldHandlers = createFakeHandlers(oldState, noopEvents);
  const oldAbout = await oldHandlers["desktop.about"]({}, {});
  assert.equal(supportsGitChanges(oldAbout), false);
  await assert.rejects(() => oldHandlers["git.status"]({ provider: "claudeCode", sessionId: "s-need" }, {}), (err) => err.code === "UNKNOWN_METHOD");
});

test("mobile-bridge keeps git.status and git.diff unregistered and unadvertised while the changes view is switched off", async () => {
  const repo = join(scratch, "bridge-repo");
  mkdirSync(repo, { recursive: true });
  git(repo, ["init", "-b", "main"]);
  git(repo, ["config", "user.name", "Fuyu Test"]);
  git(repo, ["config", "user.email", "test@fuyu.local"]);
  writeFileSync(join(repo, "hello.ts"), "export const v = 1;\n", "utf8");
  git(repo, ["add", "."]);
  git(repo, ["commit", "-m", "init"]);
  writeFileSync(join(repo, "hello.ts"), "export const v = 2;\n", "utf8");

  const services = {
    agents: {
      sessions: async () => ({
        sessions: [{ key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", cwd: repo, remoteHost: null }],
        others: [],
      }),
      on: () => () => undefined,
    },
    transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    control: { capabilities: async () => ({}), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true }) },
    approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: () => () => undefined },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    system: { setKeepAwake: async () => ({}) },
    appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: () => () => undefined },
  };
  const handlers = createHandlers(
    services,
    new TranscriptFanout(services),
    () => ({ enabled: true, desktopName: "Mac", port: 47899, lan: true, discoverable: false, relayMode: "off", relayUrl: "", pushMode: "off", pushGatewayUrl: "", allowDesktopControl: false, keepAwake: false }),
    () => "Mac",
  );
  const about = await handlers["desktop.about"]({}, {});
  assert.equal(about.methods.includes("git.status"), false);
  assert.equal(about.methods.includes("git.diff"), false);
  assert.equal(handlers["git.status"], undefined);
  assert.equal(handlers["git.diff"], undefined);
});
