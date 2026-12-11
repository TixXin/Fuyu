import assert from "node:assert/strict";
import { createSocket } from "node:dgram";
import { test } from "node:test";
import { answersFor, encodeQuery, encodeResponse, lanAddresses, parseMessage, serviceRecords, SERVICE_TYPE, startAnnouncer, TYPE } from "../src/node/index.mjs";
import { discoveryTxt, readDiscovered } from "../src/index.mjs";

const records = serviceRecords({ instance: "desk-0001", host: "fuyu-desk-0001.local", port: 47821, txt: ["v=1", "id=desk-0001", "n=Mac", "pk=BPkey"], addresses: ["192.168.3.37"] });

test("a browse for the service type is answered with the instance, its port, its TXT and its address in one packet", () => {
  const reply = answersFor([{ name: SERVICE_TYPE, type: TYPE.PTR }], records);
  const parsed = parseMessage(Buffer.from(encodeResponse(reply)));
  assert.equal(parsed.response, true);
  const byType = (type) => parsed.records.filter((record) => record.type === type);
  assert.deepEqual(byType(TYPE.PTR).map((record) => record.data), [`desk-0001.${SERVICE_TYPE}`]);
  assert.deepEqual(byType(TYPE.SRV)[0].data, { port: 47821, target: "fuyu-desk-0001.local" });
  assert.deepEqual(byType(TYPE.TXT)[0].data, ["v=1", "id=desk-0001", "n=Mac", "pk=BPkey"]);
  assert.deepEqual(byType(TYPE.A).map((record) => record.data), ["192.168.3.37"]);
});

test("questions about other services, other hosts or record types it does not have get no answer", () => {
  assert.equal(answersFor([{ name: "_airplay._tcp.local", type: TYPE.PTR }], records), null);
  assert.equal(answersFor([{ name: "other.local", type: TYPE.A }], records), null);
  assert.equal(answersFor([{ name: SERVICE_TYPE, type: TYPE.SRV }], records), null);
});

test("names are matched case-insensitively and a resolve asks only for SRV and TXT", () => {
  const reply = answersFor([{ name: `DESK-0001.${SERVICE_TYPE.toUpperCase()}`, type: TYPE.ANY }], records);
  assert.deepEqual(reply.answers.map((record) => record.type).sort(), [TYPE.SRV, TYPE.TXT].sort());
  assert.deepEqual(reply.additionals.map((record) => record.type), [TYPE.A]);
});

test("compressed names in a query are read, and a pointer loop or a short packet is refused", () => {
  const plain = Buffer.from(encodeQuery([{ name: SERVICE_TYPE, type: TYPE.PTR }]));
  const pointer = Buffer.from([0xc0, 12, 0, TYPE.A, 0, 1]);
  const twoQuestions = Buffer.concat([plain, pointer]);
  twoQuestions.writeUInt16BE(2, 4);
  assert.deepEqual(parseMessage(twoQuestions).questions.map((question) => question.name), [SERVICE_TYPE, SERVICE_TYPE]);
  const loop = Buffer.concat([Buffer.from([0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]), Buffer.from([0xc0, 12, 0, 1, 0, 1])]);
  assert.throws(() => parseMessage(loop), /pointer/);
  assert.throws(() => parseMessage(Buffer.from([0, 0, 0])), /too short/);
});

test("only private LAN addresses are advertised, never loopback, Tailscale, Docker or public ones", () => {
  const interfaces = {
    lo0: [{ address: "127.0.0.1", family: "IPv4", internal: true }],
    en0: [{ address: "192.168.3.37", family: "IPv4", internal: false }, { address: "fe80::1", family: "IPv6", internal: false }],
    utun4: [{ address: "100.84.0.2", family: "IPv4", internal: false }],
    docker0: [{ address: "172.17.0.1", family: "IPv4", internal: false }],
    en5: [{ address: "203.0.113.9", family: "IPv4", internal: false }],
    en6: [{ address: "10.0.0.8", family: "IPv4", internal: false }],
  };
  assert.deepEqual(lanAddresses(interfaces), ["192.168.3.37", "10.0.0.8"]);
});

test("a query sent straight to the responder gets a unicast reply with its id and the desktop's details", async (t) => {
  const announcer = startAnnouncer({ desktopId: "desk-loop-0001", name: "Loop Mac", publicKey: "BPloop", port: 47821, addresses: () => ["192.168.50.2"], mdnsPort: 0, multicast: false });
  t.after(() => announcer.close());
  const port = await announcer.ready;
  const asker = createSocket("udp4");
  t.after(() => asker.close());
  await new Promise((resolve) => asker.bind(0, "127.0.0.1", resolve));
  const reply = new Promise((resolve) => asker.once("message", (packet) => resolve(parseMessage(packet))));
  asker.send(Buffer.from(encodeQuery([{ name: SERVICE_TYPE, type: TYPE.PTR }], 4242)), port, "127.0.0.1");
  const message = await reply;
  assert.equal(message.id, 4242);
  const txt = message.records.find((record) => record.type === TYPE.TXT);
  assert.deepEqual(txt.data, ["v=1", "id=desk-loop-0001", "n=Loop Mac", "pk=BPloop"]);
  assert.ok(message.records.every((record) => record.ttl <= 10), "legacy unicast replies carry short TTLs");
  assert.equal(message.records.find((record) => record.type === TYPE.A).data, "192.168.50.2");
});

const KEY = `B${"k".repeat(86)}`;

test("what the desktop announces is what the phone reads back, from a TXT list or a key-value map", () => {
  const txt = discoveryTxt({ desktopId: "desk-found-01", name: "Tix 的 Mac\n", publicKey: KEY });
  const expected = { desktop: { id: "desk-found-01", publicKey: KEY, name: "Tix 的 Mac" }, endpoints: { lan: ["ws://192.168.3.37:47821/ws"], tailscale: [], relay: null } };
  assert.deepEqual(readDiscovered({ txt, addresses: ["192.168.3.37"], port: 47821 }), expected);
  const map = Object.fromEntries(txt.map((entry) => [entry.slice(0, entry.indexOf("=")), entry.slice(entry.indexOf("=") + 1)]));
  assert.deepEqual(readDiscovered({ txt: map, addresses: ["192.168.3.37"], port: 47821 }), expected);
});

test("a found service is ignored unless it speaks protocol 1 with a desktop id, a key and a private address", () => {
  const good = { txt: discoveryTxt({ desktopId: "desk-found-01", name: "Mac", publicKey: KEY }), addresses: ["10.0.0.8"], port: 47821 };
  assert.ok(readDiscovered(good));
  assert.equal(readDiscovered({ ...good, txt: good.txt.map((entry) => entry.replace("v=1", "v=2")) }), null);
  assert.equal(readDiscovered({ ...good, txt: good.txt.filter((entry) => !entry.startsWith("pk=")) }), null);
  assert.equal(readDiscovered({ ...good, txt: good.txt.map((entry) => entry.replace("id=desk-found-01", "id=a b")) }), null);
  assert.equal(readDiscovered({ ...good, port: 0 }), null);
  assert.equal(readDiscovered({ ...good, addresses: ["8.8.8.8", "127.0.0.1", "192.168.300.1", "fe80::1"] }), null);
  assert.deepEqual(readDiscovered({ ...good, addresses: ["8.8.8.8", "172.20.1.2", "172.20.1.2"] }).endpoints.lan, ["ws://172.20.1.2:47821/ws"]);
});
