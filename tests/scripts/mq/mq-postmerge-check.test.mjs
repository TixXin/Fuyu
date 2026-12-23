import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { render } from "../../../packages/plugin-cli/scripts/gen-preview-styles.mjs";
import { land } from "../../../scripts/mq/land.mjs";
import { landRequest } from "../../../scripts/mq/mq.mjs";
import { formatPostmergeReport, runPostmergeCheck } from "../../../scripts/mq/postmergeCheck.mjs";
import { STYLES_FILE } from "../../../scripts/mq/postmergeStyles.mjs";
import { verifyCommand } from "../../../scripts/mq/verify.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

function git(args, cwd) {
  return execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}

function writeRel(root, rel, content) {
  const full = path.join(root, rel);
  mkdirSync(path.dirname(full), { recursive: true });
  writeFileSync(full, content, "utf8");
}

function commitAll(cwd, message) {
  git(["add", "-A"], cwd);
  git(["commit", "-q", "-m", message], cwd);
  return git(["rev-parse", "--short", "HEAD"], cwd);
}

function makeTempRepo(initialFiles = {}) {
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-postmerge-test-")));
  const repo = path.join(root, "repo");
  mkdirSync(repo, { recursive: true });
  git(["init", "-q", "-b", "main"], repo);
  writeRel(repo, "README.md", "# Test\n");
  for (const [rel, content] of Object.entries(initialFiles)) writeRel(repo, rel, content);
  const baseSha = commitAll(repo, "init base");
  return { root, repo, baseSha, cleanup: () => rmSync(root, { recursive: true, force: true }) };
}

test("catches oversized source files and attributes the introducing commit", () => {
  const { repo, baseSha, cleanup } = makeTempRepo();
  try {
    writeRel(repo, "src/big.ts", Array.from({ length: 405 }, (_, i) => `export const v${i} = ${i};`).join("\n") + "\n");
    const badSha = commitAll(repo, "feat: add oversized module");
    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("size"));
    const item = res.problems.find((p) => p.check === "size" && p.file === "src/big.ts");
    assert.ok(item, "expected size problem for src/big.ts");
    assert.match(item.message, /405.*400/);
    assert.match(item.commit, new RegExp(`^${badSha} feat: add oversized module$`));
  } finally {
    cleanup();
  }
});

test("catches broken doc links both in changed markdown and in unchanged docs pointing to deleted targets", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "docs/tasks/D/D99.md": "# D99\n",
    "docs/guide.md": "See [D99](tasks/D/D99.md)\n",
  });
  try {
    rmSync(path.join(repo, "docs/tasks/D/D99.md"));
    writeRel(repo, "docs/tasks/0-archive/D/D99.md", "# D99\n");
    const archiveSha = commitAll(repo, "docs(tasks): archive D99");
    writeRel(repo, "docs/new-note.md", "Broken [missing](./nope.md)\n");
    const noteSha = commitAll(repo, "docs: add note with bad link");

    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("doc-links"));
    const archivedBreak = res.problems.find((p) => p.check === "doc-links" && p.file === "docs/guide.md");
    assert.ok(archivedBreak, "unchanged doc pointing to archived task must fail");
    assert.match(archivedBreak.commit, new RegExp(`^${archiveSha} docs\\(tasks\\): archive D99$`));
    const directBreak = res.problems.find((p) => p.check === "doc-links" && p.file === "docs/new-note.md");
    assert.ok(directBreak, "changed doc with broken link must fail");
    assert.match(directBreak.commit, new RegExp(`^${noteSha} docs: add note with bad link$`));
  } finally {
    cleanup();
  }
});

test("catches plugin CSS bare color and missing locale consumption on touched official plugins", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "plugins/v3/official/demo/package.json": JSON.stringify({
      name: "@fuyu/demo",
      fuyu: {
        displayName: { "zh-CN": "示例", en: "Demo" },
        description: { "zh-CN": "示例", en: "Demo" },
        client: { page: "src/page.tsx" },
      },
    }),
    "plugins/v3/official/demo/src/page.tsx": "export function Page({ ctx }) { return ctx.locale; }\n",
    "plugins/v3/official/demo/src/style.css": ".x { color: var(--fuyu-plugin-text); }\n",
  });
  try {
    writeRel(repo, "plugins/v3/official/demo/src/style.css", ".x { color: #ff0000; }\n");
    const sha = commitAll(repo, "style(demo): use bare hex color");
    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("plugins"));
    const item = res.problems.find((p) => p.check === "plugins" && p.file === "plugins/v3/official/demo/src/style.css");
    assert.ok(item, "expected plugins CSS failure");
    assert.match(item.message, /bare color literal/);
    assert.match(item.commit, new RegExp(`^${sha} style\\(demo\\): use bare hex color$`));
  } finally {
    cleanup();
  }
});

