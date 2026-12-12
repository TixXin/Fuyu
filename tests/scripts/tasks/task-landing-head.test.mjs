import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { formatTask, placeholderTask } from "../../../scripts/tasks/taskFile.mjs";
import { ORPHAN_PLACEHOLDER_MS, orphanLines, orphanPlaceholders, tasksAt } from "../../../scripts/tasks/taskLanding.mjs";

const task = (status) => `---\nid: Z1\ntitle: t\nstatus: ${status}\n---\n\n## 说明\n\nx\n`;

test("the landing check reads task files from the pushed commit, not the shared work tree", () => {
  const root = mkdtempSync(path.join(os.tmpdir(), "task-landing-"));
  const git = (...args) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd: root, stdio: "pipe" });
  try {
    git("init", "-q");
    mkdirSync(path.join(root, "docs/tasks/Z"), { recursive: true });
    writeFileSync(path.join(root, "docs/tasks/Z/Z1.md"), task("进行中"));
    git("add", ".");
    git("commit", "-qm", "claim");
    writeFileSync(path.join(root, "docs/tasks/Z/Z1.md"), task("已完成"));
    const [found] = tasksAt(root, "HEAD", ["docs/tasks/Z/Z1.md", "docs/tasks/Z/gone.md"]);
    assert.equal(found.fields.status, "进行中");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("placeholders left by tasks id are reported once they sit uncommitted past the limit", () => {
  const root = mkdtempSync(path.join(os.tmpdir(), "task-orphans-"));
  const git = (...args) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd: root, stdio: "pipe" });
  const write = (id, text, ageMs) => {
    const file = path.join(root, "docs/tasks/Z", `${id}.md`);
    writeFileSync(file, text);
    const when = (Date.now() - ageMs) / 1000;
    utimesSync(file, when, when);
  };
  try {
    git("init", "-q");
    mkdirSync(path.join(root, "docs/tasks/Z"), { recursive: true });
    write("Z1", formatTask(placeholderTask("Z1")), ORPHAN_PLACEHOLDER_MS * 2);
    git("add", ".");
    git("commit", "-qm", "committed placeholder");
    write("Z2", formatTask(placeholderTask("Z2")), ORPHAN_PLACEHOLDER_MS * 2);
    write("Z3", formatTask(placeholderTask("Z3")), 60_000);
    write("Z4", task("待做"), ORPHAN_PLACEHOLDER_MS * 2);
    const orphans = orphanPlaceholders(root);
    assert.deepEqual(orphans.map((orphan) => orphan.id), ["Z2"]);
    assert.equal(orphans[0].file, "docs/tasks/Z/Z2.md");
    assert.match(orphanLines(orphans)[0], /Z2 是 4 小时前.*docs\/tasks\/Z\/Z2\.md/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
