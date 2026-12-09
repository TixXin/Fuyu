import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

import bridgeModule from "../bridge.js";

const { startBridge } = bridgeModule;

test("VS Code bridge probes and sends text silently without calling show and cleans up on stop", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-vscode-bridge-"));
  const sent = [];
  let shown = 0;
  const terminals = [
    {
      name: "pwsh",
      processId: Promise.resolve(101),
      sendText: (text, addNewLine) => sent.push({ name: "pwsh", text, addNewLine }),
      show: () => {
        shown += 1;
      },
    },
    {
      name: "claude-work",
      processId: Promise.resolve(202),
      sendText: (text, addNewLine) => sent.push({ name: "claude-work", text, addNewLine }),
      show: () => {
        shown += 1;
      },
    },
  ];

  const bridge = startBridge({ listTerminals: () => terminals, bridgesDir: dir, pid: 5555, appName: "VS Code" });
  try {
    const info = await bridge.ready;
    assert.ok(info.port > 0);
    assert.ok(existsSync(info.recordPath));
    const saved = JSON.parse(readFileSync(info.recordPath, "utf8"));
    assert.equal(saved.pid, 5555);
    assert.equal(saved.port, info.port);
    assert.equal(saved.bearer, info.bearer);

    const unauth = await fetch(`http://127.0.0.1:${info.port}/probe`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: "Bearer wrong" },
      body: JSON.stringify({ pids: [202] }),
    });
    assert.equal(unauth.status, 401);

    const probeResp = await fetch(`http://127.0.0.1:${info.port}/probe`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${info.bearer}` },
      body: JSON.stringify({ pids: [999, 202] }),
    });
    assert.equal(probeResp.status, 200);
    assert.deepEqual(await probeResp.json(), { matched: true, terminalName: "claude-work" });

    const sendResp = await fetch(`http://127.0.0.1:${info.port}/send-text`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${info.bearer}` },
      body: JSON.stringify({ pids: [202], text: "run unit tests", addNewLine: true }),
    });
    assert.equal(sendResp.status, 200);
    assert.deepEqual(await sendResp.json(), { ok: true, terminalName: "claude-work" });
    assert.equal(shown, 0);
    assert.deepEqual(sent, [{ name: "claude-work", text: "run unit tests", addNewLine: true }]);

    const missing = await fetch(`http://127.0.0.1:${info.port}/send-text`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${info.bearer}` },
      body: JSON.stringify({ pids: [999], text: "hello" }),
    });
    assert.equal(missing.status, 404);
  } finally {
    await bridge.stop();
    assert.equal(existsSync(bridge.recordPath), false);
    rmSync(dir, { recursive: true, force: true });
  }
});
