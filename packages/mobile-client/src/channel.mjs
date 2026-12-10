import { aesOpen, aesSeal } from "./crypto.mjs";
import { fromBase64Url, fromUtf8, toBase64Url, utf8 } from "./encoding.mjs";

export const DIRECTION = Object.freeze({ toDesktop: 1, toMobile: 2 });
export const CHANNEL_ALG = "aes-256-gcm";

export class ChannelError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "ChannelError";
    this.code = code;
  }
}

export function frameIv(direction, seq) {
  const iv = new Uint8Array(12);
  const view = new DataView(iv.buffer);
  view.setUint32(0, direction);
  view.setBigUint64(4, BigInt(seq));
  return iv;
}

function additionalData(direction, seq, aad) {
  return utf8(`fuyu-mobile/1|${direction}|${seq}|${aad ?? ""}`);
}

export async function sealFrame(key, direction, seq, message, options = {}) {
  const iv = frameIv(direction, seq);
  const data = await aesSeal(key, iv, utf8(JSON.stringify(message)), additionalData(direction, seq, options.aad));
  const envelope = { type: "cipher", alg: CHANNEL_ALG, seq, iv: toBase64Url(iv), data: toBase64Url(data) };
  if (options.aad !== undefined) envelope.aad = options.aad;
  if (options.to !== undefined) envelope.to = options.to;
  return envelope;
}

export async function openFrame(key, direction, envelope) {
  if (!envelope || envelope.type !== "cipher" || typeof envelope.data !== "string" || typeof envelope.iv !== "string") {
    throw new ChannelError("BAD_FRAME", "not a cipher envelope");
  }
  const seq = envelope.seq;
  if (!Number.isSafeInteger(seq) || seq < 0) throw new ChannelError("BAD_FRAME", "missing sequence number");
  const iv = frameIv(direction, seq);
  if (envelope.iv !== toBase64Url(iv)) throw new ChannelError("BAD_FRAME", "nonce does not match sequence");
  let plain;
  try {
    plain = await aesOpen(key, iv, fromBase64Url(envelope.data), additionalData(direction, seq, envelope.aad));
  } catch {
    throw new ChannelError("DECRYPT", "frame failed authentication");
  }
  try {
    return JSON.parse(fromUtf8(plain));
  } catch {
    throw new ChannelError("BAD_FRAME", "frame payload is not json");
  }
}

export class SecureChannel {
  constructor({ sendKey, recvKey, sendDirection, recvDirection, nextSendSeq = 0, lastRecvSeq = -1 }) {
    this.sendKey = sendKey;
    this.recvKey = recvKey;
    this.sendDirection = sendDirection;
    this.recvDirection = recvDirection;
    this.nextSendSeq = nextSendSeq;
    this.lastRecvSeq = lastRecvSeq;
    this.queue = Promise.resolve();
    this.sendQueue = Promise.resolve();
  }

  seal(message, options = {}) {
    const run = this.sendQueue.then(() => {
      const seq = this.nextSendSeq++;
      if (seq > Number.MAX_SAFE_INTEGER - 1) throw new ChannelError("EXHAUSTED", "sequence space exhausted");
      return sealFrame(this.sendKey, this.sendDirection, seq, message, options);
    });
    this.sendQueue = run.catch(() => undefined);
    return run;
  }

  open(envelope) {
    const run = this.queue.then(async () => {
      if (!Number.isSafeInteger(envelope?.seq) || envelope.seq <= this.lastRecvSeq) {
        throw new ChannelError("REPLAY", "frame sequence is not newer than the last one");
      }
      const message = await openFrame(this.recvKey, this.recvDirection, envelope);
      this.lastRecvSeq = envelope.seq;
      return message;
    });
    this.queue = run.catch(() => undefined);
    return run;
  }
}
