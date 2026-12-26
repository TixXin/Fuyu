import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../../../../../../", import.meta.url);
const load = (path) => import(new URL(path, root));

const seen = [];
const { subtle } = globalThis.crypto;
const generateKey = subtle.generateKey.bind(subtle);
subtle.generateKey = async (...args) => {
  const pair = await generateKey(...args);
  const jwk = await subtle.exportKey("jwk", pair.privateKey);
  seen.push({ d: jwk.d, public: Buffer.from(await subtle.exportKey("raw", pair.publicKey)).toString("base64url") });
  return pair;
};
const agreed = [];
const deriveBits = subtle.deriveBits.bind(subtle);
subtle.deriveBits = async (how, key, bits) => {
  const out = await deriveBits(how, key, bits);
  if (how.name === "HKDF") agreed.push(Buffer.from(out).toString("base64url"));
  return out;
};
const sealed = [];
const encrypt = subtle.encrypt.bind(subtle);
subtle.encrypt = async (how, key, plain) => {
  const out = await encrypt(how, key, plain);
  const text = (bytes) => new TextDecoder().decode(bytes);
  sealed.push({ iv: Buffer.from(how.iv).toString("base64url"), bound: text(how.additionalData), plain: text(plain), data: Buffer.from(out).toString("base64url") });
  return out;
};

const old = await load("packages/mobile-client/src/index.mjs");
const { encodeQr } = await load("plugins/v3/official/mobile-bridge/src/qr.ts");

const NOW = 1_800_000_000_000;
const desktop = await old.createIdentity();
const phone = await old.createIdentity();
const [desktopKey, phoneKey] = seen.splice(0);

async function greeting(kind, extra) {
  seen.length = 0;
  agreed.length = 0;
  sealed.length = 0;
  const { envelope, state } = await old.createHello({
    identity: phone,
    desktop: { id: "desk-sample01", publicKey: desktop.publicKey },
    deviceId: "phone-sample01",
    deviceName: "Sample 手机 📱",
    now: NOW,
    ...extra,
  });
  const body = { desktop: { id: "desk-sample01", name: "Desk" }, endpoints: { lan: ["ws://192.168.1.5:47821/ws"], tailscale: [], relay: null } };
  const taken = await old.acceptHello({ identity: desktop, envelope, authorize: () => ({ ok: true }), welcome: body, now: NOW });
  const [phoneOnce, desktopOnce] = seen;
  const helloKey = agreed[0];
  const session = Buffer.from(agreed.at(-1), "base64url");
  const phoneSide = await old.finishHello(state, taken.reply);
  const up = [];
  const down = [];
  for (const said of [{ t: "req", id: 1, m: "desktop.about", p: {} }, { t: "req", id: 2, m: "agents.sessions" }]) up.push(await phoneSide.channel.seal(said));
  for (const said of [{ t: "res", id: 1, ok: true, r: { name: "桌面" } }, { t: "evt", n: "agents.changed", d: { approvals: true } }]) {
    down.push(await taken.channel.seal(said, { to: "phone-sample01" }));
  }
  return {
    kind,
    phoneOnce,
    desktopOnce,
    helloKey,
    toDesktop: session.subarray(0, 32).toString("base64url"),
    toMobile: session.subarray(32).toString("base64url"),
    hello: envelope,
    welcome: taken.reply,
    up,
    down,
    sealed: [...sealed],
  };
}

async function refusal() {
  seen.length = 0;
  agreed.length = 0;
  sealed.length = 0;
  const { envelope } = await old.createHello({ identity: phone, desktop: { publicKey: desktop.publicKey }, deviceId: "phone-sample01", deviceName: "", now: NOW });
  const taken = await old.acceptHello({ identity: desktop, envelope, authorize: () => ({ ok: false, reason: "not-paired" }), now: NOW });
  return { phoneOnce: seen[0], helloKey: agreed[0], hello: envelope, denied: taken.reply, sealed: [...sealed] };
}

const token = "sample-token-0123456789ABCDEFGH";
const endpoints = { lan: ["ws://192.168.1.5:47821/ws"], tailscale: ["ws://100.100.1.2:47821/ws"], relay: null };
const pairing = (relay, name) => ({
  name,
  relay,
  code: old.encodePairing({ desktop: { id: "desk-sample01", publicKey: desktop.publicKey, name }, endpoints: { ...endpoints, relay }, token, expiresAt: NOW + 300_000 }),
});

const phoneNonce = old.createPairNonce();
const desktopNonce = old.createPairNonce();
const roomSecret = await old.createRoomSecret();
const roomId = await old.deriveRoomId(roomSecret);

const codes = [
  pairing(null, "Desk"),
  pairing({ url: "wss://relay.example/ws", room: roomId }, "书房电脑"),
  pairing({ url: "wss://relay.example/ws", room: roomId, accessCode: "open sesame" }, "Desk"),
];
const pictures = ["fuyu", "x".repeat(150), codes[2].code, "x".repeat(1100), "x".repeat(1600), "x".repeat(2331)].map((text) => {
  const matrix = encodeQr(text);
  const bits = [];
  for (let y = 0; y < matrix.size; y++) for (let x = 0; x < matrix.size; x++) bits.push(matrix.dark(x, y));
  const bytes = Buffer.alloc(Math.ceil(bits.length / 8));
  bits.forEach((dark, at) => (bytes[at >> 3] |= dark ? 0x80 >> (at & 7) : 0));
  return { text, size: matrix.size, dark: bytes.toString("base64url") };
});

const sample = {
  note: "Made by make.mjs with the old packages/mobile-client. Every key here was made for this file only.",
  now: NOW,
  desktop: desktopKey,
  phone: phoneKey,
  greetings: [
    await greeting("known", {}),
    await greeting("token", { pairingToken: token }),
    await greeting("request", { request: true }),
    await greeting("commit", { pairCommit: await old.pairCommit("phone", phone.publicKey, phoneNonce) }),
  ],
  refusal: await refusal(),
  token,
  endpoints,
  codes,
  check: {
    phoneNonce,
    desktopNonce,
    phoneCommit: await old.pairCommit("phone", phone.publicKey, phoneNonce),
    desktopCommit: await old.pairCommit("desktop", desktop.publicKey, desktopNonce),
    code: await old.pairSasCode({ desktopPublicKey: desktop.publicKey, phonePublicKey: phone.publicKey, phoneNonce, desktopNonce }),
  },
  room: { secret: roomSecret, id: roomId, proof: await old.createRoomProof({ roomSecret, roomId, deviceId: "desk-sample01", now: NOW }) },
  fingerprint: await old.fingerprint(desktop.publicKey),
  txt: old.discoveryTxt({ desktopId: "desk-sample01", name: "Desk 书房", publicKey: desktop.publicKey }),
  pictures,
};
writeFileSync(fileURLToPath(new URL("old-wire.json", import.meta.url)), `${JSON.stringify(sample, null, 1)}\n`);
