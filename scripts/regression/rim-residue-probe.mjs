import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { inflateSync } from "node:zlib";
import { connect, PIPE_STDIO } from "./cdp.mjs";
import { withRegressionVite } from "./run-regression.mjs";

const EDGES = ["C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe"];
const root = process.cwd();
const cycles = Number(process.env.RIM_CYCLES ?? 8);
const out = path.join(root, "node_modules/.cache/rim-residue");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function decode(base64) {
  const file = Buffer.from(base64, "base64");
  const chunks = [];
  let width = 0, height = 0, channels = 4;
  for (let at = 8; at < file.length;) {
    const size = file.readUInt32BE(at);
    const type = file.toString("latin1", at + 4, at + 8);
    const data = file.subarray(at + 8, at + 8 + size);
    if (type === "IHDR") { width = data.readUInt32BE(0); height = data.readUInt32BE(4); channels = data[9] === 6 ? 4 : 3; }
    if (type === "IDAT") chunks.push(data);
    at += size + 12;
  }
  const raw = inflateSync(Buffer.concat(chunks));
  const row = width * channels;
  const pixels = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    for (let i = 0; i < row; i++) {
      const left = i >= channels ? pixels[y * row + i - channels] : 0;
      const up = y > 0 ? pixels[(y - 1) * row + i] : 0;
      const corner = y > 0 && i >= channels ? pixels[(y - 1) * row + i - channels] : 0;
      const guess = left + up - corner;
      const [a, b, c] = [Math.abs(guess - left), Math.abs(guess - up), Math.abs(guess - corner)];
      const add = filter === 1 ? left : filter === 2 ? up : filter === 3 ? (left + up) >> 1 : filter === 4 ? (a <= b && a <= c ? left : b <= c ? up : corner) : 0;
      pixels[y * row + i] = raw[y * (row + 1) + 1 + i] + add;
    }
  }
  return { width, height, at: (x, y) => { const i = y * row + x * channels; return [pixels[i], pixels[i + 1], pixels[i + 2], channels === 4 ? pixels[i + 3] : 255]; } };
}

function leftovers(before, after, box) {
  const right = Math.round((box.x + box.width) * box.dpr), bottom = Math.round((box.y + box.height) * box.dpr);
  const left = Math.round(box.x * box.dpr), top = Math.round(box.y * box.dpr);
  const spots = [];
  for (let y = 0; y < before.height; y++) for (let x = 0; x < before.width; x++) {
    const inside = x >= left && x < right && y >= top && y < bottom;
    const nearSide = x - left < 3 || right - 1 - x < 3;
    const nearEnd = y - top < 4 || bottom - 1 - y < 4;
    if (inside && !(nearSide && nearEnd)) continue;
    const a = before.at(x, y), b = after.at(x, y);
    if (Math.max(...a.map((value, i) => Math.abs(value * (i < 3 ? a[3] / 255 : 1) - b[i] * (i < 3 ? b[3] / 255 : 1)))) > 24) spots.push({ inside, dx: x - left < right - x ? x - left : x - right + 1, dy: y - top < bottom - y ? y - top : y - bottom + 1, color: a.join(",") });
  }
  return spots;
}

const browserPath = process.env.CHROME_PATH ?? EDGES.find(existsSync);
const software = process.argv.includes("--software");
const profile = mkdtempSync(path.join(tmpdir(), "fly-regression-"));
mkdirSync(out, { recursive: true });

await withRegressionVite(root, "island/rim-residue.html", async (base) => {
  const browser = spawn(browserPath, ["--headless=new", ...(software ? ["--disable-gpu"] : ["--enable-gpu-rasterization", "--ignore-gpu-blocklist"]), "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--remote-debugging-pipe", `--user-data-dir=${profile}`, "--window-size=900,600", "about:blank"], { stdio: PIPE_STDIO });
  let log = "";
  browser.stderr.on("data", (chunk) => { log = (log + chunk).slice(-3000); });
  const session = await connect(browser, () => log, 60_000);
  const run = async (expression) => {
    const { result, exceptionDetails } = await session.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const shot = async () => (await session.send("Page.captureScreenshot", { format: "png", fromSurface: true, captureBeyondViewport: false })).data;
  try {
    for (const dpr of [1, 1.25, 1.5]) for (const query of dpr === 1 ? ["", "rim=0", "motion=lively", "motion=spring", "motion=pop", "width=81"] : [""]) {
      await session.freshPage();
      await session.send("Emulation.setDeviceMetricsOverride", { width: 820, height: 460, deviceScaleFactor: dpr, mobile: false });
      await session.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
      await session.send("Page.navigate", { url: `${base}island/rim-residue.html?${query}` });
      for (let i = 0; i < 100 && !(await run("Boolean(window.rimProbe?.ready())")); i++) await sleep(100);
      if (dpr === 1 && query === "") console.log(await run("rimProbe.renderer()"));
      await sleep(600);
      let dirty = 0;
      const seen = new Map();
      for (let cycle = 0; cycle < cycles; cycle++) {
        await run('rimProbe.mode("expanded")');
        await sleep(900);
        await run('rimProbe.mode("collapsed")');
        await sleep(1500);
        const box = await run("rimProbe.box()");
        if (!box.rim.startsWith("shape(")) throw new Error(`描边没画出来：${JSON.stringify(box)}`);
        const before = await shot();
        await run("rimProbe.repaint()");
        await sleep(200);
        const spots = leftovers(decode(before), decode(await shot()), box);
        if (cycle === 0 && query === "") console.log(`dpr ${dpr} box ${JSON.stringify(box)}`);
        if (spots.length === 0) continue;
        dirty += 1;
        for (const { inside, dx, dy } of spots) { const key = inside ? `岛内角 ${dx},${dy}` : `岛外 ${dx},${dy}`; seen.set(key, (seen.get(key) ?? 0) + 1); }
        const name = `${software ? "sw" : "gpu"}-${dpr}-${query.replace("=", "") || "aurora"}-${cycle}`;
        writeFileSync(path.join(out, `${name}.png`), Buffer.from(before, "base64"));
        if (dirty <= 1) console.log(`  ${name}: ${JSON.stringify(spots.slice(0, 6))}\nPNG ${name} ${before}`);
      }
      console.log(`${software ? "software" : "gpu"} dpr=${dpr} ${query || "aurora"}: ${dirty}/${cycles} 次有残影 ${JSON.stringify(Object.fromEntries([...seen].sort((a, b) => b[1] - a[1]).slice(0, 12)))}`);
    }
  } finally {
    session.close();
    browser.kill();
  }
});
await sleep(300);
try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch {}
process.exit(0);
