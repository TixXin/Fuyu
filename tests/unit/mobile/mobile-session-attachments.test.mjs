import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve, sep } from "node:path";
import { after, test } from "node:test";
import { toBase64Url } from "../../../packages/mobile-client/src/index.mjs";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import {
  ATTACHMENT_DIRECT_BYTES,
  ATTACHMENT_MAX_PER_PROMPT,
  ATTACHMENT_RELAY_BYTES,
  ATTACHMENT_TTL_MS,
  composePromptWithAttachments,
  safeDisplayName,
  safeExtension,
  SessionAttachmentStore,
} from "../../../plugins/v3/official/mobile-bridge/src/sessionAttachments.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-session-att-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function callerOf(deviceId = "phone-a", link = "lan") {
  return { deviceId, session: { link: { kind: link } } };
}

async function uploadOne(store, { provider = "claudeCode", sessionId = "s-1", name, bytes, mime = "image/jpeg", kind = "image" }, caller = callerOf()) {
  const start = await store.start({ provider, sessionId, name, bytes: bytes.length, mime, kind }, caller);
  for (let index = 0; index < start.chunks; index += 1) {
    const offset = index * start.chunkBytes;
    const slice = bytes.subarray(offset, Math.min(bytes.length, offset + start.chunkBytes));
    await store.chunk({ upload: start.upload, index, data: toBase64Url(slice) }, caller);
  }
  return store.done({ upload: start.upload }, caller);
}

test("regenerates disk filenames and blocks path traversal, control chars, reserved names, and overlong names", async () => {
  const root = mkdtempSync(join(scratch, "safe-"));
  const store = new SessionAttachmentStore(root);
  const payload = Buffer.from("hello-attachment-bytes");

  const hostileNames = [
    "../../../etc/passwd",
    "..\\..\\Windows\\System32\\cmd.exe",
    "dir/sub/photo\u0000evil.jpg",
    "CON.txt",
    `${"a".repeat(240)}.png`,
    "weird.ext with spaces/../../x.pdf",
    "bad.toolongextensionname",
  ];

  const savedPaths = [];
  for (const hostile of hostileNames) {
    const result = await uploadOne(store, { name: hostile, bytes: payload, mime: "application/octet-stream", kind: "file" });
    assert.equal(typeof result.attachment.id, "string");
    assert.ok(result.attachment.name.length <= 120, `display name too long: ${result.attachment.name.length}`);
    assert.equal(result.attachment.name.includes(".."), false);
    assert.equal(result.attachment.name.includes("/"), false);
    assert.equal(result.attachment.name.includes("\\"), false);
    assert.equal(/[\u0000-\u001f\u007f]/.test(result.attachment.name), false);

    const resolved = store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-1" }, [{ id: result.attachment.id }]);
    assert.equal(resolved.length, 1);
    const full = resolve(resolved[0].path);
    assert.ok(full.startsWith(`${resolve(root)}${sep}`), `path escaped root: ${full}`);
    const base = basename(full);
    assert.match(base, /^\d{8}-\d{6}-[0-9a-f]{16}(\.[a-z0-9]{1,10})?$/);
    assert.equal(readFileSync(full).equals(payload), true);
    savedPaths.push(full);
  }

  assert.equal(new Set(savedPaths).size, hostileNames.length, "every uploaded file gets a unique generated name");
  assert.equal(safeExtension("../../../etc/passwd"), ".bin");
  assert.equal(safeExtension("photo.HEIC"), ".heic");
  assert.equal(safeExtension("archive.tar.gz"), ".bin");
  assert.equal(safeExtension("bad.a/b"), ".bin");
  assert.equal(safeDisplayName(`${"x".repeat(200)}.txt`).length <= 120, true);
  assert.equal(safeDisplayName("../../secret.txt"), "secret.txt");
});

test("Q-55: allowlists safe image, pdf, and text extensions and rewrites all others to .bin", async () => {
  const root = mkdtempSync(join(scratch, "ext-whitelist-"));
  const store = new SessionAttachmentStore(root);
  const payload = Buffer.from("sample");

  for (const [name, expected] of [
    ["photo.PNG", ".png"],
    ["pic.jpg", ".jpg"],
    ["pic.jpeg", ".jpeg"],
    ["anim.gif", ".gif"],
    ["img.webp", ".webp"],
    ["live.heic", ".heic"],
    ["doc.pdf", ".pdf"],
    ["readme.md", ".md"],
    ["notes.txt", ".txt"],
    ["trace.log", ".log"],
    ["table.csv", ".csv"],
    ["config.json", ".json"],
    ["settings.yaml", ".yaml"],
    ["fix.patch", ".patch"],
  ]) {
    assert.equal(safeExtension(name), expected, `allowlisted extension for ${name}`);
  }

  for (const dangerous of [
    "cmd.exe",
    "install.bat",
    "script.ps1",
    "shortcut.lnk",
    "run.cmd",
    "macro.vbs",
    "shell.sh",
    "bundle.js",
    "xss.svg",
    "page.html",
    "archive.zip",
    "noext",
    "weird.toolongext123",
  ]) {
    assert.equal(safeExtension(dangerous), ".bin", `non-allowlisted ${dangerous} must become .bin`);
    assert.equal(safeExtension(dangerous, "image/png"), dangerous === "noext" ? ".png" : ".bin", `mime fallback for ${dangerous}`);
    const uploaded = await uploadOne(store, { name: dangerous, bytes: payload, mime: "application/octet-stream", kind: "file" });
    const [resolved] = store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-1" }, [{ id: uploaded.attachment.id }]);
    assert.equal(resolved.path.endsWith(".bin"), true, `disk file for ${dangerous} must end with .bin, got ${resolved.path}`);
  }
});

