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

function lopsided(image, box) {
  const right = Math.round((box.x + box.width) * box.dpr), left = Math.round(box.x * box.dpr);
  const top = Math.round(box.y * box.dpr), bottom = Math.round((box.y + box.height) * box.dpr);
  const spots = [];
  for (let y = top - 4; y < bottom + 24; y++) for (let d = -14; d < 24; d++) {
    if (d < 0 && y < bottom) continue;
    const near = image.at(left - 1 - d, y)[3], far = image.at(right + d, y)[3];
    if (Math.abs(far - near) > 24) spots.push({ dx: d + 1, dy: y - top, near, far });
  }
  return spots;
}

const browserPath = process.env.CHROME_PATH ?? EDGES.find(existsSync);
const cases = (process.env.RIM_CASES ?? "1@,1@rim=0,1@motion=lively,1@motion=spring,1@motion=pop,1@width=81,1.25@,1.5@").split(",").map((entry) => { const [dpr, query = ""] = entry.split("@"); return { dpr: Number(dpr), query }; });
const variants = (process.env.RIM_FLAGS ?? "").split("|").map((flags) => flags.trim());
const parallel = Number(process.env.RIM_PARALLEL ?? 3);
mkdirSync(out, { recursive: true });

async function probe(base, flags) {
  const profile = mkdtempSync(path.join(tmpdir(), "fly-regression-"));
  const software = flags.includes("--disable-gpu");
  const browser = spawn(browserPath, ["--headless=new", ...(software ? [] : ["--enable-gpu-rasterization", "--ignore-gpu-blocklist"]), "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--remote-debugging-pipe", `--user-data-dir=${profile}`, "--window-size=900,600", ...flags.split(" ").filter(Boolean), "about:blank"], { stdio: PIPE_STDIO });
  const label = flags || "default";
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
    await session.freshPage();
    await session.send("Page.navigate", { url: "chrome://gpu" });
    await sleep(2500);
    const gpu = await run("(function text(node) { return [...node.childNodes].map((child) => child.nodeType === 3 ? child.data : text(child.shadowRoot ?? child)).join(' '); })(document.documentElement)");
    console.log(`[${label}] ${[...gpu.matchAll(/(Rasterization|Skia Graphite|Skia Backend|Direct Rendering Display Compositor|GPU0)\s*:?\s*([^\n]{1,70})/g)].slice(0, 6).map((match) => match[0].replace(/\s+/g, " ").trim()).join(" | ")}`);
    for (const { dpr, query } of cases) {
      await session.freshPage();
      await session.send("Emulation.setDeviceMetricsOverride", { width: 820, height: 460, deviceScaleFactor: dpr, mobile: false });
      await session.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
      await session.send("Page.navigate", { url: `${base}island/rim-residue.html?${query}` });
      const deadline = Date.now() + 90_000;
      while (!(await run("Boolean(window.rimProbe?.ready())"))) {
        if (Date.now() > deadline) throw new Error("the probe page did not get ready");
        await sleep(100);
      }
      if (query === cases[0].query && dpr === cases[0].dpr) console.log(`[${label}] ${await run("rimProbe.renderer()")}`);
      await sleep(600);
      let dirty = 0, uneven = 0;
      const seen = new Map();
      for (let cycle = 0; cycle < cycles; cycle++) {
        await run('rimProbe.mode("expanded")');
        await sleep(700);
        await run('rimProbe.mode("collapsed")');
        await sleep(700);
        const box = await run("rimProbe.box()");
        if (!box.rim.startsWith("shape(")) throw new Error(`rim missing: ${JSON.stringify(box)}`);
        if (query.includes("plant=1")) await run("rimProbe.plant()");
        const before = await shot();
        await run("rimProbe.repaint()");
        await sleep(100);
        const image = decode(before);
        const spots = leftovers(image, decode(await shot()), box), sides = lopsided(image, box);
        if (cycle === 0) console.log(`[${label}] dpr ${dpr} ${query} box ${JSON.stringify([box.x, box.y, box.width, box.height])}`);
        if (spots.length > 0) dirty += 1;
        if (sides.length > 0) uneven += 1;
        for (const { inside, dx, dy } of spots) { const key = `${inside ? "corner" : "outside"} ${dx},${dy}`; seen.set(key, (seen.get(key) ?? 0) + 1); }
        if ((spots.length > 0 || sides.length > 0) && dirty + uneven <= 2) {
          const name = `${label.replace(/[^a-z0-9]+/gi, "-")}-${dpr}-${query.replace("=", "") || "aurora"}-${cycle}`;
          writeFileSync(path.join(out, `${name}.png`), Buffer.from(before, "base64"));
          console.log(`  ${name}: ${JSON.stringify(spots.slice(0, 4))} ${JSON.stringify(sides.slice(0, 4))}`);
        }
      }
      console.log(`RESULT [${label}] dpr=${dpr} ${query || "aurora"}: stale ${dirty}/${cycles} uneven ${uneven}/${cycles} ${JSON.stringify(Object.fromEntries([...seen].sort((a, b) => b[1] - a[1]).slice(0, 8)))}`);
    }
  } finally {
    session.close();
    browser.kill();
    await sleep(300);
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch {}
  }
}

await withRegressionVite(root, "island/rim-residue.html", async (base) => {
  const queue = [...variants];
  await Promise.all(Array.from({ length: Math.min(parallel, queue.length) }, async () => {
    while (queue.length > 0) {
      const flags = queue.shift();
      try { await probe(base, flags); } catch (error) { console.log(`FAILED [${flags || "default"}] ${String(error?.message ?? error).slice(0, 300)}`); }
    }
  }));
});
process.exit(0);
