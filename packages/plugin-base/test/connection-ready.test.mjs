import assert from "node:assert/strict";
import { test } from "node:test";
import { connectHost } from "@fuyu/plugin-base/client";
import { CLOSE } from "@fuyu/plugin-base/protocol";

function fakeHost({ welcomeAfterMs = null, refuse = false } = {}) {
  const sockets = [];
  const open = () => {
    const socket = new EventTarget();
    socket.sent = [];
    socket.send = (data) => {
      const message = JSON.parse(data);
      socket.sent.push(message);
      if (message.type === "hello" && welcomeAfterMs !== null) {
        setTimeout(() => socket.dispatchEvent(Object.assign(new Event("message"), { data: JSON.stringify({ type: "welcome", seq: 0, snapshot: {} }) })), welcomeAfterMs);
      }
      if (message.type === "call") {
        socket.dispatchEvent(Object.assign(new Event("message"), { data: JSON.stringify({ type: "result", id: message.id, result: `answer to ${message.method}` }) }));
      }
    };
    socket.close = () => {};
    sockets.push(socket);
    setTimeout(() => {
      if (refuse) socket.dispatchEvent(Object.assign(new Event("close"), { code: CLOSE.badProtocol, reason: "unknown protocol" }));
      else socket.dispatchEvent(new Event("open"));
    }, 1);
    return socket;
  };
  return { open, sockets };
}

test("ready() waits for the host's welcome, so a call made right after it is answered instead of refused", async () => {
  const host = fakeHost({ welcomeAfterMs: 30 });
  const connection = connectHost({ resolve: async () => ({ port: 1, token: "t" }), window: "island", open: host.open });
  await assert.rejects(connection.call("early"), /not connected/);
  assert.equal(await connection.ready(2000), true);
  assert.equal(connection.state, "open");
  assert.equal(await connection.call("snapshot"), "answer to snapshot");
  assert.equal(await connection.ready(), true, "an open connection is ready at once");
  connection.close();
});

test("ready() gives up with false when the host never welcomes in time, when the window closes and when the protocol is refused", async () => {
  const silent = fakeHost();
  const slow = connectHost({ resolve: async () => ({ port: 1, token: "t" }), window: "island", open: silent.open });
  const started = Date.now();
  assert.equal(await slow.ready(60), false);
  assert.ok(Date.now() - started < 1000);
  const waiting = slow.ready(5000);
  slow.close();
  assert.equal(await waiting, false);
  assert.equal(await slow.ready(5000), false, "a closed connection is never ready");

  const refused = fakeHost({ refuse: true });
  const failed = connectHost({ resolve: async () => ({ port: 1, token: "t" }), window: "island", open: refused.open });
  assert.equal(await failed.ready(5000), false);
  assert.equal(failed.state, "failed");
});
