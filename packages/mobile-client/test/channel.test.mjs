import assert from "node:assert/strict";
import { test } from "node:test";
import { ChannelError, DIRECTION, SecureChannel, toBase64Url } from "../src/index.mjs";

async function pairOfChannels() {
  const subtle = globalThis.crypto.subtle;
  const make = () => subtle.importKey("raw", globalThis.crypto.getRandomValues(new Uint8Array(32)), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
  const [toDesktop, toMobile] = await Promise.all([make(), make()]);
  const mobile = new SecureChannel({ sendKey: toDesktop, recvKey: toMobile, sendDirection: DIRECTION.toDesktop, recvDirection: DIRECTION.toMobile });
  const desktop = new SecureChannel({ sendKey: toMobile, recvKey: toDesktop, sendDirection: DIRECTION.toMobile, recvDirection: DIRECTION.toDesktop });
  return { mobile, desktop };
}

test("frames carry increasing sequence numbers and never show the plaintext", async () => {
  const { mobile, desktop } = await pairOfChannels();
  const frames = await Promise.all([1, 2, 3].map((n) => mobile.seal({ n, secret: "plain-marker" })));
  assert.deepEqual(frames.map((frame) => frame.seq), [0, 1, 2]);
  for (const frame of frames) assert.ok(!JSON.stringify(frame).includes("plain-marker"));
  for (const frame of frames) assert.equal((await desktop.open(frame)).secret, "plain-marker");
});

test("a replayed or older frame is refused", async () => {
  const { mobile, desktop } = await pairOfChannels();
  const first = await mobile.seal({ n: 1 });
  const second = await mobile.seal({ n: 2 });
  await desktop.open(second);
  await assert.rejects(desktop.open(second), (error) => error instanceof ChannelError && error.code === "REPLAY");
  await assert.rejects(desktop.open(first), (error) => error.code === "REPLAY");
});

test("tampered data, header or nonce fails authentication", async () => {
  const { mobile, desktop } = await pairOfChannels();
  const frame = await mobile.seal({ n: 1 }, { aad: "aGVhZGVy" });
  const flipped = frame.data.startsWith("A") ? `B${frame.data.slice(1)}` : `A${frame.data.slice(1)}`;
  await assert.rejects(desktop.open({ ...frame, data: flipped }), (error) => error.code === "DECRYPT");
  await assert.rejects(desktop.open({ ...frame, aad: "b3RoZXI" }), (error) => error.code === "DECRYPT");
  await assert.rejects(desktop.open({ ...frame, iv: toBase64Url(new Uint8Array(12)) }), (error) => error.code === "BAD_FRAME");
  assert.equal((await desktop.open(frame)).n, 1);
});

test("a frame sealed for the other direction cannot be opened", async () => {
  const { mobile } = await pairOfChannels();
  const frame = await mobile.seal({ n: 1 });
  await assert.rejects(mobile.open(frame), (error) => error.code === "DECRYPT" || error.code === "BAD_FRAME");
});
