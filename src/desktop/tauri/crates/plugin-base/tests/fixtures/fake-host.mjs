import { createInterface } from "node:readline";

const mode = process.env.FAKE_HOST_MODE ?? "ok";
const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);

if (mode === "exit-at-once") process.exit(3);

let hanging = false;
let lateMs = 0;
let dropPings = 0;
let droppedPings = 0;
let answeredPings = 0;
let asked = 0;
let dying = null;
const asking = new Map();
createInterface({ input: process.stdin })
  .on("line", (line) => {
    const message = JSON.parse(line);
    if (hanging) return;
    if (message.method === "progress" && message.params?.id === dying) process.exit(6);
    if (message.method === undefined && asking.has(message.id)) {
      const original = asking.get(message.id);
      asking.delete(message.id);
      send({ id: original, result: message.error ? { error: message.error } : { result: message.result } });
    }
    if (message.method === "ask") {
      const id = `h-${++asked}`;
      asking.set(id, message.id);
      send({ id, method: message.params.method, params: message.params.params ?? null });
    }
    if (message.method === "ask-then-die") {
      dying = `h-${++asked}`;
      send({ id: dying, method: message.params.method, params: message.params.params ?? null });
    }
    if (message.method === "ping") {
      if (dropPings > 0) {
        dropPings -= 1;
        droppedPings += 1;
      } else {
        answeredPings += 1;
        setTimeout(() => send({ id: message.id, result: { at: Date.now() } }), lateMs);
      }
    }
    if (message.method === "drop-pings") {
      dropPings = Number(message.params?.count ?? 1);
      send({ id: message.id, result: { dropPings } });
    }
    if (message.method === "answer-late") {
      lateMs = Number(message.params?.ms ?? 0);
      send({ id: message.id, result: { lateMs } });
    }
    if (message.method === "who") send({ id: message.id, result: { pid: process.pid, droppedPings, answeredPings } });
    if (message.method === "stop") {
      send({ id: message.id, result: true });
      setImmediate(() => process.exit(0));
    }
    if (message.method === "die") process.exit(5);
    if (message.method === "die-with-stderr") {
      const marker = String(message.params?.marker ?? "fatal: last-line-before-exit");
      for (let idx = 0; idx < 40; idx += 1) {
        process.stderr.write(`crash-padding-${idx}\n`);
      }
      process.stderr.write(`${marker}\n`);
      process.exit(1);
    }
    if (message.method === "hang") {
      send({ id: message.id, result: true });
      hanging = true;
    }
  })
  .on("close", () => process.exit(0));

process.stderr.write("fake host started\n");
const delay = ["slow-ready", "progress-forever", "same-step"].includes(mode) ? 60000 : mode === "progress-ready" ? 6000 : mode === "late-ready" ? 1500 : 0;
if (mode === "same-step") setInterval(() => send({ method: "starting", params: { step: "plugins" } }), 100);
if (mode.startsWith("progress-")) {
  let step = 0;
  const reporting = setInterval(() => send({ method: "starting", params: { step: `step-${++step}` } }), 100);
  setTimeout(() => clearInterval(reporting), delay);
}
setTimeout(() => send({ method: "ready", params: { protocol: Number(process.env.FAKE_HOST_PROTOCOL ?? 2), pid: process.pid, mode } }), delay);
setInterval(() => {}, 1000);
