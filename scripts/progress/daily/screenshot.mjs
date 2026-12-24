import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

const WIDTH = 1080;
const BROWSERS = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
];

export function screenshot(html, png, scale = 1.5) {
  const browser = process.env.CHROME_PATH ?? BROWSERS.find((file) => existsSync(file));
  if (!browser) throw new Error("没找到 Chrome 或 Edge，设一下 CHROME_PATH");
  const work = mkdtempSync(path.join(tmpdir(), "fuyu-daily-"));
  try {
    const page = path.join(work, "card.html");
    writeFileSync(page, html);
    const run = (args) => {
      const result = spawnSync(browser, ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", "--no-default-browser-check", `--user-data-dir=${path.join(work, "profile")}`, "--virtual-time-budget=3000", ...args, pathToFileURL(page).href], { encoding: "utf8", timeout: 60_000, windowsHide: true, maxBuffer: 1 << 26 });
      if (result.error) throw new Error(`浏览器没跑完：${result.error.message}`);
      return result.stdout;
    };
    const height = Number(/data-height="(\d+)"/.exec(run([`--window-size=${WIDTH},2000`, "--dump-dom"]))?.[1]);
    if (!height) throw new Error("量不出图的高度");
    run([`--window-size=${WIDTH},${height}`, `--force-device-scale-factor=${scale}`, `--screenshot=${png}`]);
    if (!existsSync(png)) throw new Error("浏览器没写出图片");
    return height;
  } finally {
    rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
  }
}
