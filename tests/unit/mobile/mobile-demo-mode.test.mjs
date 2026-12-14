import assert from "node:assert/strict";
import { statSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const { createDemoClient, DEMO_DESKTOP_ID } = await import("../../../src/mobile/src/core/demo/index.ts");
const { Outbox } = await import("../../../src/mobile/src/core/outbox.ts");
const { readAllowed, readHistory, readPicture } = await import("../../../src/mobile/src/core/clipboardSurface.ts");
const { readActions, readRun, readShelf, readSystem, readTimers, readTrack } = await import("../../../src/mobile/src/core/computerData.ts");
const { readShot, readSnapshot, readStatus, readStop, readWindows, tierOf } = await import("../../../src/mobile/src/core/desktopView.ts");
const { fetchFile } = await import("../../../src/mobile/src/core/fileTransfer.ts");
const { effortChoices, permissionChoices } = await import("../../../src/mobile/src/core/promptOptions.ts");
const { BUILTINS, findSurface, readAllowedAfterRevoke, readAudit, readSurfaces } = await import("../../../src/mobile/src/core/surfaces.ts");
const { catchUp, fetchEarlier, supportsEarlierPaging } = await import("../../../src/mobile/src/core/transcriptSync.ts");
const { readDesktopAbout } = await import("../../../src/mobile/src/ui/computer/computerState.ts");
const { readSessionAllow } = await import("../../../src/mobile/src/ui/approvals/sessionAllow.ts");
const { interpretToolOutputAnswer, supportsToolOutputMethod } = await import("../../../src/mobile/src/ui/session/toolOutput.ts");
const { applyStreamEvent, isStreamEvent, reconcileStreamDraft } = await import("../../../src/mobile/src/ui/session/transcriptStream.ts");
const { parsePushTarget } = await import("../../../src/mobile/src/push/deepLink.ts");

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function deskRig(t, id, name) {
  const identity = await createIdentity();
  const desktop = { id, name };
  const calls = [];
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: {
      "desktop.about": () => ({ name, protocol: 1, methods: ["desktop.about", "agents.sessions"] }),
      "agents.sessions": () => {
        calls.push("agents.sessions");
        return { sessions: [] };
      },
      "control.sendPrompt": (params) => {
        calls.push(`prompt:${params.text}`);
        return { accepted: true };
      },
    },
  });
  const server = startDirectServer({ gateway, desktopId: id, host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: { id, publicKey: identity.publicKey, name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });
  };
  return { id, name, code, calls, gateway };
}

