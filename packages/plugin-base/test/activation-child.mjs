import { startHost } from "@fuyu/plugin-base/host";

const host = await startHost({ dir: process.argv[2] });
await host.settle();
const state = () => host.status().find((plugin) => plugin.id === "@ann/lazy")?.state ?? null;
const before = state();
const answer = await host.serviceHub.invoke("ann.lazy/v1", "ping", null, { plugin: "someone" });
process.stdout.write(`${JSON.stringify({ before, answer, after: state() })}\n`);
process.stdin.resume();
process.stdin.once("end", () => process.exit(0));
setTimeout(() => process.exit(0), 60_000).unref();
