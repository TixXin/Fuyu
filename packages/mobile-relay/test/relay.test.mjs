import assert from 'node:assert/strict';
import { createECDH, createHash, randomBytes } from 'node:crypto';
import test from 'node:test';
import { CLOSE_CODE } from '../src/protocol.mjs';
import { createRelayServer } from '../src/relay.mjs';
import { connectRelayClient, decryptAesGcm, encryptAesGcm } from './wsClient.mjs';

test('E2EE desktop-mobile pairing, targeted cipher forwarding, and zero-plaintext TCP wire capture', async () => {
  const relay = createRelayServer({ env: {}, config: { port: 0, host: '127.0.0.1' } });
  const { port } = await relay.listen();

  try {
    const queryReject = await connectRelayClient(port, '/ws?roomId=leaked_room_01');
    assert.equal(queryReject.statusCode, 400);

    const desktop = await connectRelayClient(port);
    const mobile = await connectRelayClient(port);
    assert.equal(desktop.statusCode, 101);
    assert.equal(mobile.statusCode, 101);

    const roomId = 'room_e2ee_verify_01';
    desktop.sendJson({ type: 'join', roomId, deviceId: 'desktop_alpha_01', role: 'desktop' });
    const desktopJoined = await desktop.nextMessage();
    assert.equal(desktopJoined.body.type, 'joined');
    assert.deepEqual(desktopJoined.body.peers, []);

    mobile.sendJson({ type: 'join', roomId, deviceId: 'mobile_phone_01', role: 'mobile' });
    const [mobileJoined, peerJoinedNotice] = await Promise.all([mobile.nextMessage(), desktop.nextMessage()]);
    assert.equal(mobileJoined.body.type, 'joined');
    assert.deepEqual(mobileJoined.body.peers, [{ deviceId: 'desktop_alpha_01', role: 'desktop' }]);
    assert.deepEqual(peerJoinedNotice.body, {
      type: 'peer-joined',
      deviceId: 'mobile_phone_01',
      role: 'mobile',
    });

    const dEcdh = createECDH('prime256v1');
    const mEcdh = createECDH('prime256v1');
    dEcdh.generateKeys();
    mEcdh.generateKeys();
    const sharedKey = createHash('sha256').update(dEcdh.computeSecret(mEcdh.getPublicKey())).digest();

    const secretPrompt = 'SENSITIVE_AGENT_PROMPT_APPROVE_PRODUCTION_DEPLOY_99182';
    const secretReply = 'SENSITIVE_USER_DECISION_ALLOW_ONCE_77412';

    const env1 = encryptAesGcm(sharedKey, secretPrompt, 1);
    desktop.sendJson({ ...env1, to: 'mobile_phone_01' });
    const delivered1 = await mobile.nextMessage();
    assert.equal(delivered1.kind, 'json');
    assert.equal(delivered1.body.from, 'desktop_alpha_01');
    assert.equal(delivered1.body.seq, 1);
    assert.equal(decryptAesGcm(sharedKey, delivered1.body), secretPrompt);

    const env2 = encryptAesGcm(sharedKey, secretReply, 2);
    mobile.sendJson(env2);
    const delivered2 = await desktop.nextMessage();
    assert.equal(delivered2.body.from, 'mobile_phone_01');
    assert.equal(decryptAesGcm(sharedKey, delivered2.body), secretReply);

    const binaryCipher = randomBytes(64);
    desktop.sendBinary(binaryCipher);
    const deliveredBin = await mobile.nextMessage();
    assert.equal(deliveredBin.kind, 'binary');
    assert.deepEqual(deliveredBin.body, binaryCipher);

    const allWireBytes = Buffer.concat([
      ...desktop.wireOutbound,
      ...desktop.wireInbound,
      ...mobile.wireOutbound,
      ...mobile.wireInbound,
    ]);
    assert.equal(allWireBytes.includes(Buffer.from(secretPrompt, 'utf8')), false);
    assert.equal(allWireBytes.includes(Buffer.from(secretReply, 'utf8')), false);
    assert.equal(allWireBytes.includes(Buffer.from('SENSITIVE_', 'utf8')), false);

    const badClient = await connectRelayClient(port);
    badClient.sendJson({ type: 'join', roomId, deviceId: 'mobile_bad_0001', role: 'mobile' });
    await badClient.nextMessage();
    await desktop.nextMessage();
    await mobile.nextMessage();

    badClient.sendJson({ type: 'chat', text: 'unencrypted plaintext must fail' });
    const errFrame = await badClient.nextMessage();
    const badClosed = await badClient.waitClose();
    assert.equal(errFrame.body.code, 'UNSUPPORTED_TYPE');
    assert.equal(badClosed.code, CLOSE_CODE.BAD_MESSAGE);

    await desktop.nextMessage();
    await mobile.nextMessage();

    mobile.close(1000);
    const leftNotice = await desktop.nextMessage();
    assert.deepEqual(leftNotice.body, {
      type: 'peer-left',
      deviceId: 'mobile_phone_01',
      role: 'mobile',
    });

    desktop.close(1000);
    await desktop.waitClose();
    await new Promise((resolve) => setTimeout(resolve, 40));

    const health = await fetch(`http://127.0.0.1:${port}/healthz`).then((r) => r.json());
    assert.equal(health.ok, true);
    assert.equal(health.rooms, 0);
    assert.equal(health.connections, 0);
    assert.equal(health.authMode, 'open');
    assert.equal(health.pushEnabled, false);
  } finally {
    await relay.close();
  }
});

test('room enforces single active desktop, replaces same-device reconnect, and cleans empty rooms', async () => {
  const relay = createRelayServer({
    env: {},
    config: { port: 0, host: '127.0.0.1', heartbeatIntervalMs: 500, heartbeatTimeoutMs: 500 },
  });
  const { port } = await relay.listen();

  try {
    const roomId = 'room_conflict_01';
    const d1 = await connectRelayClient(port);
    d1.sendJson({ type: 'join', roomId, deviceId: 'desktop_main_01', role: 'desktop' });
    await d1.nextMessage();

    const dOther = await connectRelayClient(port);
    dOther.sendJson({ type: 'join', roomId, deviceId: 'desktop_other_02', role: 'desktop' });
    const errMsg = await dOther.nextMessage();
    const conflictClose = await dOther.waitClose();
    assert.equal(errMsg.body.code, 'DESKTOP_CONFLICT');
    assert.equal(conflictClose.code, CLOSE_CODE.CONFLICT);

    const dReconnect = await connectRelayClient(port);
    dReconnect.sendJson({ type: 'join', roomId, deviceId: 'desktop_main_01', role: 'desktop' });
    const [rejoined, oldClosed] = await Promise.all([dReconnect.nextMessage(), d1.waitClose()]);
    assert.equal(rejoined.body.type, 'joined');
    assert.equal(oldClosed.code, CLOSE_CODE.CONFLICT);

    dReconnect.close(1000);
    await dReconnect.waitClose();
    await new Promise((resolve) => setTimeout(resolve, 30));
    assert.equal(relay.getStats().rooms, 0);
  } finally {
    await relay.close();
  }
});
