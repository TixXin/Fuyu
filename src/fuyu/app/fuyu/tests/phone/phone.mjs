import { createInterface } from "node:readline";
import { candidatesFor, createIdentity, decodePairing, MobileClient } from "../../../../../../packages/mobile-client/src/index.mjs";
import { createRelayServer } from "../../../../../../packages/mobile-relay/src/relay.mjs";

let phone = null;
let endpoints = null;
let relay = null;
const heard = [];

function reachable(kind) {
  const local = (url) => {
    const at = new URL(url);
    at.hostname = "127.0.0.1";
    return at.href;
  };
  const lan = (endpoints.lan ?? []).slice(0, 1).map(local);
  return candidatesFor(kind === "relay" ? { relay: endpoints.relay } : { lan });
}

async function connect(kind, options) {
  const result = await phone.connect(reachable(kind), options);
  endpoints = result.welcome.endpoints ?? endpoints;
  return { kind: result.kind, desktop: result.welcome.desktop, lan: endpoints.lan, room: endpoints.relay?.room };
}

const deeds = {
  async relay() {
    relay = createRelayServer({ env: {}, config: { port: 0, host: "127.0.0.1" } });
    const { port } = await relay.listen();
    return `ws://127.0.0.1:${port}/ws`;
  },
  async pair({ code, kind, id }) {
    const read = decodePairing(code);
    const identity = await createIdentity();
    phone = new MobileClient({ identity, deviceId: id, deviceName: "Test phone", desktop: read.desktop });
    for (const event of ["todos.changed", "agents.changed", "approvals.arrived"]) phone.on(event, (data) => heard.push([event, data]));
    endpoints = read.endpoints;
    return connect(kind, { pairingToken: read.token });
  },
  again: ({ kind }) => connect(kind, {}),
  ask: ({ method, params }) => phone.request(method, params ?? {}),
  connected: async () => phone.connected,
  heard: async () => heard.splice(0),
  async leave() {
    phone.close();
    return null;
  },
};

for await (const line of createInterface({ input: process.stdin })) {
  const asked = JSON.parse(line);
  let answer;
  try {
    answer = { ok: (await deeds[asked.do](asked)) ?? null };
  } catch (error) {
    answer = { error: error.code ?? error.message };
  }
  process.stdout.write(`${JSON.stringify(answer)}\n`);
}
phone?.close();
await relay?.close();
process.exit(0);
