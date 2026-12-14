import { createHash, randomBytes } from 'node:crypto';
import { EventEmitter } from 'node:events';

const WS_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const MAX_CONTROL_PAYLOAD = 125;
const SOCKET_GUARDED = Symbol('fuyu.socket.guarded');

export function guardSocket(socket) {
  if (socket && !socket[SOCKET_GUARDED]) {
    socket[SOCKET_GUARDED] = true;
    socket.on('error', () => {
      if (!socket.destroyed) socket.destroy();
    });
  }
}

export const OPCODE = Object.freeze({
  CONTINUATION: 0x0,
  TEXT: 0x1,
  BINARY: 0x2,
  CLOSE: 0x8,
  PING: 0x9,
  PONG: 0xa,
});

export function computeAcceptKey(secWebSocketKey) {
  return createHash('sha1').update(`${secWebSocketKey}${WS_GUID}`).digest('base64');
}

export function isValidWebSocketKey(key) {
  if (typeof key !== 'string' || key.length === 0 || key.length > 64) {
    return false;
  }
  const decoded = Buffer.from(key, 'base64');
  return decoded.length === 16 && decoded.toString('base64') === key;
}

export function encodeFrame(opcode, payload = Buffer.alloc(0), options = {}) {
  const fin = options.fin !== false;
  const masked = Boolean(options.masked);
  const body = Buffer.isBuffer(payload) ? payload : Buffer.from(payload);
  const len = body.length;

  let headerLen = 2;
  if (len >= 126 && len <= 0xffff) {
    headerLen += 2;
  } else if (len > 0xffff) {
    headerLen += 8;
  }
  if (masked) {
    headerLen += 4;
  }

  const out = Buffer.allocUnsafe(headerLen + len);
  out[0] = (fin ? 0x80 : 0x00) | (opcode & 0x0f);

  let offset = 2;
  if (len < 126) {
    out[1] = (masked ? 0x80 : 0x00) | len;
  } else if (len <= 0xffff) {
    out[1] = (masked ? 0x80 : 0x00) | 126;
    out.writeUInt16BE(len, 2);
    offset = 4;
  } else {
    out[1] = (masked ? 0x80 : 0x00) | 127;
    out.writeBigUInt64BE(BigInt(len), 2);
    offset = 10;
  }

  if (masked) {
    const maskKey = options.maskKey ?? randomBytes(4);
    maskKey.copy(out, offset, 0, 4);
    offset += 4;
    for (let i = 0; i < len; i += 1) {
      out[offset + i] = body[i] ^ maskKey[i & 3];
    }
  } else {
    body.copy(out, offset);
  }

  return out;
}

export function buildClosePayload(code = 1000, reason = '') {
  const reasonBuf = Buffer.from(String(reason), 'utf8').subarray(0, MAX_CONTROL_PAYLOAD - 2);
  const buf = Buffer.allocUnsafe(2 + reasonBuf.length);
  buf.writeUInt16BE(code, 0);
  reasonBuf.copy(buf, 2);
  return buf;
}

export function rejectUpgrade(socket, statusCode, statusText, body = '') {
  guardSocket(socket);
  const payload = body ? `${body}\n` : `${statusText}\n`;
  const response = [
    `HTTP/1.1 ${statusCode} ${statusText}`,
    'Connection: close',
    'Content-Type: text/plain; charset=utf-8',
    `Content-Length: ${Buffer.byteLength(payload)}`,
    '',
    payload,
  ].join('\r\n');
  if (!socket.destroyed && socket.writable) socket.end(response);
}

export class WsConnection extends EventEmitter {
  constructor(socket, options = {}) {
    super();
    guardSocket(socket);
    this.socket = socket;
    this.maxFrameBytes = options.maxFrameBytes ?? 262_144;
    this.requireMasked = options.requireMasked !== false;
    this.readyState = 'OPEN';
    this.closed = false;
    this.closeCode = 1006;
    this.closeReason = '';
    this._buffer = Buffer.alloc(0);
    this._fragOpcode = null;
    this._fragChunks = [];
    this._fragBytes = 0;

    this._onData = (chunk) => this._handleData(chunk);
    this._onEnd = () => {
      if (!this.socket.destroyed) this.socket.end();
      this._finalize(this.closeCode, this.closeReason);
    };
    this._onClose = () => this._finalize(this.closeCode, this.closeReason);
    this._onError = (err) => {
      if (this.listenerCount('error') > 0) this.emit('error', err);
      if (!this.socket.destroyed) this.socket.destroy();
      this._finalize(1006, 'socket error');
    };

    socket.on('data', this._onData);
    socket.on('end', this._onEnd);
    socket.on('close', this._onClose);
    socket.on('error', this._onError);
  }

