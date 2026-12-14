import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto';
import { EventEmitter } from 'node:events';
import { connect } from 'node:net';
import { OPCODE, WsConnection, buildClosePayload, encodeFrame } from '../src/ws.mjs';

export function connectRelayClient(port, path = '/ws', headers = {}) {
  return new Promise((resolve, reject) => {
    const socket = connect(port, '127.0.0.1');
    const secKey = randomBytes(16).toString('base64');
    const wireOutbound = [];
    const wireInbound = [];
    const chunks = [];
    let settled = false;

    const rawWrite = socket.write.bind(socket);
    socket.write = (chunk, ...rest) => {
      wireOutbound.push(Buffer.isBuffer(chunk) ? Buffer.from(chunk) : Buffer.from(chunk));
      return rawWrite(chunk, ...rest);
    };

    const request = [
      `GET ${path} HTTP/1.1`,
      'Host: 127.0.0.1',
      'Upgrade: websocket',
      'Connection: Upgrade',
      'Sec-WebSocket-Version: 13',
      `Sec-WebSocket-Key: ${secKey}`,
      ...Object.entries(headers).map(([name, value]) => `${name}: ${value}`),
      '',
      '',
    ].join('\r\n');

    socket.on('connect', () => {
      socket.write(request);
    });

    const onHandshake = (chunk) => {
      wireInbound.push(Buffer.from(chunk));
      chunks.push(chunk);
      const merged = Buffer.concat(chunks);
      const marker = merged.indexOf('\r\n\r\n');
      if (marker === -1) {
        return;
      }
      settled = true;
      socket.off('data', onHandshake);
      const headerText = merged.subarray(0, marker).toString('utf8');
      const statusMatch = headerText.match(/^HTTP\/1\.1 (\d+)/);
      const statusCode = statusMatch ? Number(statusMatch[1]) : 0;
      if (statusCode !== 101) {
        socket.destroy();
        resolve({ statusCode, headerText, wireOutbound, wireInbound });
        return;
      }

      socket.on('data', (c) => wireInbound.push(Buffer.from(c)));
      const ws = new WsConnection(socket, { requireMasked: false, maxFrameBytes: 512_000 });
      const queue = [];
      const waiters = [];
      const events = new EventEmitter();
      let closedInfo = null;

      ws.on('message', (msg) => {
        const parsed =
          msg.opcode === OPCODE.TEXT
            ? { kind: 'json', body: JSON.parse(msg.data) }
            : { kind: 'binary', body: msg.data };
        if (waiters.length > 0) {
          waiters.shift()(parsed);
        } else {
          queue.push(parsed);
        }
      });

      ws.on('close', (code, reason) => {
        closedInfo = { code, reason };
        events.emit('close', closedInfo);
      });

      ws.feed(merged.subarray(marker + 4));

      resolve({
        statusCode,
        wireOutbound,
        wireInbound,
        sendJson(obj) {
          socket.write(encodeFrame(OPCODE.TEXT, Buffer.from(JSON.stringify(obj), 'utf8'), { masked: true }));
        },
        sendBinary(buf) {
          socket.write(encodeFrame(OPCODE.BINARY, buf, { masked: true }));
        },
        nextMessage(timeoutMs = 2000) {
          if (queue.length > 0) {
            return Promise.resolve(queue.shift());
          }
          return new Promise((res, rej) => {
            const timer = setTimeout(() => rej(new Error('timed out waiting for message')), timeoutMs);
            waiters.push((item) => {
              clearTimeout(timer);
              res(item);
            });
          });
        },
        waitClose(timeoutMs = 2000) {
          if (closedInfo) {
            return Promise.resolve(closedInfo);
          }
          return new Promise((res, rej) => {
            const timer = setTimeout(() => rej(new Error('timed out waiting for close')), timeoutMs);
            events.once('close', (info) => {
              clearTimeout(timer);
              res(info);
            });
          });
        },
        close(code = 1000) {
          if (!socket.destroyed && socket.writable) {
            socket.write(encodeFrame(OPCODE.CLOSE, buildClosePayload(code), { masked: true }));
            socket.end();
          }
        },
        destroy() {
          socket.destroy();
        },
      });
    };

    socket.on('data', onHandshake);
    socket.on('error', (err) => {
      if (!settled) {
        settled = true;
        reject(err);
      }
    });
  });
}

export function encryptAesGcm(key, plaintext, seq) {
  const iv = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', key, iv);
  const encrypted = Buffer.concat([cipher.update(plaintext, 'utf8'), cipher.final()]);
  const tag = cipher.getAuthTag();
  return {
    type: 'cipher',
    alg: 'aes-256-gcm',
    seq,
    iv: iv.toString('base64'),
    tag: tag.toString('base64'),
    data: encrypted.toString('base64'),
  };
}

export function decryptAesGcm(key, envelope) {
  const decipher = createDecipheriv('aes-256-gcm', key, Buffer.from(envelope.iv, 'base64'));
  decipher.setAuthTag(Buffer.from(envelope.tag, 'base64'));
  const plain = Buffer.concat([decipher.update(Buffer.from(envelope.data, 'base64')), decipher.final()]);
  return plain.toString('utf8');
}
