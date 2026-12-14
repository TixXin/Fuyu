import { createHash, createPublicKey, generateKeyPairSync, randomBytes, sign, timingSafeEqual, verify } from 'node:crypto';
import { CLOSE_CODE } from './protocol.mjs';

export const ROOM_V2_PREFIX = 'r2-';
export const ROOM_PROOF_MAX_SKEW_MS = 5 * 60_000;
const REPLAY_TTL_MS = 2 * ROOM_PROOF_MAX_SKEW_MS;
const MAX_REPLAY_ENTRIES = 50_000;
const B64URL_PATTERN = /^[A-Za-z0-9_-]+$/;

export function isProvedRoomId(roomId) {
  return typeof roomId === 'string' && roomId.startsWith(ROOM_V2_PREFIX);
}

export function roomIdFromPublicKeyBytes(pkBytes) {
  return ROOM_V2_PREFIX + createHash('sha256').update('fuyu-room/v2|').update(pkBytes).digest('base64url').slice(0, 32);
}

export class RoomProofReplayGuard {
  constructor({ now = Date.now, maxEntries = MAX_REPLAY_ENTRIES, ttlMs = REPLAY_TTL_MS } = {}) {
    this.now = now;
    this.maxEntries = maxEntries;
    this.ttlMs = ttlMs;
    this.seen = new Map();
  }

  prune(currentNow = this.now()) {
    for (const [key, expiresAt] of this.seen) {
      if (expiresAt <= currentNow) {
        this.seen.delete(key);
      } else {
        break;
      }
    }
  }

  consume(roomId, nonce) {
    const currentNow = this.now();
    this.prune(currentNow);
    const key = `${roomId}\0${nonce}`;
    const existing = this.seen.get(key);
    if (existing !== undefined && existing > currentNow) {
      return false;
    }
    if (existing !== undefined) {
      this.seen.delete(key);
    }
    while (this.seen.size >= this.maxEntries) {
      this.seen.delete(this.seen.keys().next().value);
    }
    this.seen.set(key, currentNow + this.ttlMs);
    return true;
  }

  clear() {
    this.seen.clear();
  }
}

function invalid(message, code = 'ROOM_PROOF_INVALID') {
  return {
    ok: false,
    code,
    closeCode: CLOSE_CODE.UNAUTHORIZED,
    message,
  };
}

export function verifyRoomProof({ roomId, deviceId, proof, replayGuard, now = Date.now() }) {
  if (!proof || typeof proof !== 'object' || Array.isArray(proof)) {
    return invalid('room proof must be an object');
  }
  if (
    proof.v !== 2 ||
    typeof proof.pk !== 'string' ||
    typeof proof.nonce !== 'string' ||
    typeof proof.sig !== 'string' ||
    !Number.isFinite(proof.ts)
  ) {
    return invalid('room proof fields incomplete');
  }
  if (
    proof.pk.length < 80 ||
    proof.pk.length > 128 ||
    proof.nonce.length < 16 ||
    proof.nonce.length > 64 ||
    proof.sig.length < 80 ||
    proof.sig.length > 128 ||
    !B64URL_PATTERN.test(proof.pk) ||
    !B64URL_PATTERN.test(proof.nonce) ||
    !B64URL_PATTERN.test(proof.sig)
  ) {
    return invalid('room proof encoding invalid');
  }

  const pkBuf = Buffer.from(proof.pk, 'base64url');
  if (pkBuf.length !== 65 || pkBuf[0] !== 0x04) {
    return invalid('room proof public key invalid');
  }

  const expectedRoom = Buffer.from(roomIdFromPublicKeyBytes(pkBuf), 'utf8');
  const actualRoom = Buffer.from(roomId, 'utf8');
  if (expectedRoom.length !== actualRoom.length || !timingSafeEqual(expectedRoom, actualRoom)) {
    return invalid('room proof does not match roomId');
  }

  if (Math.abs(now - proof.ts) > ROOM_PROOF_MAX_SKEW_MS) {
    return invalid('desktop clock differs from the relay clock by more than 5 minutes', 'ROOM_PROOF_CLOCK');
  }

  const sigBuf = Buffer.from(proof.sig, 'base64url');
  if (sigBuf.length !== 64) {
    return invalid('room proof signature length invalid');
  }

  const x = pkBuf.subarray(1, 33).toString('base64url');
  const y = pkBuf.subarray(33, 65).toString('base64url');
  try {
    const pubKey = createPublicKey({ key: { kty: 'EC', crv: 'P-256', x, y }, format: 'jwk' });
    const msg = Buffer.from(`fuyu-room-proof/v2|${roomId}|${deviceId}|${proof.ts}|${proof.nonce}`, 'utf8');
    if (!verify('sha256', msg, { key: pubKey, dsaEncoding: 'ieee-p1363' }, sigBuf)) {
      return invalid('room proof signature invalid');
    }
  } catch {
    return invalid('room proof verification failed');
  }

  if (replayGuard && !replayGuard.consume(roomId, proof.nonce)) {
    return invalid('room proof replayed');
  }

  return { ok: true };
}

export function createNodeRoomCredentials() {
  const { privateKey, publicKey } = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
  const jwk = publicKey.export({ format: 'jwk' });
  const pkBuf = Buffer.concat([Buffer.from([0x04]), Buffer.from(jwk.x, 'base64url'), Buffer.from(jwk.y, 'base64url')]);
  const pk = pkBuf.toString('base64url');
  const roomId = roomIdFromPublicKeyBytes(pkBuf);
  const signProof = (deviceId, ts = Date.now(), nonce = randomBytes(16).toString('base64url')) => {
    const msg = Buffer.from(`fuyu-room-proof/v2|${roomId}|${deviceId}|${ts}|${nonce}`, 'utf8');
    const sig = sign('sha256', msg, { key: privateKey, dsaEncoding: 'ieee-p1363' }).toString('base64url');
    return { v: 2, pk, ts, nonce, sig };
  };
  return { roomId, pk, signProof };
}