  feed(head) {
    if (head && head.length > 0) this._handleData(head);
  }

  sendText(text) {
    return this._sendFrame(OPCODE.TEXT, Buffer.from(String(text), 'utf8'));
  }

  sendBinary(buf) {
    return this._sendFrame(OPCODE.BINARY, Buffer.isBuffer(buf) ? buf : Buffer.from(buf));
  }

  ping(payload = Buffer.alloc(0)) {
    return this._sendFrame(OPCODE.PING, (Buffer.isBuffer(payload) ? payload : Buffer.from(payload)).subarray(0, MAX_CONTROL_PAYLOAD));
  }

  pong(payload = Buffer.alloc(0)) {
    return this._sendFrame(OPCODE.PONG, (Buffer.isBuffer(payload) ? payload : Buffer.from(payload)).subarray(0, MAX_CONTROL_PAYLOAD));
  }

  close(code = 1000, reason = '') {
    if (this.readyState !== 'OPEN') return;
    this.readyState = 'CLOSING';
    this.closeCode = code;
    this.closeReason = reason;
    if (!this.socket.destroyed && this.socket.writable) {
      this.socket.write(encodeFrame(OPCODE.CLOSE, buildClosePayload(code, reason)));
      this.socket.end();
    }
    const timer = setTimeout(() => {
      if (!this.socket.destroyed) this.socket.destroy();
    }, 2000);
    timer.unref();
  }

  terminate() {
    this.readyState = 'CLOSED';
    if (!this.socket.destroyed) this.socket.destroy();
    this._finalize(1006, 'terminated');
  }

  _sendFrame(opcode, payload) {
    if (this.readyState !== 'OPEN' || this.socket.destroyed || !this.socket.writable) return false;
    return this.socket.write(encodeFrame(opcode, payload));
  }

  _handleData(chunk) {
    if (this.closed) return;
    this._buffer = this._buffer.length === 0 ? chunk : Buffer.concat([this._buffer, chunk]);
    while (this._buffer.length >= 2 && !this.closed && this.readyState === 'OPEN') {
      const first = this._buffer[0];
      const second = this._buffer[1];
      const fin = (first & 0x80) !== 0;
      const rsv = first & 0x70;
      const opcode = first & 0x0f;
      const masked = (second & 0x80) !== 0;
      let payloadLen = second & 0x7f;
      let offset = 2;

      if (rsv !== 0) {
        this._fail(1002, 'rsv bits unsupported');
        return;
      }
      if (this.requireMasked && !masked) {
        this._fail(1002, 'client frames must be masked');
        return;
      }

      if (payloadLen === 126) {
        if (this._buffer.length < 4) return;
        payloadLen = this._buffer.readUInt16BE(2);
        offset = 4;
      } else if (payloadLen === 127) {
        if (this._buffer.length < 10) return;
        const bigLen = this._buffer.readBigUInt64BE(2);
        if (bigLen > BigInt(this.maxFrameBytes)) {
          this._fail(1009, 'frame exceeds limit');
          return;
        }
        payloadLen = Number(bigLen);
        offset = 10;
      }

      const isControl = (opcode & 0x08) !== 0;
      if (isControl && (!fin || payloadLen > MAX_CONTROL_PAYLOAD)) {
        this._fail(1002, 'invalid control frame');
        return;
      }
      if (!isControl && payloadLen > this.maxFrameBytes) {
        this._fail(1009, 'frame exceeds limit');
        return;
      }

      const headerSize = offset + (masked ? 4 : 0);
      const totalSize = headerSize + payloadLen;
      if (this._buffer.length < totalSize) return;

      let payload;
      if (masked) {
        const maskKey = this._buffer.subarray(offset, offset + 4);
        payload = Buffer.allocUnsafe(payloadLen);
        const start = offset + 4;
        for (let i = 0; i < payloadLen; i += 1) {
          payload[i] = this._buffer[start + i] ^ maskKey[i & 3];
        }
      } else {
        payload = Buffer.from(this._buffer.subarray(offset, totalSize));
      }

      this._buffer = totalSize === this._buffer.length ? Buffer.alloc(0) : this._buffer.subarray(totalSize);
      this._dispatchFrame(fin, opcode, payload);
    }
  }

