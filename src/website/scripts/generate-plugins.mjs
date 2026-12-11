import { readFile, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { buildPluginsData, INDEX_URL } from "./market-data.mjs";
import { localizeIcons } from "./plugin-icons.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUTPUT = resolve(ROOT, "src/data/plugins.generated.json");
const PUBLIC_DIR = resolve(ROOT, "public");
const TIMEOUT_MS = 20_000;

async function readIndex(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(TIMEOUT_MS), headers: { accept: "application/json" } });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.json();
}

async function readLocal(path) {
  return JSON.parse(await readFile(path, "utf8"));
}

async function main() {
  const source = process.env.FUYU_MARKET_INDEX || INDEX_URL;
  const offline = process.argv.includes("--offline") || process.env.FUYU_WEBSITE_OFFLINE === "1";
  if (offline) {
    console.log("plugins: offline, keeping the committed snapshot");
    return;
  }
  try {
    const doc = /^https?:/.test(source) ? await readIndex(source) : await readLocal(source);
    const data = buildPluginsData(doc, source);
    data.plugins = await localizeIcons(data.plugins, { publicDir: PUBLIC_DIR, log: (line) => console.warn(`plugins: ${line}`) });
    const next = `${JSON.stringify(data, null, 2)}\n`;
    const previous = await readFile(OUTPUT, "utf8").catch(() => "");
    if (previous !== next) await writeFile(OUTPUT, next);
    console.log(`plugins: ${data.plugins.length} from ${source} (serial ${data.serial})${previous === next ? ", unchanged" : ", snapshot updated"}`);
  } catch (error) {
    const kept = await readFile(OUTPUT, "utf8").then(() => true, () => false);
    if (!kept) {
      console.error(`plugins: cannot read the market index (${error.message}) and there is no snapshot`);
      process.exitCode = 1;
      return;
    }
    console.warn(`plugins: cannot read the market index (${error.message}), keeping the committed snapshot`);
  }
}

await main();