test("demo client responses satisfy every page parser in both zh and en", async () => {
  for (const lang of ["zh", "en"]) {
    const fixedNow = Date.now();
    const client = createDemoClient({ lang, now: () => fixedNow, streamStepMs: 5 });

    const aboutRaw = await client.request("desktop.about");
    const about = readDesktopAbout(aboutRaw);
    assert.ok(about);
    assert.equal(supportsEarlierPaging(aboutRaw), true);
    assert.equal(supportsToolOutputMethod(aboutRaw), true);

    const { sessions } = await client.request("agents.sessions");
    const lights = new Set(sessions.map((item) => item.light));
    for (const expected of ["needs", "yourTurn", "working", "done", "failed"]) {
      assert.equal(lights.has(expected), true, `${lang} missing light ${expected}`);
    }

    const tailReq = (params) => client.request("transcript.tail", params);
    const firstPage = await catchUp(tailReq, { provider: "claudeCode", sessionId: "demo-need" }, null);
    assert.equal(firstPage.hasMore, true);
    assert.equal(firstPage.messages.length, 8);
    const earlier = await fetchEarlier(tailReq, { provider: "claudeCode", sessionId: "demo-need" }, firstPage.messages);
    assert.equal(earlier.messages.length, 12);
    assert.equal(earlier.hasMore, false);
    for (const msg of [...earlier.messages, ...firstPage.messages]) {
      for (const block of msg.blocks) {
        if (block.kind === "text") {
          assert.equal(/更早记录 #|Earlier turn #/.test(block.text), false, `${lang} earlier transcript has numbered placeholder`);
        }
      }
    }

    const runPage = await catchUp(tailReq, { provider: "cursor", sessionId: "demo-run" }, null);
    assert.ok(runPage.messages.length >= 5);
    const runText = runPage.messages.map((m) => m.blocks.map((b) => (b.kind === "text" ? b.text : "")).join(" ")).join(" ");
    const needText = firstPage.messages.map((m) => m.blocks.map((b) => (b.kind === "text" ? b.text : "")).join(" ")).join(" ");
    assert.notEqual(runText, needText);
    assert.equal(runText.includes("SearchBar") || runText.includes("搜索框"), true);
    const searchOut = interpretToolOutputAnswer(
      await client.request("transcript.toolOutput", { provider: "cursor", sessionId: "demo-run", callId: "demo-search-test" }),
      "cursor",
      "lan",
    );
    assert.equal(searchOut.ok, true);

    const fullOutRaw = await client.request("transcript.toolOutput", { provider: "claudeCode", sessionId: "demo-need", callId: "demo-test-run" });
    const fullOut = interpretToolOutputAnswer(fullOutRaw, "claudeCode", "lan");
    assert.equal(fullOut.ok, true);

    const caps = await client.request("control.capabilities", { provider: "claudeCode", sessionId: "demo-need" });
    assert.equal(caps.canSendPrompt, true);
    assert.equal(caps.canInterrupt, true);
    assert.ok(effortChoices(caps).length >= 3);
    assert.ok(permissionChoices(caps).length >= 2);

    const { approvals } = await client.request("approvals.list");
    assert.equal(approvals.length, 3);
    const longCmd = approvals.find((item) => item.toolName === "Bash");
    const fileEdit = approvals.find((item) => item.toolName === "Edit");
    const question = approvals.find((item) => item.kind === "question");
    assert.ok(longCmd && String(longCmd.toolInput.command).split("\n").length >= 10);
    assert.ok(fileEdit && readSessionAllow(fileEdit.sessionAllow));
    assert.equal(question?.canDecide, false);

    const closedEvents = [];
    client.on("approvals.closed", (data) => closedEvents.push(data));
    await client.request("approvals.decide", { id: longCmd.id, decision: "allow" });
    await client.request("approvals.decide", { id: fileEdit.id, decision: "deny", message: "test" });
    const afterApprovals = await client.request("approvals.list");
    assert.equal(afterApprovals.approvals.length, 1);
    assert.equal(closedEvents.length, 2);
    const afterSessions = await client.request("agents.sessions");
    assert.equal(afterSessions.sessions.find((item) => item.sessionId === "demo-need")?.light, "done");

    const todosToday = await client.request("todos.list");
    assert.ok(todosToday.todos.length >= 3);
    const added = await client.request("todos.add", { title: "Demo task" });
    assert.equal(added.title, "Demo task");
    const toggled = await client.request("todos.update", { id: added.id, completed: true });
    assert.equal(toggled.completed, true);
    await client.request("todos.remove", { id: added.id });
    const afterTodos = await client.request("todos.list");
    assert.equal(afterTodos.todos.some((item) => item.id === added.id), false);

    const listed = await client.request("surfaces.list");
    const surfaces = readSurfaces(listed);
    assert.ok(findSurface(surfaces, BUILTINS.clipboard));
    assert.ok(findSurface(surfaces, BUILTINS.media));
    assert.ok(findSurface(surfaces, BUILTINS.system));
    assert.ok(findSurface(surfaces, BUILTINS.timers));
    assert.ok(findSurface(surfaces, BUILTINS.files));
    assert.ok(findSurface(surfaces, BUILTINS.actions));
    assert.ok(findSurface(surfaces, BUILTINS.desktop));
    assert.equal(readAllowed(listed)?.read, true);

    const clipHist = readHistory(await client.request("surfaces.call", { ...BUILTINS.clipboard, method: "history", params: { limit: 20 } }));
    assert.ok(clipHist.items.length >= 4);
    const pic = readPicture(await client.request("surfaces.call", { ...BUILTINS.clipboard, method: "image", params: { id: "demo-c3", size: "thumb" } }));
    assert.ok(pic);
    const pngHead = Buffer.from(pic.data, "base64").subarray(0, 8);
    assert.deepEqual([...pngHead], [137, 80, 78, 71, 13, 10, 26, 10]);

    const captured = [];
    client.on("surfaces.changed", (event) => captured.push(event));
    await client.request("surfaces.call", { ...BUILTINS.clipboard, method: "copyText", params: { text: "hello demo" } });
    assert.ok(captured.some((event) => event.event === "captured"));

    const track = readTrack(await client.request("surfaces.call", { ...BUILTINS.media, method: "nowPlaying" }));
    assert.equal(track?.playing, true);
    const paused = readTrack(await client.request("surfaces.call", { ...BUILTINS.media, method: "playPause" }));
    assert.equal(paused?.playing, false);

    const sys = readSystem(await client.request("surfaces.call", { ...BUILTINS.system, method: "setVolume", params: { value: 65 } }));
    assert.equal(sys?.volume, 65);

    const timerList = readTimers(await client.request("surfaces.call", { ...BUILTINS.timers, method: "list" }));
    assert.equal(timerList.length, 1);

    const shelf = readShelf(await client.request("surfaces.call", { ...BUILTINS.files, method: "list" }));
    assert.ok(shelf.length >= 3);
    for (const fileId of ["demo-f1", "demo-f2"]) {
      const listedFile = shelf.find((item) => item.id === fileId);
      assert.ok(listedFile);
      const chunks = [];
      const fetched = await fetchFile(
        (method, params) => client.request("surfaces.call", { ...BUILTINS.files, method, params }),
        fileId,
        async (name) => ({
          write: async (bytes) => void chunks.push(bytes),
          finish: async () => `demo://${name}`,
          abort: () => undefined,
        }),
      );
      assert.equal(fetched.bytes, listedFile.size, `${lang} ${fileId} listed size must match fetched bytes`);
      assert.ok(chunks.length > 0);
    }

    const actions = readActions(await client.request("surfaces.call", { ...BUILTINS.actions, method: "list" }));
    assert.ok(actions.length >= 2);
    const runLow = readRun(await client.request("surfaces.call", { ...BUILTINS.actions, method: "run", params: { id: "demo-a1" } }));
    assert.equal(runLow.state, "done");

    const dvStatus = readStatus(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "status" }), fixedNow);
    assert.equal(tierOf(dvStatus, null, fixedNow), "view");
    const dvWindows = readWindows(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "windows" }));
    assert.ok(dvWindows.length >= 3);
    const dvSnap = readSnapshot(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "snapshot", params: { windowId: 101 } }));
    assert.ok(dvSnap && dvSnap.nodes.length >= 3);
    for (const node of dvSnap.nodes) {
      assert.ok(node.box.x >= 0 && node.box.y >= 0 && node.box.x + node.box.w <= 1.01 && node.box.y + node.box.h <= 1.01);
    }
    const dvShot = readShot(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "capture", params: { windowId: 101 } }));
    assert.ok(dvShot && dvShot.uri.startsWith("data:image/png;base64,") && dvShot.width === 240 && dvShot.height === 310);
    const termSnap = readSnapshot(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "snapshot", params: { windowId: 102 } }));
    assert.ok(termSnap && termSnap.nodes.length >= 2);
    const termShot = readShot(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "capture", params: { windowId: 102 } }));
    assert.ok(termShot && termShot.uri.startsWith("data:image/png;base64,") && termShot.width === 300 && termShot.height === 190);
    assert.notEqual(dvShot.uri, termShot.uri);
    const stoppedUntil = readStop(await client.request("surfaces.call", { ...BUILTINS.desktop, method: "stop" }), fixedNow);
    assert.ok(stoppedUntil > fixedNow);

    const audit = readAudit(await client.request("surfaces.audit"));
    assert.ok(audit.length >= 2);
    const revoked = readAllowedAfterRevoke(await client.request("surfaces.revoke", { plugin: "builtin:actions", level: "control" }));
    assert.equal(revoked?.control, false);

    await assert.rejects(() => client.request("appearance.get"), (err) => err.code === "UNKNOWN_METHOD");
    await assert.rejects(() => client.request("push.register", {}), (err) => err.code === "UNKNOWN_METHOD");
    client.close();
  }
});

