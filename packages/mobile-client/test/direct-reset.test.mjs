import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import net from "node:net";
import { dirname, join as pathJoin } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const pkgRoot = pathJoin(here, "..");

function encodeMaskedText(text) {
  const body = Buffer.from(text, "utf8");
  const mask = randomBytes(4);
  const head = body.length < 126 ? 2 : 4;
  const out = Buffer.allocUnsafe(head + 4 + body.length);
  out[0] = 0x81;
  if (body.length < 126) {
    out[1] = 0x80 | body.length;
  } else {
    out[1] = 0x80 | 126;
    out.writeUInt16BE(body.length, 2);
  }
  mask.copy(out, head);
  for (let i = 0; i < body.length; i += 1) {
    out[head + 4 + i] = body[i] ^ mask[i & 3];
  }
  return out;
}

function encodeMaskedClose(code = 1000) {
  const mask = Buffer.from([1, 2, 3, 4]);
  const body = Buffer.allocUnsafe(2);
  body.writeUInt16BE(code, 0);
  return Buffer.from([0x88, 0x82, mask[0], mask[1], mask[2], mask[3], body[0] ^ mask[0], body[1] ^ mask[1]]);
}

function sendAndReset(port, requestText, afterFirstChunk = null) {
  return new Promise((resolve) => {
    const socket = net.connect(port, "127.0.0.1", () => {
      socket.setNoDelay(true);
      socket.write(requestText);
      if (!afterFirstChunk) {
        socket.resetAndDestroy();
        resolve();
      }
    });
    if (afterFirstChunk) {
      socket.once("data", () => {
        const extra = afterFirstChunk();
        if (extra) socket.write(extra);
        socket.resetAndDestroy();
        resolve();
      });
    }
    socket.on("error", () => resolve());
  });
}

test("S-02: directServer survives peer TCP RST across all upgrade and close stages and processes pipelined upgrade head", async (t) => {
  const bootScript = `
    import { createIdentity, DesktopGateway } from "./src/index.mjs";
    import { startDirectServer } from "./src/node/index.mjs";
    const identity = await createIdentity();
    const desktopId = "desk-direct-rst-01";
    const gateway = new DesktopGateway({ identity, desktop: { id: desktopId, name: "Mac" } });
    const server = startDirectServer({ gateway, desktopId, host: "127.0.0.1", port: 0 });
    const port = await server.ready;
    process.stdout.write(JSON.stringify({ port, desktopId }) + "\\n");
  `;
  const child = spawn(process.execPath, ["--input-type=module", "-e", bootScript], {
    cwd: pkgRoot,
    stdio: ["ignore", "pipe", "pipe"],
  });
  let stderr = "";
  child.stderr.on("data", (chunk) => {
    stderr += chunk.toString("utf8");
  });
  t.after(() => {
    if (child.exitCode === null) child.kill("SIGTERM");
  });

  const { port, desktopId } = await new Promise((resolve, reject) => {
    child.stdout.once("data", (chunk) => resolve(JSON.parse(chunk.toString("utf8").split("\n")[0])));
    child.once("exit", (code) => reject(new Error(`directServer exited early (${code}): ${stderr}`)));
  });

  const key = Buffer.alloc(16, 9).toString("base64");
  const validUpgrade = `GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${key}\r\n\r\n`;
  const wrongPathUpgrade = `GET /wrong HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${key}\r\n\r\n`;
  const queryUpgrade = `GET /ws?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${key}\r\n\r\n`;
  const badKeyUpgrade = `GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: bad\r\n\r\n`;

  for (let i = 0; i < 15; i += 1) {
    await sendAndReset(port, wrongPathUpgrade);
    await sendAndReset(port, queryUpgrade);
    await sendAndReset(port, badKeyUpgrade);
    await sendAndReset(port, validUpgrade);
    await sendAndReset(port, validUpgrade, () => encodeMaskedClose(1000));
    await sendAndReset(port, validUpgrade, () => Buffer.from([0x81, 0x03, 0x61, 0x62, 0x63]));
    await sendAndReset(port, "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
  }

  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(child.exitCode, null, `directServer crashed on peer RST: ${stderr}`);

  const pipelined = await new Promise((resolve, reject) => {
    const socket = net.connect(port, "127.0.0.1", () => {
      const joinFrame = encodeMaskedText(JSON.stringify({ type: "join", roomId: desktopId, deviceId: "phone_head_0001", role: "mobile" }));
      socket.write(Buffer.concat([Buffer.from(validUpgrade, "utf8"), joinFrame]));
    });
    const chunks = [];
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error("timed out waiting for joined response from pipelined head on directServer"));
    }, 1500);
    socket.on("data", (chunk) => {
      chunks.push(chunk);
      const merged = Buffer.concat(chunks).toString("utf8");
      if (merged.includes('"type":"joined"')) {
        clearTimeout(timer);
        socket.destroy();
        resolve(merged);
      }
    });
    socket.on("error", (err) => {
      clearTimeout(timer);
      reject(err);
    });
  });
  assert.match(pipelined, /"type":"joined"/);

  const health = await fetch(`http://127.0.0.1:${port}/healthz`);
  assert.equal(health.status, 200);
  assert.equal((await health.json()).ok, true);
  assert.equal(child.exitCode, null);
});