test("catches zh-CN and en i18n key mismatch and empty copy", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "src/desktop/ui/i18n/index.ts": `export const TRANSLATIONS = { "zh-CN": { app: { title: "浮屿" } }, en: { app: { title: "Fuyu" } } };\n`,
  });
  try {
    writeRel(
      repo,
      "src/desktop/ui/i18n/index.ts",
      `export const TRANSLATIONS = { "zh-CN": { app: { title: "浮屿", extra: "多出" } }, en: { app: { title: "  " } } };\n`,
    );
    const sha = commitAll(repo, "feat(i18n): add key without en translation");
    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("i18n"));
    assert.ok(res.problems.some((p) => p.check === "i18n" && p.message.includes("app.extra") && p.commit.startsWith(sha)));
    assert.ok(res.problems.some((p) => p.check === "i18n" && p.message.includes("app.title") && p.commit.startsWith(sha)));
  } finally {
    cleanup();
  }
});

test("catches new settings keys and fields missing from settings_whitelist.json", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "src/desktop/ui/lib/settings-backup/backup.ts": `export const BACKUP_KEYS = ["fuyu-settings"];\n`,
    "src/desktop/ui/lib/settings/settingsDefaults.ts": `export const DEFAULT_SETTINGS = { theme: "dark" };\n`,
    "src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json": JSON.stringify({
      keys: { "fuyu-settings": { fields: { theme: "sync" } } },
      optionalGroups: {},
    }),
  });
  try {
    writeRel(repo, "src/desktop/ui/lib/settings-backup/backup.ts", `export const BACKUP_KEYS = ["fuyu-settings", "fuyu-new-widget"];\n`);
    writeRel(repo, "src/desktop/ui/lib/settings/settingsDefaults.ts", `export const DEFAULT_SETTINGS = { theme: "dark", newFlag: true };\n`);
    const sha = commitAll(repo, "feat(settings): add new widget key and flag");
    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("settings-whitelist"));
    assert.ok(res.problems.some((p) => p.check === "settings-whitelist" && p.message.includes("fuyu-new-widget") && p.commit.startsWith(sha)));
    assert.ok(res.problems.some((p) => p.check === "settings-whitelist" && p.message.includes("fuyu-settings.newFlag") && p.commit.startsWith(sha)));
  } finally {
    cleanup();
  }
});

test("catches comctl32 v6-only Rust imports while ignoring comments and strings", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "src/desktop/tauri/src/win32/sample.rs": "pub fn ok() {}\n",
  });
  try {
    writeRel(
      repo,
      "src/desktop/tauri/src/win32/sample.rs",
      [
        "// GetWindowSubclass in comment is fine",
        "const NOTE: &str = \"LoadIconMetric in string is fine\";",
        "use windows::Win32::UI::Shell::GetWindowSubclass;",
        "pub fn bad() { let _ = GetWindowSubclass; }",
        "",
      ].join("\n"),
    );
    const sha = commitAll(repo, "fix(win32): accidentally call GetWindowSubclass");
    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("comctl32"));
    const hits = res.problems.filter((p) => p.check === "comctl32");
    assert.equal(hits.length, 2);
    assert.ok(hits.every((p) => p.file === "src/desktop/tauri/src/win32/sample.rs" && p.commit.startsWith(sha)));
    assert.match(hits[0].message, /:3\b.*GetWindowSubclass/);
    assert.match(hits[1].message, /:4\b.*GetWindowSubclass/);
  } finally {
    cleanup();
  }
});

