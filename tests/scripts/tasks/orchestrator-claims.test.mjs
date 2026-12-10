import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { readRemoteClaims } from "../../../scripts/orchestrator/claims.mjs";
import { getTask, openDb } from "../../../scripts/orchestrator/db.mjs";
import { inferKind, pickNextCandidate, syncRepoTasks } from "../../../scripts/orchestrator/scheduler.mjs";

const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-orchestrator-claims-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function cleanGitEnv() {
  const env = { ...process.env };
  for (const key of Object.keys(env)) {
    if (key.startsWith("GIT_")) delete env[key];
  }
  return env;
}

function git(cwd, args) {
  return execFileSync("git", args, {
    cwd,
    env: cleanGitEnv(),
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}

test("inferKind flags tasks requiring external accounts, M365, OBS, or real API keys as needs_user", () => {
  assert.equal(
    inferKind({ fields: { id: "C5b", title: "日历第二步：Microsoft 365 账户", scope: [] }, body: "" }),
    "needs_user",
  );
  assert.equal(
    inferKind({ fields: { id: "C204.9", title: "液态玻璃", scope: [] }, body: "要做：装 OBS 实测两种采集方式" }),
    "needs_user",
  );
  assert.equal(
    inferKind({ fields: { id: "D9", title: "补单测", scope: [] }, body: "需要配置真实 API Key 后验证" }),
    "needs_user",
  );
  assert.equal(
    inferKind({ fields: { id: "C99", title: "修复布局溢出", scope: ["src/desktop/ui/features/timer/"] }, body: "纯前端改动" }),
    "code",
  );
});

test("readRemoteClaims and syncRepoTasks skip tasks claimed on origin/main or unmerged origin/land PR branches", () => {
  const remote = path.join(scratch, "remote.git");
  const local = path.join(scratch, "local");
  const peer = path.join(scratch, "peer");
  mkdirSync(remote, { recursive: true });
  git(remote, ["init", "--bare", "-b", "main"]);

  git(scratch, ["clone", remote, local]);
  git(local, ["config", "user.name", "Tester"]);
  git(local, ["config", "user.email", "tester@example.com"]);
  mkdirSync(path.join(local, "docs", "tasks", "C"), { recursive: true });
  mkdirSync(path.join(local, "docs", "tasks", "0-archive", "C"), { recursive: true });
  writeFileSync(
    path.join(local, "docs", "tasks", "README.md"),
    "# 任务\n\n## 分组\n\n| 分组 | 名称 | 放什么 |\n|---|---|---|\n| C | 新功能 | 新功能 |\n",
  );
  writeFileSync(
    path.join(local, "docs", "tasks", "C", "C50.md"),
    "---\nid: C50\ntitle: 普通功能任务\nstatus: 待做\nscope: src/a/\n---\n",
  );
  writeFileSync(
    path.join(local, "docs", "tasks", "C", "C51.md"),
    "---\nid: C51\ntitle: 可自动派发任务\nstatus: 待做\nscope: src/b/\n---\n",
  );
  writeFileSync(
    path.join(local, "docs", "tasks", "C", "C52.md"),
    "---\nid: C52\ntitle: 需要登录账号的任务\nstatus: 待做\n---\n\n## 说明\n\n需要 Microsoft 账号登录验证。\n",
  );
  git(local, ["add", "."]);
  git(local, ["commit", "-m", "init tasks"]);
  git(local, ["push", "-u", "origin", "main"]);

  git(scratch, ["clone", remote, peer]);
  git(peer, ["config", "user.name", "Peer"]);
  git(peer, ["config", "user.email", "peer@example.com"]);
  git(peer, ["checkout", "-b", "land/TixXin/mac-batch"]);
  writeFileSync(
    path.join(peer, "docs", "tasks", "C", "C50.md"),
    "---\nid: C50\ntitle: 普通功能任务\nstatus: 进行中\nowner: mac-agy-3\nhost: mac\nscope: src/a/\n---\n",
  );
  git(peer, ["add", "docs/tasks/C/C50.md"]);
  git(peer, ["commit", "-m", "mac claims C50"]);
  git(peer, ["push", "origin", "land/TixXin/mac-batch"]);

  git(local, ["fetch", "origin"]);
  const claims = readRemoteClaims(local);
  assert.equal(claims.has("C50"), true);
  assert.equal(claims.has("C51"), false);

  const db = openDb(":memory:");
  try {
    syncRepoTasks(db, local);
    assert.equal(getTask(db, "C50").state, "claimed_externally");
    assert.equal(getTask(db, "C52").state, "needs_human");
    assert.equal(getTask(db, "C51").state, "queued");

    const picked = pickNextCandidate(db, { allowedPlatforms: ["any", "win"], allowRealDevice: false });
    assert.equal(picked.candidate.task_id, "C51");
  } finally {
    db.close();
  }
});
