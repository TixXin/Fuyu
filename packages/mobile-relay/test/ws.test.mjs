import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { connect } from 'node:net';
import test from 'node:test';
import {
  OPCODE,
  computeAcceptKey,
  encodeFrame,
  isValidWebSocketKey,
  upgradeWebSocket,
} from '../src/ws.mjs';

function openRawUpgrade(port, headers = {}) {
  return new Promise((resolve, reject) => {
    const socket = connect(port, '127.0.0.1');
    const chunks = [];
    let settled = false;

    const reqLines = [
      'GET /ws HTTP/1.1',
      'Host: 127.0.0.1',
      'Upgrade: websocket',
      'Connection: Upgrade',
      'Sec-WebSocket-Version: 13',
      'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==',
      ...Object.entries(headers).map(([k, v]) => `${k}: ${v}`),
      '',
      '',
    ];

    socket.on('connect', () => {
      socket.write(reqLines.join('\r\n'));
    });

    const onData = (chunk) => {
      chunks.push(chunk);
      const merged = Buffer.concat(chunks);
      const marker = merged.indexOf('\r\n\r\n');
      if (marker !== -1 && !settled) {
        settled = true;
        socket.off('data', onData);
        const headerText = merged.subarray(0, marker).toString('utf8');
        const rest = merged.subarray(marker + 4);
        resolve({ socket, headerText, rest });
      }
    };

    socket.on('data', onData);
    socket.on('error', (err) => {
      if (!settled) {
        settled = true;
        reject(err);
      }
    });
  });
}

test('computeAcceptKey matches RFC 6455 test vector and validates key format', () => {
  assert.equal(computeAcceptKey('dGhlIHNhbXBsZSBub25jZQ=='), 's3pPLMBiTxaQ9kYGzzhZRbK+xOo=');
  assert.equal(isValidWebSocketKey('dGhlIHNhbXBsZSBub25jZQ=='), true);
  assert.equal(isValidWebSocketKey('not-16-bytes'), false);
  assert.equal(isValidWebSocketKey(''), false);
});

test('WsConnection handles 16-bit frames, fragmented messages, and interleaved ping/pong', async () => {
  const received = [];
  let serverWs = null;

  const server = createServer();
  server.on('upgrade', (req, socket, head) => {
    serverWs = upgradeWebSocket(req, socket, head, { maxFrameBytes: 16_384 });
    serverWs.on('message', (msg) => {
      received.push(msg);
      if (msg.opcode === OPCODE.TEXT) {
        serverWs.sendText(`echo:${msg.data.length}`);
      } else {
        serverWs.sendBinary(msg.data);
      }
    });
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    const { socket, headerText } = await openRawUpgrade(port);
    assert.match(headerText, /^HTTP\/1\.1 101 Switching Protocols/);
    assert.match(headerText, /Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK\+xOo=/);

    const serverOut = [];
    socket.on('data', (chunk) => serverOut.push(chunk));

    const medium = 'x'.repeat(4096);
    socket.write(encodeFrame(OPCODE.TEXT, Buffer.from(medium, 'utf8'), { masked: true }));

    socket.write(encodeFrame(OPCODE.BINARY, Buffer.from([1, 2, 3]), { fin: false, masked: true }));
    socket.write(encodeFrame(OPCODE.PING, Buffer.from('hb'), { fin: true, masked: true }));
    socket.write(encodeFrame(OPCODE.CONTINUATION, Buffer.from([4, 5, 6]), { fin: true, masked: true }));

    await new Promise((resolve) => setTimeout(resolve, 60));

    assert.equal(received.length, 2);
    assert.equal(received[0].opcode, OPCODE.TEXT);
    assert.equal(received[0].data, medium);
    assert.equal(received[1].opcode, OPCODE.BINARY);
    assert.deepEqual(received[1].data, Buffer.from([1, 2, 3, 4, 5, 6]));

    const rawBytes = Buffer.concat(serverOut);
    assert.equal(rawBytes.includes(Buffer.from('echo:4096')), true);
    assert.equal(rawBytes.includes(Buffer.from('hb')), true);

    socket.destroy();
  } finally {
    serverWs?.terminate();
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
});

test('WsConnection rejects unmasked frames with 1002 and oversize frames with 1009', async () => {
  const closeCodes = [];
  const server = createServer();
  server.on('upgrade', (req, socket, head) => {
    const ws = upgradeWebSocket(req, socket, head, { maxFrameBytes: 64 });
    ws.on('close', (code) => closeCodes.push(code));
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    const unmasked = await openRawUpgrade(port);
    unmasked.socket.resume();
    unmasked.socket.write(encodeFrame(OPCODE.TEXT, Buffer.from('plain'), { masked: false }));
    await new Promise((resolve) => unmasked.socket.once('close', resolve));

    const oversize = await openRawUpgrade(port);
    oversize.socket.resume();
    oversize.socket.write(encodeFrame(OPCODE.BINARY, Buffer.alloc(128, 7), { masked: true }));
    await new Promise((resolve) => oversize.socket.once('close', resolve));

    assert.deepEqual(closeCodes, [1002, 1009]);
  } finally {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
});

test('upgradeWebSocket rejects invalid upgrade request with 400', async () => {
  const server = createServer();
  server.on('upgrade', (req, socket, head) => {
    upgradeWebSocket(req, socket, head);
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    const socket = connect(port, '127.0.0.1');
    const response = await new Promise((resolve, reject) => {
      const chunks = [];
      socket.on('connect', () => {
        socket.write(
          [
            'GET /ws HTTP/1.1',
            'Host: 127.0.0.1',
            'Upgrade: websocket',
            'Connection: Upgrade',
            'Sec-WebSocket-Version: 13',
            'Sec-WebSocket-Key: bad-key',
            '',
            '',
          ].join('\r\n'),
        );
      });
      socket.on('data', (c) => chunks.push(c));
      socket.on('close', () => resolve(Buffer.concat(chunks).toString('utf8')));
      socket.on('error', reject);
    });
    assert.match(response, /^HTTP\/1\.1 400 Bad Request/);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});