test("mq:land stops before push when postmerge-check fails and proceeds with --skip-postmerge", async () => {
  assert.equal(landRequest(["--yes", "--skip-postmerge"]).options.skipPostmerge, true);
  assert.equal(landRequest(["--yes"]).options.skipPostmerge, false);

  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-land-postmerge-")));
  const remote = path.join(root, "remote.git");
  const app = path.join(root, "app");
  const savedCwd = process.cwd();
  const savedGit = Object.keys(process.env).filter((k) => k.startsWith("GIT_")).map((k) => [k, process.env[k]]);
  for (const [k] of savedGit) delete process.env[k];
  try {
    git(["init", "-q", "--bare", "-b", "main", remote], root);
    git(["clone", "-q", remote, app], root);
    writeRel(app, "README.md", "# App\n");
    commitAll(app, "init");
    git(["push", "-q", "origin", "main"], app);
    writeRel(app, "src/desktop/tauri/src/bad.rs", "use windows::Win32::UI::Shell::GetWindowSubclass;\n");
    commitAll(app, "feat: break comctl32");

    process.chdir(app);
    const calls = { pushed: 0, created: 0 };
    const fakeGh = {
      login: () => "tester",
      findPr: () => null,
      createPr: () => {
        calls.created += 1;
        return { number: 1, url: "https://example.invalid/pull/1" };
      },
      autoMerge: () => {},
      openPrHeads: () => [],
    };
    const fakeRemote = {
      remoteSha: () => null,
      pushLease: () => {
        calls.pushed += 1;
        return true;
      },
    };
    const fakeLock = () => ({ ok: true, release() {} });

    const originalError = console.error;
    const errors = [];
    console.error = (...args) => errors.push(args.join(" "));
    let blockedCode;
    try {
      blockedCode = await land({ github: fakeGh, git: fakeRemote, host: "pc", lock: fakeLock });
    } finally {
      console.error = originalError;
    }
    assert.equal(blockedCode, 1);
    assert.equal(calls.pushed, 0);
    assert.equal(calls.created, 0);
    assert.match(errors.join("\n"), /--skip-postmerge/);

    const skippedCode = await land({ github: fakeGh, git: fakeRemote, host: "pc", lock: fakeLock, skipPostmerge: true });
    assert.equal(skippedCode, 0);
    assert.equal(calls.pushed, 1);
    assert.equal(calls.created, 1);
  } finally {
    process.chdir(savedCwd);
    for (const [k, v] of savedGit) process.env[k] = v;
    rmSync(root, { recursive: true, force: true });
  }
});

test("formatPostmergeReport outputs concise pass and fail summaries", () => {
  assert.match(
    formatPostmergeReport({ ok: true, base: "origin/main", head: "HEAD", changedCount: 2, ran: ["size", "comctl32"], problems: [] }),
    /全部通过/,
  );
  const failed = formatPostmergeReport(
    { ok: false, base: "origin/main", head: "HEAD", changedCount: 1, ran: ["size"], problems: [{ check: "size", file: "src/a.ts", commit: "abc1234 feat: a", message: "行数 401 超过上限 400" }] },
    { forLand: true },
  );
  assert.match(failed, /\[size\] src\/a\.ts（提交：abc1234 feat: a）/);
  assert.match(failed, /--skip-postmerge/);
});

test("checks committed i18n snapshot even when unrelated files under src/ are dirty", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "src/desktop/ui/i18n/sections/demo.ts": `export const zhCN = { ok: "好" }; export const en = { ok: "OK" };\n`,
    "src/desktop/ui/i18n/index.ts": `import { en, zhCN } from "./sections/demo.ts"; export const TRANSLATIONS = { "zh-CN": { demo: zhCN }, en: { demo: en } };\n`,
    "src/desktop/ui/AGENTS.md": "# notes\n",
  });
  try {
    writeRel(repo, "src/desktop/ui/i18n/sections/demo.ts", `export const zhCN = { ok: "好", added: "新增" }; export const en = { ok: "OK", added: "Added" };\n`);
    commitAll(repo, "feat(i18n): add demo key");
    writeRel(repo, "src/desktop/ui/AGENTS.md", "# dirty change from another session\n");
    writeRel(repo, "src/desktop/ui/i18n/sections/demo.ts", `export const zhCN = { ok: "好", brokenDirty: "未提交" }; export const en = { ok: "OK" };\n`);

    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.equal(res.ok, true, `expected committed snapshot to pass, got: ${JSON.stringify(res.problems)}`);
    assert.ok(res.ran.includes("i18n"));
  } finally {
    cleanup();
  }
});