test("demo client streams replies chunk-by-chunk and stops cleanly on interrupt", async () => {
  const client = createDemoClient({ lang: "zh", streamStepMs: 8 });
  const events = [];
  const appended = [];
  client.on("transcript.stream", (data) => events.push(data));
  client.on("transcript.appended", (data) => appended.push(data));

  const res = await client.request("control.sendPrompt", { provider: "claudeCode", sessionId: "demo-done", text: "你好演示", clientId: "c-1" });
  assert.equal(res.accepted, true);
  assert.deepEqual(await client.request("control.sendPrompt", { provider: "claudeCode", sessionId: "demo-done", text: "你好演示", clientId: "c-1" }), { accepted: true });

  await waitFor(() => appended.length >= 2);
  let draft = null;
  for (const event of events) {
    assert.equal(isStreamEvent(event), true);
    draft = applyStreamEvent(draft, event, 2);
  }
  assert.ok(draft && draft.text.includes("你好演示"));
  const reconciled = reconcileStreamDraft(draft, appended.at(-1).messages);
  assert.equal(reconciled.draft, null);

  const stopClient = createDemoClient({ lang: "en", streamStepMs: 40 });
  const abortEvents = [];
  stopClient.on("transcript.stream", (data) => abortEvents.push(data));
  await stopClient.request("control.sendPrompt", { provider: "cursor", sessionId: "demo-run", text: "stop me", clientId: "c-2" });
  await waitFor(() => abortEvents.length >= 1);
  const interrupted = await stopClient.request("control.interrupt", { provider: "cursor", sessionId: "demo-run" });
  assert.equal(interrupted.stopped, true);
  assert.ok(abortEvents.some((event) => event.phase === "abort"));
  const { sessions } = await stopClient.request("agents.sessions");
  assert.equal(sessions.find((item) => item.sessionId === "demo-run")?.light, "done");

  client.close();
  stopClient.close();
});