test("rejects invalid sessionId with traversal characters", async () => {
  const root = mkdtempSync(join(scratch, "bad-session-"));
  const store = new SessionAttachmentStore(root);
  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "../escape", name: "a.txt", bytes: 4 }, callerOf()),
    (error) => error.code === "BAD_PARAMS",
  );
  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "a/b", name: "a.txt", bytes: 4 }, callerOf()),
    (error) => error.code === "BAD_PARAMS",
  );
});

test("enforces device and session ownership boundaries across upload and prompt resolution", async () => {
  const root = mkdtempSync(join(scratch, "owner-"));
  const store = new SessionAttachmentStore(root);
  const bytes = Buffer.from("private screenshot");

  const start = await store.start({ provider: "claudeCode", sessionId: "s-one", name: "shot.png", bytes: bytes.length, mime: "image/png", kind: "image" }, callerOf("phone-a"));
  assert.throws(
    () => store.chunk({ upload: start.upload, index: 0, data: toBase64Url(bytes) }, callerOf("phone-b")),
    (error) => error.code === "NOT_FOUND",
  );
  store.chunk({ upload: start.upload, index: 0, data: toBase64Url(bytes) }, callerOf("phone-a"));
  assert.throws(() => store.done({ upload: start.upload }, callerOf("phone-b")), (error) => error.code === "NOT_FOUND");
  const { attachment } = store.done({ upload: start.upload }, callerOf("phone-a"));

  assert.throws(
    () => store.resolveForPrompt("phone-b", { provider: "claudeCode", sessionId: "s-one" }, [{ id: attachment.id }]),
    (error) => error.code === "ATTACHMENT_NOT_FOUND",
  );
  assert.throws(
    () => store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-two" }, [{ id: attachment.id }]),
    (error) => error.code === "ATTACHMENT_NOT_FOUND",
  );

  const ok = store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-one" }, [{ id: attachment.id }]);
  assert.equal(ok.length, 1);
  assert.equal(ok[0].id, attachment.id);
});

test("enforces per-link file limits, per-prompt count limit, session/total quotas, and 24h TTL cleanup", async () => {
  let clock = 1_734_200_000_000;
  const root = mkdtempSync(join(scratch, "quota-"));
  const store = new SessionAttachmentStore(root, {
    now: () => clock,
    maxSessionBytes: 4096,
    maxTotalBytes: 6144,
    activeGraceMs: 60_000,
  });

  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "s-1", name: "huge.bin", bytes: ATTACHMENT_DIRECT_BYTES + 1 }, callerOf("phone-a", "lan")),
    (error) => error.code === "TOO_LARGE",
  );
  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "s-1", name: "relay-big.bin", bytes: ATTACHMENT_RELAY_BYTES + 1 }, callerOf("phone-a", "relay")),
    (error) => error.code === "TOO_LARGE",
  );

  const first = await uploadOne(store, { sessionId: "s-1", name: "a.bin", bytes: randomBytes(3000), kind: "file" });
  const firstPath = store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-1" }, [{ id: first.attachment.id }])[0].path;

  await assert.rejects(
    store.start({ provider: "claudeCode", sessionId: "s-1", name: "b.bin", bytes: 2000 }, callerOf("phone-a", "lan")),
    (error) => error.code === "QUOTA_EXCEEDED",
  );

  clock += 120_000;
  utimesSync(firstPath, new Date(clock - 120_000), new Date(clock - 120_000));
  const second = await uploadOne(store, { sessionId: "s-1", name: "b.bin", bytes: randomBytes(2000), kind: "file" });
  assert.equal(existsSync(firstPath), false, "older inactive file is evicted to make room");

  const secondPath = store.resolveForPrompt("phone-a", { provider: "claudeCode", sessionId: "s-1" }, [{ id: second.attachment.id }])[0].path;
  clock += ATTACHMENT_TTL_MS + 1000;
  utimesSync(secondPath, new Date(clock - ATTACHMENT_TTL_MS - 1000), new Date(clock - ATTACHMENT_TTL_MS - 1000));
  store.sweep();
  assert.equal(existsSync(secondPath), false, "expired attachment removed on sweep");
  assert.equal(readdirSync(root).length, 0, "empty session directories cleaned up");
});

