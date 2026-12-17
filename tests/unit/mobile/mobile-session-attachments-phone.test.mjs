import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { basename } from "node:path";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { createHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import { createOutboxStore } from "../../../src/mobile/src/core/outboxPersistence.ts";
import {
  ATTACHMENT_DIRECT_MAX_BYTES,
  ATTACHMENT_MAX_COUNT,
  ATTACHMENT_RELAY_MAX_BYTES,
  attachmentByteLimit,
  attachmentErrorKey,
  canShowAttachmentEntry,
  computeScaledDimensions,
  isHeicAttachment,
  preparePickedAttachment,
  supportsSessionAttachments,
  uploadSessionAttachment,
  validateAttachmentsToAdd,
} from "../../../src/mobile/src/core/sessionAttachments.ts";
import { attachmentEn } from "../../../src/mobile/src/i18n/attachmentEn.ts";
import { attachmentZh } from "../../../src/mobile/src/i18n/attachmentZh.ts";
import { ANDROID_DISMISS_DELAY_MS, createModalHandoff, IOS_DISMISS_FALLBACK_MS } from "../../../src/mobile/src/ui/session/modalHandoff.ts";
import { primaryAction } from "../../../src/mobile/src/ui/session/primaryAction.ts";
import { createSentAttachmentStore, parseUserMessageAttachments } from "../../../src/mobile/src/ui/session/sentAttachments.ts";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();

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

test("attachment capability gating hides entry on old desktops and non-replyable sessions", () => {
  const newAbout = {
    methods: [
      "control.sendPrompt",
      "control.uploadStart",
      "control.uploadChunk",
      "control.uploadDone",
      "control.uploadCancel",
    ],
  };
  const oldAbout = { methods: ["control.sendPrompt"] };

  assert.equal(supportsSessionAttachments(newAbout), true);
  assert.equal(supportsSessionAttachments(oldAbout), false);
  assert.equal(supportsSessionAttachments(null), false);

  assert.equal(
    canShowAttachmentEntry({ online: true, demo: false, canCompose: true, legacyDisabled: false, about: newAbout }),
    true,
  );
  assert.equal(
    canShowAttachmentEntry({ online: true, demo: false, canCompose: false, legacyDisabled: false, about: newAbout }),
    false,
  );
  assert.equal(
    canShowAttachmentEntry({ online: true, demo: false, canCompose: true, legacyDisabled: true, about: newAbout }),
    false,
  );
  assert.equal(
    canShowAttachmentEntry({ online: true, demo: false, canCompose: true, legacyDisabled: false, about: oldAbout }),
    false,
  );
  assert.equal(
    canShowAttachmentEntry({ online: false, demo: false, canCompose: true, legacyDisabled: false, about: null, rememberedSupport: true }),
    true,
  );
  assert.equal(
    canShowAttachmentEntry({ online: false, demo: false, canCompose: true, legacyDisabled: false, about: null, rememberedSupport: false }),
    false,
  );
});

test("image scaling computes <= 2048 longest side and detects HEIC conversion", async () => {
  assert.deepEqual(computeScaledDimensions(4032, 3024), { width: 2048, height: 1536, scaled: true });
  assert.deepEqual(computeScaledDimensions(1000, 4000), { width: 512, height: 2048, scaled: true });
  assert.deepEqual(computeScaledDimensions(1920, 1080), { width: 1920, height: 1080, scaled: false });
  assert.equal(isHeicAttachment("image/heic", "IMG_1.HEIC", "file:///tmp/IMG_1.HEIC"), true);
  assert.equal(isHeicAttachment("", "IMG_2.heif", "file:///tmp/IMG_2.heif"), true);
  assert.equal(isHeicAttachment("image/jpeg", "a.jpg", "file:///tmp/a.jpg"), false);

  let resizeCalled = null;
  const prepared = await preparePickedAttachment(
    { id: "d1", uri: "file:///a.heic", name: "IMG_1.HEIC", bytes: 5_000_000, mime: "image/heic", kind: "image", width: 4032, height: 3024 },
    async (input) => {
      resizeCalled = input;
      return { uri: "file:///a.jpg", name: "IMG_1.jpg", mime: "image/jpeg", bytes: 600_000, width: 2048, height: 1536 };
    },
  );
  assert.equal(resizeCalled.maxSide, 2048);
  assert.equal(resizeCalled.convertToJpeg, true);
  assert.equal(prepared.mime, "image/jpeg");
  assert.equal(prepared.width, 2048);
});

test("validateAttachmentsToAdd enforces per-message count and per-link byte limits", () => {
  assert.equal(attachmentByteLimit("lan"), ATTACHMENT_DIRECT_MAX_BYTES);
  assert.equal(attachmentByteLimit("relay"), ATTACHMENT_RELAY_MAX_BYTES);

  const sample = (i, bytes = 100) => ({ id: `d${i}`, uri: `file:///f${i}`, name: `f${i}.png`, bytes, mime: "image/png", kind: "image" });
  const tooBig = validateAttachmentsToAdd([], [sample(1, ATTACHMENT_RELAY_MAX_BYTES + 1)], ATTACHMENT_RELAY_MAX_BYTES);
  assert.equal(tooBig.accepted.length, 0);
  assert.equal(tooBig.rejectedTooLarge?.name, "f1.png");

  const full = Array.from({ length: ATTACHMENT_MAX_COUNT }, (_, i) => sample(i));
  const overflow = validateAttachmentsToAdd(full, [sample(99)], ATTACHMENT_DIRECT_MAX_BYTES);
  assert.equal(overflow.accepted.length, 0);
  assert.equal(overflow.overflowed, true);

  assert.equal(primaryAction({ hasText: false, hasAttachments: true, working: false, canStop: false, canVoice: true, locked: false }), "send");
  assert.equal(primaryAction({ hasText: false, hasAttachments: true, working: true, canStop: true, canVoice: true, locked: false }), "queue");
  assert.equal(primaryAction({ hasText: false, hasAttachments: true, working: false, canStop: false, canVoice: true, locked: true }), "idle");
});

test("attachment i18n keys match between zh and en and cover every error code", () => {
  assert.deepEqual(Object.keys(attachmentZh).sort(), Object.keys(attachmentEn).sort());
  for (const code of ["TOO_LARGE", "QUOTA_EXCEEDED", "BUSY", "UNKNOWN_METHOD", "ATTACHMENT_EXPIRED", "LOCAL_FILE_MISSING", "TIMEOUT", "OTHER"]) {
    const key = attachmentErrorKey(code, "relay");
    if (key !== "filesOffline") {
      assert.equal(typeof attachmentZh[key], "string", `missing zh key ${key}`);
      assert.equal(typeof attachmentEn[key], "string", `missing en key ${key}`);
    }
  }
});

test("fake-desktop receives uploaded attachments, blocks traversal, supports offline outbox flush, and hides methods in old scenario", async (t) => {
  const identity = await createIdentity();
  const desktop = { id: "desk-att-fake-1", name: "Fake Att Mac" };
  const state = createState("normal", desktop.name);
  const events = {
    appended: () => undefined,
    closed: () => undefined,
    todos: () => undefined,
    clipboardCaptured: () => undefined,
    clipboardChanged: () => undefined,
  };
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: createHandlers(state, events),
  });
  const server = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1" });
  const port = await server.ready;
  const { token, expiresAt } = gateway.createPairingToken();
  const code = encodePairing({ desktop: { id: desktop.id, publicKey: identity.publicKey, name: desktop.name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });

  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const phone = new Connection();
  await phone.load();
  t.after(async () => {
    await phone.forget();
    await server.close();
  });
  assert.equal(await phone.pair(code), true);

  const about = await phone.rpc.request("desktop.about");
  assert.equal(supportsSessionAttachments(about), true);

  const imageBytes = Buffer.from("fake-jpeg-payload-123456");
  const filesByUri = new Map([["file:///staged/shot.jpg", imageBytes]]);
  const keys = new Map();
  let encRaw = null;
  const store = createOutboxStore({
    readEncrypted: async () => encRaw,
    writeEncrypted: async (v) => {
      encRaw = v;
    },
    deleteEncrypted: async () => {
      encRaw = null;
    },
    readLegacy: async () => null,
    deleteLegacy: async () => undefined,
    readKey: async (k) => keys.get(k) ?? null,
    writeKey: async (k, v) => {
      keys.set(k, v);
    },
    removeKey: async (k) => {
      keys.delete(k);
    },
  });

  let seq = 0;
  const cleaned = [];
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      if (!client) return null;
      return async (params, entry) => {
        const call = (method, p) => client.request(method, p);
        const refs = [];
        for (const att of entry.attachments ?? []) {
          const bytes = filesByUri.get(att.uri);
          const uploaded = await uploadSessionAttachment(
            call,
            { provider: entry.provider, sessionId: entry.sessionId },
            { name: att.name, bytes: bytes.length, read: async (offset, len) => bytes.subarray(offset, offset + len) },
            { mime: att.mime, kind: att.kind },
          );
          refs.push({ id: uploaded.id, name: uploaded.name });
        }
        return client.request("control.sendPrompt", { ...params, ...(refs.length ? { attachments: refs } : {}) });
      };
    },
    save: (entries) => store.write(entries),
    cleanup: (entries) => cleaned.push(...entries),
    newId: () => `att-msg-${++seq}`,
  });
  const stopSub = phone.subscribe(() => {
    if (phone.rpc) void outbox.flush();
  });
  t.after(stopSub);

  phone.setActive(false);
  phone.rpc.link.ws.close();
  await waitFor(() => phone.snapshot().state === "offline");

  await outbox.submit(
    { desktopId: desktop.id, provider: "claudeCode", sessionId: "s-need" },
    { text: "Fix this layout bug" },
    [{ id: "d-1", uri: "file:///staged/shot.jpg", name: "../../evil-shot.jpg", bytes: imageBytes.length, mime: "image/jpeg", kind: "image" }],
  );
  assert.equal(state.sentLog.length, 0, "stays queued while offline");
  assert.equal(typeof encRaw, "string");
  assert.equal(encRaw.includes("Fix this layout bug"), false, "queued text and attachments encrypted on disk");

  phone.setActive(true);
  await waitFor(() => outbox.entries().length === 0, 8000);
  assert.equal(state.attachmentsLog.length, 1);
  const landed = state.attachmentsLog[0];
  assert.equal(existsSync(landed.path), true);
  assert.equal(readFileSync(landed.path).equals(imageBytes), true);
  assert.equal(basename(landed.path).includes("evil-shot"), false, "disk filename is regenerated");
  assert.equal(state.sentLog.length, 1);
  assert.equal(state.sentLog[0].text, `Fix this layout bug\n\n${landed.path}`);
  assert.equal(cleaned.length, 1, "staged attachment cleanup runs after delivery");

  state.scenario = "no-permission";
  await assert.rejects(
    phone.rpc.request("control.uploadStart", { provider: "claudeCode", sessionId: "s-need", name: "a.jpg", bytes: 4 }),
    (error) => error.code === "DESKTOP_CONTROL_NOT_GRANTED",
  );

  state.scenario = "old";
  const oldAbout = await phone.rpc.request("desktop.about");
  assert.equal(supportsSessionAttachments(oldAbout), false);
  await assert.rejects(
    phone.rpc.request("control.uploadStart", { provider: "claudeCode", sessionId: "s-need", name: "a.jpg", bytes: 4 }),
    (error) => error.code === "UNKNOWN_METHOD",
  );
});

