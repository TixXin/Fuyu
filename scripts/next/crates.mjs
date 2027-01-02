import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const MANIFEST = "src/fuyu/Cargo.toml";
const FIRST = ["fuyu-view", "fuyu-api", "fuyu-plugin", "fuyu-system-base", "fuyu-libs-edits"];
const TEN_MINUTES = 10 * 60 * 1000;

function packagesIn(root) {
  const done = spawnSync("cargo", ["metadata", "--no-deps", "--format-version", "1", "--manifest-path", path.join(root, MANIFEST)], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  if (done.status !== 0) throw new Error(done.stderr);
  return JSON.parse(done.stdout).packages;
}

export function publishOrder(packages, first = FIRST) {
  const names = new Set(packages.map(({ name }) => name));
  const waiting = new Map(packages.map(({ name, dependencies }) => [name, dependencies.map((one) => one.name).filter((one) => names.has(one))]));
  const rank = (name) => (first.includes(name) ? first.indexOf(name) : first.length);
  const order = [];
  while (waiting.size > 0) {
    const ready = [...waiting].filter(([, needs]) => needs.every((one) => !waiting.has(one))).map(([name]) => name);
    if (ready.length === 0) throw new Error(`这几个包互相依赖，排不出先后：${[...waiting.keys()].join("、")}`);
    const next = ready.sort((left, right) => rank(left) - rank(right) || left.localeCompare(right))[0];
    order.push(next);
    waiting.delete(next);
  }
  return order;
}

async function isPublished(name, version) {
  const answer = await fetch(`https://index.crates.io/${name.slice(0, 2)}/${name.slice(2, 4)}/${name}`, { cache: "no-store" });
  if (answer.status === 404) return false;
  if (!answer.ok) throw new Error(`查 ${name} 时 crates.io 回了 ${answer.status}`);
  return (await answer.text()).split("\n").filter(Boolean).some((line) => JSON.parse(line).vers === version);
}

async function publish(name, from) {
  for (;;) {
    const done = spawnSync("cargo", ["publish", "--no-verify", "--manifest-path", path.join(from, MANIFEST), "-p", name], { encoding: "utf8" });
    if (done.status === 0) return;
    if (!/\b429\b|too many/i.test(done.stderr)) throw new Error(`${name} 没发出去：\n${done.stderr}`);
    console.log(`crates.io 限制新包的速度，${new Date(Date.now() + TEN_MINUTES).toLocaleTimeString("zh-CN")} 再试 ${name}。可以随时按 Ctrl+C，下次接着发。`);
    await new Promise((resolve) => setTimeout(resolve, TEN_MINUTES));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const { values } = parseArgs({ options: { from: { type: "string" }, only: { type: "string" }, list: { type: "boolean" } } });
  if (!values.from) {
    console.error("用法：node scripts/next/crates.mjs --from <发布标签的检出> [--only <前几个>] [--list]");
    process.exit(2);
  }
  const from = path.resolve(values.from);
  const wanted = new Set(packagesIn(ROOT).filter((one) => one.publish?.length !== 0).map(({ name }) => name));
  const packages = packagesIn(from).filter(({ name }) => wanted.has(name));
  const versions = new Map(packages.map(({ name, version }) => [name, version]));
  const order = publishOrder(packages).slice(0, values.only ? Number(values.only) : undefined);
  for (const [at, name] of order.entries()) {
    const label = `${at + 1}/${order.length} ${name} ${versions.get(name)}`;
    if (await isPublished(name, versions.get(name))) console.log(`${label} 已经有了`);
    else if (values.list) console.log(`${label} 要发`);
    else {
      await publish(name, from);
      console.log(`${label} 发好了`);
    }
  }
}
