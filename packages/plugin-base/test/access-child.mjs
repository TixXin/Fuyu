import { startHost } from "@fuyu/plugin-base/host";

const [dir, mode] = process.argv.slice(2);
const host = await startHost({ dir, accessSaveMs: 20 });
await host.settle();
if (mode === "run") {
  await globalThis.accessDone;
  await new Promise((resolve) => setTimeout(resolve, 200));
  process.stdout.write(`${JSON.stringify(host.access("e"))}\n`);
  process.stdin.resume();
  process.stdin.once("end", () => process.exit(0));
  setTimeout(() => process.exit(0), 60_000).unref();
} else {
  process.stdout.write(`${JSON.stringify(host.access("e"))}\n`);
  await host.stop();
}