test("Q-97: modal handoff defers picker launch until iOS modal dismisses and fires at most once", () => {
  const ran = [];
  const timers = [];
  const cleared = [];
  const handoff = createModalHandoff({
    platform: "ios",
    onRun: (choice) => ran.push(choice),
    setTimer: (fn, ms) => {
      const id = timers.length + 1;
      timers.push({ id, fn, ms, active: true });
      return id;
    },
    clearTimer: (id) => {
      cleared.push(id);
      const entry = timers.find((item) => item.id === id);
      if (entry) entry.active = false;
    },
  });

  handoff.queue("file");
  assert.deepEqual(ran, [], "must not launch UIDocumentPicker synchronously while Modal is dismissing");
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, IOS_DISMISS_FALLBACK_MS);

  handoff.onDismiss();
  assert.deepEqual(ran, ["file"]);
  assert.deepEqual(cleared, [1]);

  handoff.onDismiss();
  timers[0].fn();
  assert.deepEqual(ran, ["file"], "duplicate dismiss or stale timer must not re-fire");

  handoff.queue("album");
  assert.equal(timers.length, 2);
  timers[1].fn();
  assert.deepEqual(ran, ["file", "album"], "fallback timer fires when reduced motion skips onDismiss");

  handoff.queue("camera");
  handoff.cancel();
  handoff.onDismiss();
  timers[2].fn();
  assert.deepEqual(ran, ["file", "album"], "cancel drops pending action on unmount or reopen");

  const androidRan = [];
  const androidTimers = [];
  const androidHandoff = createModalHandoff({
    platform: "android",
    onRun: (choice) => androidRan.push(choice),
    setTimer: (fn, ms) => {
      androidTimers.push({ fn, ms });
      return androidTimers.length;
    },
    clearTimer: () => undefined,
  });
  androidHandoff.queue("file");
  assert.deepEqual(androidRan, []);
  assert.equal(androidTimers[0].ms, ANDROID_DISMISS_DELAY_MS);
  androidTimers[0].fn();
  assert.deepEqual(androidRan, ["file"]);
});