test("cleans up stale .part files on startup and cancel", async () => {
  const root = mkdtempSync(join(scratch, "parts-"));
  const stalePart = join(root, ".part-orphan");
  writeFileSync(stalePart, "partial");

  const store = new SessionAttachmentStore(root);
  assert.equal(existsSync(stalePart), false);

  const start = await store.start({ provider: "claudeCode", sessionId: "s-1", name: "cancel.png", bytes: 100 }, callerOf("phone-a"));
  store.cancel({ upload: start.upload }, callerOf("phone-a"));
  const subdirs = readdirSync(root);
  for (const dir of subdirs) {
    const files = readdirSync(join(root, dir));
    assert.equal(files.some((name) => name.startsWith(".part-")), false);
  }
});

test("handlers wire upload methods and append desktop paths into control.sendPrompt", async () => {
  const root = mkdtempSync(join(scratch, "handlers-"));
  const store = new SessionAttachmentStore(root);
  const sentPrompts = [];
  const services = {
    agents: { sessions: async () => ({ sessions: [{ provider: "claudeCode", sessionId: "s-1" }], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({ messages: [] }), toolOutput: async () => ({ found: false }), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    control: {
      capabilities: async () => ({ canSendPrompt: true, bringsToFront: false }),
      sendPrompt: async (params) => {
        sentPrompts.push(params);
        return { accepted: true };
      },
      interrupt: async () => ({ stopped: true }),
    },
    approvals: { list: async () => ({ approvals: [] }), decide: async () => ({ accepted: true }), on: () => () => undefined },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    context: { on: () => () => undefined },
    system: { setKeepAwake: async () => undefined },
    appearance: { get: async () => ({}), on: () => () => undefined },
  };
  const fanout = new TranscriptFanout(services);
  const handlers = createHandlers(services, fanout, () => ({ ...DEFAULT_CONFIG, allowDesktopControl: true }), () => "Test Mac", {}, {}, store);

  const about = await handlers["desktop.about"]({}, callerOf("phone-a"));
  assert.ok(about.methods.includes("control.uploadStart"));
  assert.ok(about.methods.includes("control.uploadChunk"));
  assert.ok(about.methods.includes("control.uploadDone"));
  assert.ok(about.methods.includes("control.uploadCancel"));
  assert.ok(about.features.includes("control.attachments"));

  const fileA = Buffer.from("first-image");
  const s1 = await handlers["control.uploadStart"]({ provider: "claudeCode", sessionId: "s-1", name: "../../shot1.jpg", bytes: fileA.length, mime: "image/jpeg", kind: "image" }, callerOf("phone-a"));
  await handlers["control.uploadChunk"]({ upload: s1.upload, index: 0, data: toBase64Url(fileA) }, callerOf("phone-a"));
  const d1 = await handlers["control.uploadDone"]({ upload: s1.upload }, callerOf("phone-a"));

  const res = await handlers["control.sendPrompt"](
    {
      provider: "claudeCode",
      sessionId: "s-1",
      text: "Check this screenshot",
      clientId: "cid-att-1",
      attachments: [{ id: d1.attachment.id, name: d1.attachment.name }],
    },
    callerOf("phone-a"),
  );
  assert.equal(res.accepted, true);
  assert.equal(sentPrompts.length, 1);
  const lines = sentPrompts[0].text.split("\n");
  assert.equal(lines[0], "Check this screenshot");
  assert.equal(lines[1], "");
  assert.ok(resolve(lines[2]).startsWith(`${resolve(root)}${sep}`));
  assert.equal(readFileSync(lines[2]).equals(fileA), true);

  const dup = await handlers["control.sendPrompt"](
    {
      provider: "claudeCode",
      sessionId: "s-1",
      text: "Check this screenshot",
      clientId: "cid-att-1",
      attachments: [{ id: d1.attachment.id, name: d1.attachment.name }],
    },
    callerOf("phone-a"),
  );
  assert.equal(dup.accepted, true);
  assert.equal(sentPrompts.length, 1, "idempotent clientId prevents duplicate prompt execution");

  const imageOnly = await handlers["control.sendPrompt"](
    {
      provider: "claudeCode",
      sessionId: "s-1",
      text: "",
      attachments: [{ id: d1.attachment.id }],
    },
    callerOf("phone-a"),
  );
  assert.equal(imageOnly.accepted, true);
  assert.equal(sentPrompts.length, 2);
  assert.equal(sentPrompts[1].text.trim(), lines[2]);

  assert.throws(
    () => handlers["control.sendPrompt"]({ provider: "claudeCode", sessionId: "s-1", text: "" }, callerOf("phone-a")),
    (error) => error.code === "BAD_PARAMS",
  );

  const tooMany = Array.from({ length: ATTACHMENT_MAX_PER_PROMPT + 1 }, () => ({ id: d1.attachment.id }));
  assert.throws(
    () => handlers["control.sendPrompt"]({ provider: "claudeCode", sessionId: "s-1", text: "hi", attachments: tooMany }, callerOf("phone-a")),
    (error) => error.code === "BAD_PARAMS",
  );

  assert.equal(composePromptWithAttachments("Look", ["/a/b.png", "/a/c.pdf"]), "Look\n\n/a/b.png\n/a/c.pdf");
  assert.equal(composePromptWithAttachments("   ", ["/a/b.png"]), "/a/b.png");
});
