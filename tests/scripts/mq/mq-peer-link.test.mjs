import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { answerLine, parsePeer, readAnswer } from "../../../scripts/mq/peerLink.mjs";
import { noteTrouble, remakeCommand } from "../../../scripts/mq/peerReport.mjs";

test("peer addresses: ssh hosts, plain folders and Windows drives; odd folder names are refused before reaching a remote shell", () => {
  assert.equal(parsePeer(" "), null);
  assert.deepEqual(parsePeer("box:E:/Projects/app/"), { url: "box:E:/Projects/app/", host: "box", dir: "E:/Projects/app" });
  assert.equal(parsePeer("C:/work/app").host, null);
  assert.equal(parsePeer("/work/app").host, null);
  for (const bad of ["box:/a b", "box:/a;rm", "box:$(id)", "box:E:\\app"]) assert.ok(parsePeer(bad).error, bad);
});

test("the answer survives a remote shell that garbles non-ASCII output and prints other lines", () => {
  const answer = { ok: false, blocked: [{ file: "文档.md", why: "暂存区里有它的改动" }] };
  const line = answerLine(answer);
  assert.match(line, /^[\x20-\x7e]+$/);
  assert.deepEqual(readAnswer(`profile banner\r\n${line}\r\n`), answer);
  assert.equal(readAnswer("[mq] unknown command"), null);
});

test("trouble that lasts is announced once after its grace period, and again only after a long while", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "mq-peer-note-"));
  const hour = 60 * 60_000;
  const calls = [];
  const deps = (now) => ({ now, notifyUser: () => {}, wake: () => (calls.push(now), { ok: true, via: "test", tried: [] }) });
  const trouble = { key: "blocked", summary: "s", message: "m", graceMs: 2 * hour };
  try {
    for (const at of [0, 1, 2, 3, 7, 8]) noteTrouble(dir, trouble, deps(at * hour + 1));
    assert.deepEqual(calls, [2 * hour + 1, 8 * hour + 1]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("conflicts in generated files come with the command that rebuilds them", () => {
  for (const file of ["pnpm-lock.yaml", "src/desktop/tauri/Cargo.lock", "src/desktop/ui/windows/settings/searchIndex.json"]) assert.ok(remakeCommand(file), file);
  assert.equal(remakeCommand("src/app.ts"), null);
});