test("Q-95: user message attachment parser strips desktop temp paths, keeps original name and thumbnail URI, and ignores regular paths", () => {
  const store = createSentAttachmentStore();
  const key = "desk-1:codex:s-ask";
  store.record(key, "look at this", [
    { id: "d1", uri: "file:///phone/cache/IMG_0012.JPG", name: "IMG_0012.JPG", bytes: 1024, mime: "image/jpeg", kind: "image" },
  ]);

  const fakePath = "/var/folders/7_/59rgx7m15zd6x7jfzfx1dddm0000gn/T/fuyu-fake-desktop-attachments/s-2bf7583daeea3b3c63407ecc9f82a979/1797488380487-79af923a898276a6.jpg";
  const parsed = parseUserMessageAttachments(`look at this\n\n${fakePath}`, store.list(key));
  assert.equal(parsed.text, "look at this");
  assert.deepEqual(parsed.attachments, [
    { name: "IMG_0012.JPG", kind: "image", previewUri: "file:///phone/cache/IMG_0012.JPG" },
  ]);

  const winRealPath = "C:\\Users\\demo\\AppData\\Roaming\\com.tixxin.fuyu\\plugins\\mobile-bridge\\session-attachments\\s-0123456789abcdef0123456789abcdef\\20261216-101900-79af923a898276a6.png";
  const coldRestart = parseUserMessageAttachments(winRealPath, []);
  assert.equal(coldRestart.text, "");
  assert.deepEqual(coldRestart.attachments, [
    { name: "20261216-101900-79af923a898276a6.png", kind: "image" },
  ]);

  const regular = parseUserMessageAttachments("看看 /Users/demo/fuyu/src/app.ts\n\n/Users/demo/Desktop/photo.jpg", store.list(key));
  assert.equal(regular.text, "看看 /Users/demo/fuyu/src/app.ts\n\n/Users/demo/Desktop/photo.jpg");
  assert.deepEqual(regular.attachments, []);

  store.dropDesktop("desk-1");
  assert.deepEqual(store.list(key), []);
});

