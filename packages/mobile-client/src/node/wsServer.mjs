import { createHash } from "node:crypto";
import { EventEmitter } from "node:events";

const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const OP = { CONT: 0x0, TEXT: 0x1, BINARY: 0x2, CLOSE: 0x8, PING: 0x9, PONG: 0xa };
const GUARDED = Symbol("fuyu.socket.guarded");

export function guardSocket(socket) {
  if (socket && !socket[GUARDED]) {
    socket[GUARDED] = true;
    socket.on("error", () => {
      if (!socket.destroyed) socket.destroy();
    });
  }
}

export function parseRequestUrl(target) {
  try {
    return new URL(target, "http://request.local");
  } catch {
    return null;
  }
}

export function acceptKey(key) {
  return createHash("sha1").update(key + GUID).digest("base64");
}

export function encodeFrame(opcode, payload = Buffer.alloc(0)) {
  const body = Buffer.isBuffer(payload) ? payload : Buffer.from(payload);
  const len = body.length;
  const head = len < 126 ? 2 : len <= 0xffff ? 4 : 10;
  const out = Buffer.allocUnsafe(head + len);
  out[0] = 0x80 | opcode;
  if (len < 126) out[1] = len;
  else if (len <= 0xffff) {
    out[1] = 126;
    out.writeUInt16BE(len, 2);
  } else {
    out[1] = 127;
    out.writeBigUInt64BE(BigInt(len), 2);
  }
  body.copy(out, head);
  return out;
}

export class ServerSocket extends EventEmitter {
  constructor(socket, { maxFrameBytes = 262_144 } = {}) {
    super();
    guardSocket(socket);
    this.socket = socket;
    this.maxFrameBytes = maxFrameBytes;
    this.buffer = Buffer.alloc(0);
    this.fragments = null;
    this.closed = false;
    this.alive = true;
    socket.on("data", (chunk) => this.onData(chunk));
    socket.on("close", () => this.finish(1006));
    socket.on("error", () => this.finish(1006));
  }

  onData(chunk) {
    this.alive = true;
    this.buffer = this.buffer.length ? Buffer.concat([this.buffer, chunk]) : chunk;
    while (!this.closed) {
      const frame = this.readFrame();
      if (!frame) return;
      this.onFrame(frame);
    }
  }

  readFrame() {
    const buf = this.buffer;
    if (buf.length < 2) return null;
    const fin = (buf[0] & 0x80) !== 0;
    const opcode = buf[0] & 0x0f;
    if ((buf[0] & 0x70) !== 0 || (buf[1] & 0x80) === 0) {
      this.close(1002, "protocol error");
      return null;
    }
    let len = buf[1] & 0x7f;
    let offset = 2;
    if (len === 126) {
      if (buf.length < 4) return null;
      len = buf.readUInt16BE(2);
      offset = 4;
    } else if (len === 127) {
      if (buf.length < 10) return null;
      const big = buf.readBigUInt64BE(2);
      if (big > BigInt(this.maxFrameBytes)) {
        this.close(1009, "frame too big");
        return null;
      }
      len = Number(big);
      offset = 10;
    }
    if (len > this.maxFrameBytes) {
      this.close(1009, "frame too big");
      return null;
    }
    if (buf.length < offset + 4 + len) return null;
    const mask = buf.subarray(offset, offset + 4);
    const payload = Buffer.from(buf.subarray(offset + 4, offset + 4 + len));
    for (let i = 0; i < payload.length; i++) payload[i] ^= mask[i & 3];
    this.buffer = buf.subarray(offset + 4 + len);
    return { fin, opcode, payload };
  }

  onFrame({ fin, opcode, payload }) {
    if (opcode >= 0x8) {
      if (!fin || payload.length > 125) return this.close(1002, "bad control frame");
      if (opcode === OP.PING) this.write(OP.PONG, payload);
      else if (opcode === OP.CLOSE) this.close(payload.length >= 2 ? payload.readUInt16BE(0) : 1000);
      return undefined;
    }
    if (opcode === OP.BINARY) return this.close(1003, "binary frames are not accepted");
    if (opcode === OP.TEXT) {
      if (this.fragments) return this.close(1002, "unexpected new message");
      if (fin) return this.emitText(payload);
      this.fragments = [payload];
      return undefined;
    }
    if (opcode === OP.CONT) {
      if (!this.fragments) return this.close(1002, "unexpected continuation");
      this.fragments.push(payload);
      const total = this.fragments.reduce((sum, part) => sum + part.length, 0);
      if (total > this.maxFrameBytes) return this.close(1009, "message too big");
      if (fin) {
        const whole = Buffer.concat(this.fragments);
        this.fragments = null;
        this.emitText(whole);
      }
      return undefined;
    }
    return this.close(1002, "unknown opcode");
  }

  emitText(payload) {
    let text;
    try {
      text = new TextDecoder("utf-8", { fatal: true }).decode(payload);
    } catch {
      this.close(1007, "invalid utf-8");
      return;
    }
    this.emit("text", text);
  }

  write(opcode, payload) {
    if (this.closed || this.socket.destroyed || !this.socket.writable) return false;
    this.socket.write(encodeFrame(opcode, payload));
    return true;
  }

  sendText(text) {
    return this.write(OP.TEXT, Buffer.from(text, "utf8"));
  }

  ping() {
    this.alive = false;
    this.write(OP.PING);
  }

  close(code = 1000, reason = "") {
    if (this.closed) return;
    const body = Buffer.alloc(2 + Buffer.byteLength(reason.slice(0, 100)));
    body.writeUInt16BE(code, 0);
    body.write(reason.slice(0, 100), 2);
    this.write(OP.CLOSE, body);
    this.finish(code);
    if (!this.socket.destroyed && this.socket.writable) this.socket.end();
    if (!this.socket.destroyed) this.socket.destroySoon?.();
  }

  finish(code) {
    if (this.closed) return;
    this.closed = true;
    this.emit("close", code);
  }
}

export function upgrade(req, socket, headOrOptions = {}, maybeOptions = {}) {
  guardSocket(socket);
  const hasHead = Buffer.isBuffer(headOrOptions) || headOrOptions instanceof Uint8Array;
  const head = hasHead ? headOrOptions : null;
  const options = hasHead ? maybeOptions : headOrOptions;
  const key = req.headers["sec-websocket-key"];
  const valid = req.method === "GET" && String(req.headers.upgrade ?? "").toLowerCase() === "websocket" && req.headers["sec-websocket-version"] === "13"
    && typeof key === "string" && Buffer.from(key, "base64").length === 16 && Buffer.from(key, "base64").toString("base64") === key;
  if (!valid) {
    if (!socket.destroyed && socket.writable) {
      socket.end("HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    }
    return null;
  }
  if (!socket.destroyed && socket.writable) {
    socket.setNoDelay(true);
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${acceptKey(key)}\r\n\r\n`);
  }
  const ws = new ServerSocket(socket, options);
  if (head && head.length > 0) {
    const queued = Buffer.from(head);
    queueMicrotask(() => ws.onData(queued));
  }
  return ws;
}