  _dispatchFrame(fin, opcode, payload) {
    if (opcode === OPCODE.CLOSE) {
      let code = 1005;
      let reason = '';
      if (payload.length === 1) {
        this._fail(1002, 'invalid close payload');
        return;
      }
      if (payload.length >= 2) {
        code = payload.readUInt16BE(0);
        reason = payload.subarray(2).toString('utf8');
      }
      this.closeCode = code;
      this.closeReason = reason;
      if (this.readyState === 'OPEN') {
        this.readyState = 'CLOSING';
        if (!this.socket.destroyed && this.socket.writable) {
          this.socket.end(encodeFrame(OPCODE.CLOSE, buildClosePayload(code === 1005 ? 1000 : code)));
        }
      }
      this._finalize(code, reason);
      return;
    }

    if (opcode === OPCODE.PING) {
      this.pong(payload);
      this.emit('ping', payload);
      return;
    }

    if (opcode === OPCODE.PONG) {
      this.emit('pong', payload);
      return;
    }

    if (opcode === OPCODE.TEXT || opcode === OPCODE.BINARY) {
      if (this._fragOpcode !== null) {
        this._fail(1002, 'unexpected data frame during fragmentation');
        return;
      }
      if (fin) {
        this._emitMessage(opcode, payload);
      } else {
        this._fragOpcode = opcode;
        this._fragChunks = [payload];
        this._fragBytes = payload.length;
      }
      return;
    }

    if (opcode === OPCODE.CONTINUATION) {
      if (this._fragOpcode === null) {
        this._fail(1002, 'unexpected continuation frame');
        return;
      }
      this._fragBytes += payload.length;
      if (this._fragBytes > this.maxFrameBytes) {
        this._fragOpcode = null;
        this._fragChunks = [];
        this._fragBytes = 0;
        this._fail(1009, 'fragmented message exceeds limit');
        return;
      }
      this._fragChunks.push(payload);
      if (fin) {
        const merged = Buffer.concat(this._fragChunks, this._fragBytes);
        const msgOpcode = this._fragOpcode;
        this._fragOpcode = null;
        this._fragChunks = [];
        this._fragBytes = 0;
        this._emitMessage(msgOpcode, merged);
      }
      return;
    }

    this._fail(1002, 'unsupported opcode');
  }

  _emitMessage(opcode, payload) {
    if (opcode === OPCODE.TEXT) {
      this.emit('message', { opcode, data: payload.toString('utf8'), byteLength: payload.length });
    } else {
      this.emit('message', { opcode, data: payload, byteLength: payload.length });
    }
  }

  _fail(code, reason) {
    this._buffer = Buffer.alloc(0);
    this.close(code, reason);
    this._finalize(code, reason);
  }

  _finalize(code, reason) {
    if (this.closed) return;
    this.closed = true;
    this.readyState = 'CLOSED';
    this._buffer = Buffer.alloc(0);
    this._fragChunks = [];
    this.socket.off('data', this._onData);
    this.socket.off('end', this._onEnd);
    this.socket.off('close', this._onClose);
    this.socket.off('error', this._onError);
    this.emit('close', code, reason);
  }
}

export function upgradeWebSocket(req, socket, head, options = {}) {
  guardSocket(socket);
  const upgradeHeader = String(req.headers.upgrade ?? '').toLowerCase();
  const connectionHeader = String(req.headers.connection ?? '').toLowerCase();
  const version = String(req.headers['sec-websocket-version'] ?? '');
  const key = req.headers['sec-websocket-key'];

  if (
    req.method !== 'GET' ||
    upgradeHeader !== 'websocket' ||
    !connectionHeader.includes('upgrade') ||
    version !== '13' ||
    !isValidWebSocketKey(key)
  ) {
    rejectUpgrade(socket, 400, 'Bad Request', 'invalid websocket upgrade headers');
    return null;
  }

  const accept = computeAcceptKey(key);
  const response = [
    'HTTP/1.1 101 Switching Protocols',
    'Upgrade: websocket',
    'Connection: Upgrade',
    `Sec-WebSocket-Accept: ${accept}`,
    'X-Content-Type-Options: nosniff',
    '',
    '',
  ].join('\r\n');

  if (!socket.destroyed && socket.writable) {
    socket.setNoDelay(true);
    socket.write(response);
  }
  const ws = new WsConnection(socket, options);
  if (head && head.length > 0) {
    const queued = Buffer.from(head);
    queueMicrotask(() => ws.feed(queued));
  }
  return ws;
}