test("entering and exiting demo disconnects real computers, leaves zero residue, and blocks deep links", async (t) => {
  const mac = await deskRig(t, "desk-real-001", "Real Studio");
  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const phone = new Connection();
  await phone.load();
  t.after(async () => {
    phone.exitDemo();
    await phone.forget();
  });

  assert.equal(await phone.pair(mac.code()), true);
  await waitFor(() => phone.snapshot().state === "online");
  const pairedBefore = secureStore.get("fuyu.paired.v2");
  assert.ok(pairedBefore && pairedBefore.includes("desk-real-001"));

  const outboxSaved = [];
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      return client ? (params) => client.request("control.sendPrompt", params) : null;
    },
    save: (entries) => outboxSaved.push(entries),
    newId: () => "demo-out-1",
    busy: () => true,
  });
  phone.onForget((id) => outbox.dropDesktop(id));

  phone.enterDemo("zh");
  assert.equal(phone.snapshot().demo, true);
  assert.equal(phone.snapshot().focusId, DEMO_DESKTOP_ID);
  assert.equal(phone.rpcFor("desk-real-001"), null);
  assert.ok(phone.rpcFor(DEMO_DESKTOP_ID));
  await waitFor(() => mac.gateway.activeSessions().length === 0);

  const callsBefore = mac.calls.length;
  await phone.rpc.request("agents.sessions");
  await outbox.submit({ desktopId: DEMO_DESKTOP_ID, provider: "claudeCode", sessionId: "demo-need" }, { text: "queued demo" });
  assert.equal(outbox.entries().length, 1);
  assert.equal(mac.calls.length, callsBefore);
  assert.equal(secureStore.get("fuyu.paired.v2"), pairedBefore);
  assert.equal(await phone.pair(mac.code()), false);

  phone.setDemoLang("en");
  assert.equal(phone.snapshot().paired?.desktop.name, "Sample Mac");

  phone.exitDemo();
  assert.equal(phone.snapshot().demo, false);
  assert.equal(phone.rpcFor(DEMO_DESKTOP_ID), null);
  assert.equal(outbox.entries().length, 0);
  assert.deepEqual(phone.snapshot().pendingUnpairIds, []);
  assert.equal(secureStore.get("fuyu.paired.v2"), pairedBefore);

  await waitFor(() => phone.snapshot().state === "online" && phone.snapshot().focusId === "desk-real-001");
  assert.deepEqual(
    JSON.parse(secureStore.get("fuyu.paired.v2")).map((item) => item.desktop.id),
    ["desk-real-001"],
  );
  await phone.rpcFor("desk-real-001").request("agents.sessions");
  assert.equal(mac.calls.length, callsBefore + 1);

  assert.equal(parsePushTarget({ desktopId: DEMO_DESKTOP_ID, screen: "approval", approvalId: "1" }), null);
  assert.equal(parsePushTarget({ desktopId: DEMO_DESKTOP_ID, screen: "session", provider: "claudeCode", sessionId: "demo-need" }), null);
});

test("demo fixture data stays well under the 60 KB budget", () => {
  const dir = path.resolve("src/mobile/src/core/demo");
  const bytes = statSync(path.join(dir, "fixturesZh.ts")).size + statSync(path.join(dir, "fixturesEn.ts")).size;
  assert.ok(bytes <= 60 * 1024, `demo fixtures size ${bytes} exceeds 60 KB`);
});