test("checks settings whitelist against a non-HEAD target revision via temporary checkout", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    "src/desktop/ui/lib/settings-backup/backup.ts": `export const BACKUP_KEYS = ["fuyu-settings"];\n`,
    "src/desktop/ui/lib/settings/settingsDefaults.ts": `export const DEFAULT_SETTINGS = { theme: "dark" };\n`,
    "src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json": JSON.stringify({
      keys: { "fuyu-settings": { fields: { theme: "sync" } } },
      optionalGroups: {},
    }),
  });
  try {
    writeRel(repo, "src/desktop/ui/lib/settings/settingsDefaults.ts", `export const DEFAULT_SETTINGS = { theme: "dark", missedInRev: true };\n`);
    const targetSha = commitAll(repo, "feat(settings): add flag without whitelist entry");
    writeRel(repo, "src/desktop/ui/lib/settings/settingsDefaults.ts", `export const DEFAULT_SETTINGS = { theme: "dark" };\n`);
    commitAll(repo, "fix(settings): remove missedInRev in later commit");

    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: targetSha });
    assert.equal(res.ok, false);
    assert.ok(res.ran.includes("settings-whitelist"));
    assert.ok(res.problems.some((p) => p.check === "settings-whitelist" && p.message.includes("fuyu-settings.missedInRev")));
  } finally {
    cleanup();
  }
});

test("loads TypeScript sources from a temporary checkout when the repo has node_modules", () => {
  const { repo, baseSha, cleanup } = makeTempRepo({
    ".gitignore": "node_modules/\n",
    "src/desktop/ui/i18n/index.ts": `import { title } from "demo-pkg"; export const TRANSLATIONS = { "zh-CN": { app: { title } }, en: { app: { title } } };\n`,
  });
  try {
    writeRel(repo, "node_modules/demo-pkg/package.json", JSON.stringify({ name: "demo-pkg", type: "module", exports: "./index.mjs" }));
    writeRel(repo, "node_modules/demo-pkg/index.mjs", `export const title = "Fuyu";\n`);
    writeRel(
      repo,
      "src/desktop/ui/i18n/index.ts",
      `import { title } from "demo-pkg"; const zh: Record<string, string> = { title, extra: "多出" }; export const TRANSLATIONS = { "zh-CN": { app: zh }, en: { app: { title } } };\n`,
    );
    commitAll(repo, "feat(i18n): add key without en translation");
    writeRel(repo, "src/desktop/ui/AGENTS.md", "# dirty change from another session\n");

    const res = runPostmergeCheck({ cwd: repo, base: baseSha, head: "HEAD" });
    assert.ok(res.ran.includes("i18n"));
    assert.deepEqual(
      res.problems.map((p) => p.message),
      ["缺失 en 翻译键：app.extra"],
    );
  } finally {
    cleanup();
  }
});

test("plugin page styles changed without regenerating the preview file are caught before verification", async (t) => {
  const css = "src/desktop/ui/features/plugin-kernel/PluginSlot.css";
  const saved = JSON.parse(readFileSync(path.join(ROOT, STYLES_FILE), "utf8"));
  const dir = realpathSync(mkdtempSync(path.join(tmpdir(), "postmerge-styles-")));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  git(["init", "-q", "-b", "main"], dir);
  for (const file of saved.sources) writeRel(dir, file, readFileSync(path.join(ROOT, file), "utf8"));
  writeRel(dir, STYLES_FILE, readFileSync(path.join(ROOT, STYLES_FILE), "utf8"));
  const base = commitAll(dir, "base");
  writeRel(dir, css, `${readFileSync(path.join(ROOT, css), "utf8")}\n.plugin-slot__late { color: red; }\n`);
  commitAll(dir, "style: change the slot");
  const stale = runPostmergeCheck({ cwd: dir, base, head: "HEAD" });
  assert.deepEqual(stale.problems.map(({ check, file }) => [check, file]), [["app-styles", css]]);
  writeRel(dir, STYLES_FILE, render((file) => readFileSync(path.join(dir, file), "utf8")));
  commitAll(dir, "chore: regenerate");
  assert.equal(runPostmergeCheck({ cwd: dir, base, head: "HEAD" }).ok, true);
});

test("a failed mechanical check stops mq:verify before it queues", async () => {
  const head = git(["rev-parse", "HEAD"], ROOT);
  const failing = () => ({ ok: false, base: "origin/main", head, changedCount: 1, ran: ["size"], problems: [{ check: "size", file: "a.mjs", commit: "x", message: "行数 403 超过上限 400" }] });
  assert.equal(await verifyCommand([head], { postmergeCheck: failing }), 1);
});