test("two attachment-only messages in a row each keep their own name and thumbnail, whichever bubble renders first", () => {
  const dir = "/var/folders/aa/T/fuyu-fake-desktop-attachments/s-2bf7583daeea3b3c63407ecc9f82a979";
  const textLeaf = `${dir}/1797488380001-aaaaaaaaaaaaaaaa.txt`;
  const firstImage = `${dir}/1797488380002-bbbbbbbbbbbbbbbb.jpg`;
  const secondImage = `${dir}/1797488380003-cccccccccccccccc.jpg`;
  const olderImage = `${dir}/1797488370000-dddddddddddddddd.jpg`;
  const drafts = [
    { id: "d1", uri: "file:///phone/notes.txt", name: "notes.txt", bytes: 12, mime: "text/plain", kind: "file" },
    { id: "d2", uri: "file:///phone/IMG_0110.jpg", name: "IMG_0110.jpg", bytes: 1024, mime: "image/jpeg", kind: "image" },
    { id: "d3", uri: "file:///phone/IMG_0111.jpg", name: "IMG_0111.jpg", bytes: 1024, mime: "image/jpeg", kind: "image" },
  ];
  const names = (store, key, path) => parseUserMessageAttachments(path, store.list(key)).attachments.map((item) => item.name);

  for (const order of [[textLeaf, firstImage, secondImage, olderImage], [olderImage, secondImage, firstImage, textLeaf]]) {
    const store = createSentAttachmentStore();
    const key = "desk-1:codex:s-ask";
    for (const draft of drafts) store.record(key, "", [draft]);
    for (const path of order) names(store, key, path);
    assert.deepEqual(names(store, key, textLeaf), ["notes.txt"]);
    assert.deepEqual(names(store, key, firstImage), ["IMG_0110.jpg"]);
    assert.deepEqual(names(store, key, secondImage), ["IMG_0111.jpg"]);
    assert.deepEqual(names(store, key, olderImage), ["1797488370000-dddddddddddddddd.jpg"]);
  }
});
