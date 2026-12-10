import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { createServer } from "node:net";
import { constants, tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { auditLight, MIN_CONTRAST, SKIPPED_PAGES, pageName } from "./regression-contrast.mjs";
import { BUILTINS_OFF_PAGES } from "./regression/builtins-off-pages.mjs";
import { connect, PIPE_STDIO } from "./regression/cdp.mjs";
import { coverageRecorder, wantsCoverage } from "./regression/coverage.mjs";
import { checkPageMatrix, parseMatrixFlag, selectMatrixPages } from "./regression/matrix.mjs";
import { readPageTotalTimeoutMs, runPagesWithTimeout } from "./regression/page-timeout.mjs";
import { parseJobs, parseShard, readTimings, shardOf, slowestFirst } from "./regression/shards.mjs";
import { captureSnapshot, prepareSnapshotBrowser, settledSnapshot } from "./regression/snapshots.mjs";

export const PAGES = [
  "agent/agent-alert-card.html",
  "agent/agent-notice-stack.html?test=1",
  "agent/agent-alerts.html",
  "agent/agent-approvals.html",
  "agent/agent-asks.html",
  "agent/agent-test-notice.html",
  "agent/agent-sessions.html?test=1",
  "agent/agent-sessions-interact.html",
  "agent/agent-keep-awake.html",
  "agent/agent-list-motion.html",
  "calendar/calendar.html",
  "island/center-pattern.html?test=1",
  "island/jellyfish-styles.html",
  "agent/claude-usage.html?test=1",
  "agent/session-ring.html?test=1",
  "island/collapsed-message-animation.html?test=1",
  "island/collapsed-slots.html?test=1",
  "system/dev-build.html",
  "island/drag-grid.html?test=1",
  "island/notch-island.html?test=1",
  "island/notch-rim.html",
  "island/notch-settings.html",
  "island/island-forms.html?test=1",
  "island/bottom-island.html?test=1",
  "island/side-island.html?test=1",
  "island/side-dock.html?test=1",
  "timer/desktop-widgets.html?test=1",
  "island/tuck-hint.html?test=1",
  "island/island-resize.html?test=1",
  "island/page-arrows.html?test=1",
  "island/island-colors.html?test=1",
  "messages/message-banner.html?test=1",
  "messages/message-panel.html?test=1",
  "todo/track-notice.html?test=1",
  "settings/i18n.html?test=1",
  "messages/mail-reader.html?run=1",
  "messages/messages-layouts.html?test=1",
  "music/music-lyrics.html",
  "island/cover-edge.html?test=1",
  "island/notification-startup.html",
  "settings/onboarding.html?test=1",
  "settings/onboarding-push.html?test=1",
  "island/icon-tooltip-hidden.html",
  "plugin/plugin-page.html",
  "plugin/plugin-page-en.html",
  "plugin/plugin-settings-hub.html",
  "plugin/plugin-market.html",
  "plugin/plugin-market-en.html",
  "plugin/plugin-market-actions.html",
  "plugin/plugin-market-actions-en.html",
  "plugin/plugin-diagnostics.html",
  ...BUILTINS_OFF_PAGES,
  "todo/todos-off.html",
  "plugin/plugin-slot.html",
  "plugin/plugin-detail-settings.html",
  "plugin/plugin-island-page.html",
  "island/widget-entrance.html",
  "plugin/plugin-collapsed-width.html",
  "plugin/plugin-ui.html",
  "settings/settings.html?test=1",
  "settings/settings-sidebar.html",
  "settings/settings-actions.html",
  "settings/settings-actions-en.html",
  "settings/settings-actions-import.html",
  "settings/settings-actions-import-en.html",
  "settings/settings-search.html",
  "island/page-switch.html",
  "settings/settings-feature-off.html",
  "settings/settings-layout-switch.html",
  "settings/settings-layout-plugin.html",
  "island/shortcut-taken.html",
  "settings/sync-settings.html",
  "plugin/plugin-settings-open.html",
  "agent/agent-remote.html",
  "agent/ssh-tunnel.html",
  "island/tucked-hover.html",
  "island/island-hover-preview.html",
  "system/update-reminder.html?test=1",
  "island/window-crash.html",
  "release/version-history.html",
  "island/liquid-glass.html?test=1",
  "island/list-pages.html?test=1",
  "clipboard/clipboard-popup.html?test=1",
  "clipboard/clipboard-preview.html?test=1",
  "clipboard/clipboard-image-viewer.html?test=1",
  "island/tray-menu.html?test=1",
  "island/tray-menu-en.html?test=1",
  "screenshot/screenshot-ask.html",
  "screenshot/screenshot-overlay.html",
  "screenshot/screenshot-pin.html",
  "screenshot/screenshot-card.html",
  "clipboard/clipboard-notice.html",
  "clipboard/clipboard-links.html",
  "screenshot/screenshot-history.html",
  "screenshot/screenshot-measure.html",
  "screenshot/screenshot-record.html",
  "screenshot/recording-notice.html",
  "plugin/local-api-activities.html",
  "island/island-lab.html",
  "timer/timer.html",
  "timer/pomodoro-start.html",
  "island/island-blank-click.html",
  "todo/todo-island.html",
  "todo/todo-date-picker.html",
  "tools/search-panel.html",
  "agent/ask-panel.html",
  "tools/text-actions.html",
  "actions/actions-island.html",
];

const PAGE_TIMEOUT_MS = 120_000;
const USER_AGENT = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const BROWSERS = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  "/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium", "/usr/bin/chromium-browser",
];

export function pageOutcome({ testResult = "", dataResult = "", text = "" }) {
  const marker = testResult || dataResult;
  if (marker === "passed" || marker === "failed") return marker;
  if (/^ALL PASS/m.test(text) || /全部 \d+ 项检查通过/.test(text)) return "passed";
  if (/^SOME FAILED/m.test(text) || /^FAIL /m.test(text)) return "failed";
  return null;
}

export function passedChecks(text) {
  return (text.match(/^PASS /gm) ?? []).length;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function findBrowser() {
  const browser = process.env.CHROME_PATH ?? BROWSERS.find((candidate) => existsSync(candidate));
  if (!browser) throw new Error("No Chrome or Edge found; set CHROME_PATH.");
  return browser;
}

async function waitForHttp(url, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if ((await fetch(url)).ok) return;
    } catch {}
    await sleep(200);
  }
  throw new Error(`${url} did not answer within ${timeoutMs / 1000}s`);
}

export function freePort() {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

const BROWSER_START_MS = 60_000;
const PROFILE_PREFIX = "fly-regression-";
const STALE_PROFILE_MS = 24 * 60 * 60 * 1000;
const EXIT_SIGNALS = ["SIGINT", "SIGTERM", "SIGHUP"];

export function removeStaleProfiles(dir, now = Date.now()) {
  const removed = [];
  for (const name of readdirSync(dir)) {
    if (!name.startsWith(PROFILE_PREFIX)) continue;
    const profile = path.join(dir, name);
    try {
      if (now - statSync(profile).mtimeMs < STALE_PROFILE_MS) continue;
      rmSync(profile, { recursive: true, force: true });
      removed.push(name);
    } catch {}
  }
  return removed;
}

const READ_STATE = `(() => {
  const results = document.getElementById("results");
  return JSON.stringify({
    testResult: document.documentElement.dataset.testResult ?? "",
    dataResult: results?.dataset.result ?? "",
    text: results?.textContent ?? "",
  });
})()`;

export async function runPage(session, url, { beforeNavigate } = {}) {
  await session.freshPage();
  session.errors.length = 0;
  if (beforeNavigate) await beforeNavigate();
  await session.send("Page.navigate", { url });
  const deadline = Date.now() + PAGE_TIMEOUT_MS;
  let state = {};
  while (Date.now() < deadline) {
    await sleep(500);
    const { result } = await session.send("Runtime.evaluate", { expression: READ_STATE, returnByValue: true });
    try { state = JSON.parse(result?.value ?? "{}"); } catch { state = {}; }
    const outcome = pageOutcome(state);
    if (outcome) return { outcome, state, errors: [...session.errors] };
  }
  return { outcome: "timed out", state, errors: [...session.errors] };
}

const liveBrowsers = new Set();

function stopOnSignal(signal) {
  for (const { browser, profile } of liveBrowsers) {
    browser.kill("SIGKILL");
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
  }
  process.exit(128 + (constants.signals[signal] ?? 0));
}

export function regressionViteConfig(root, port, extra = {}) {
  return {
    root,
    configFile: path.join(root, "src/desktop/ui/vite.config.ts"),
    logLevel: "silent",
    ...extra,
    plugins: [{ name: "fuyu-regression-no-watch", configResolved(config) { config.server.watch = null; } }, ...(extra.plugins ?? [])],
    server: { port, strictPort: true, host: "127.0.0.1", hmr: false, watch: null, ...(extra.server ?? {}) },
  };
}

export async function withRegressionVite(root, firstPage, use, extra) {
  removeStaleProfiles(tmpdir());
  const vitePort = Number(process.env.REGRESSION_PORT ?? await freePort());
  const base = `http://127.0.0.1:${vitePort}/tests/regression/`;
  let vite;
  try {
    const { createServer: createViteServer } = await import("vite");
    vite = await createViteServer(regressionViteConfig(root, vitePort, extra));
    await vite.listen();
    await waitForHttp(`${base}${firstPage.split("?")[0]}`, 30_000);
    return await use(base);
  } finally {
    vite?.httpServer?.closeAllConnections?.();
    await vite?.close();
  }
}

export async function withBrowser(use) {
  const profile = mkdtempSync(path.join(tmpdir(), PROFILE_PREFIX));
  const language = process.env.REGRESSION_LANG ?? "zh-CN";
  const browser = spawn(findBrowser(), ["--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-component-update", "--disable-background-networking", "--disable-default-apps", "--disable-sync", "--disable-crash-reporter", "--remote-debugging-pipe", `--user-data-dir=${profile}`, `--lang=${language}`, `--accept-lang=${language}`, `--user-agent=${USER_AGENT}`, "--window-size=1280,900", "about:blank"], { stdio: PIPE_STDIO });
  const entry = { browser, profile };
  if (liveBrowsers.size === 0) for (const signal of EXIT_SIGNALS) process.on(signal, stopOnSignal);
  liveBrowsers.add(entry);
  try {
    let browserLog = "";
    browser.stderr.on("data", (chunk) => { browserLog = (browserLog + chunk).slice(-4000); });
    const session = await connect(browser, () => browserLog, BROWSER_START_MS);
    const result = await use(session);
    session.close();
    return result;
  } finally {
    browser.kill();
    liveBrowsers.delete(entry);
    if (liveBrowsers.size === 0) for (const signal of EXIT_SIGNALS) process.off(signal, stopOnSignal);
    await sleep(300);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
    } catch (error) {
      console.warn(`Could not remove ${profile}: ${error instanceof Error ? error.message : error}`);
    }
  }
}

export function withRegressionBrowser(root, firstPage, use) {
  return withRegressionVite(root, firstPage, (base) => withBrowser((session) => use({ session, base })));
}

export function recordSnapshotOutcome(page, variant, outcome, snapshotTally, { ci = process.env.CI === "true", log = console.log } = {}) {
  if (outcome.late) {
    if (ci) {
      log(`✗ ${page}  snapshot settled late: ${outcome.label} (the page reported its result before its DOM stopped changing)`);
      return false;
    }
    log(`    snapshot settled late: ${outcome.label} (the page reported its result before its DOM stopped changing)`);
  }
  if (outcome.status in snapshotTally) {
    snapshotTally[outcome.status] += 1;
    if (outcome.status !== "same") log(`    snapshot ${outcome.status}: ${outcome.label}`);
    return true;
  }
  if (outcome.status === "missing") log(`✗ ${page}  no snapshot ${outcome.label}; run pnpm test:regression --update-snapshots`);
  else if (outcome.status === "unsettled") log(`✗ ${page}  ${variant} DOM is still changing after the page reported its result; ${outcome.label} not written (${outcome.diff.changes} changed lines between two captures)`);
  else log(`✗ ${page}  ${variant} DOM differs from ${outcome.label} (${outcome.diff.changes} changed lines; pnpm test:regression --update-snapshots if intended)`);
  if (outcome.diff) for (const line of outcome.diff.text.split("\n")) log(`    ${line}`);
  return false;
}

async function checkPage({ root, session, base, page, update, contrastAllowlist, snapshotTally, coverage }) {
  const lines = [];
  const log = (line) => lines.push(line);
  const started = Date.now();
  const { outcome, state, errors } = await runPage(session, base + page, {
    beforeNavigate: coverage ? () => coverage.start(session) : undefined,
  });
  if (coverage) await coverage.finish(session, page, outcome === "passed");
  const seconds = ((Date.now() - started) / 1000).toFixed(1);
  log(`${outcome === "passed" ? "✓" : "✗"} ${page}  ${outcome}, ${passedChecks(state.text ?? "")} checks, ${seconds}s`);
  if (outcome !== "passed") {
    const shown = (state.text ?? "").split("\n").filter((line) => line.trim());
    for (const line of shown.filter((line) => !line.startsWith("PASS ")).slice(-5)) log(`    ${line}`);
    for (const error of errors.slice(0, 3)) log(`    ${error.split("\n")[0]}`);
    return { passed: false, lines };
  }
  let darkActual = null;
  const snapshot = async (variant) => {
    const result = await settledSnapshot({ root, page, variant, update, darkActual, capture: () => captureSnapshot(session), sleep });
    if (variant === "dark") darkActual = result.actual;
    return recordSnapshotOutcome(page, variant, result, snapshotTally, { log });
  };
  let passed = await snapshot("dark");
  const findings = await auditLight(session, page, contrastAllowlist);
  if (!SKIPPED_PAGES.includes(pageName(page))) passed = await snapshot("light") && passed;
  if (findings.length > 0) {
    passed = false;
    log(`✗ ${page}  light island: ${findings.length} text(s) under ${MIN_CONTRAST}:1`);
    for (const { key, ratio, text, color, background } of findings.slice(0, 8)) log(`    ${ratio} ${key} "${text}" ${color} on ${background}`);
  }
  return { passed, lines };
}

export function runnerOptions(args) {
  const parsed = parseMatrixFlag(args);
  if (parsed.error) return parsed;
  const words = [];
  let shard = null, jobs = Number(process.env.REGRESSION_JOBS ?? 1);
  for (let i = 0; i < parsed.rest.length; i++) {
    const arg = parsed.rest[i];
    if (arg === "--shard") { if (!(shard = parseShard(parsed.rest[++i]))) return { error: "--shard takes <index>/<count>, e.g. --shard 1/3." }; }
    else if (arg === "--jobs") { if (!(jobs = parseJobs(parsed.rest[++i]))) return { error: "--jobs takes a whole number of browsers, e.g. --jobs 2." }; }
    else if (!arg.startsWith("--")) words.push(arg);
  }
  return { words, shard, jobs: parseJobs(jobs) ?? 1, update: parsed.rest.includes("--update-snapshots"), matrix: parsed.matrix, ...(parsed.rest.includes("--fresh-deps") ? { vite: { optimizeDeps: { force: true } } } : {}) };
}

async function main() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const options = runnerOptions(process.argv.slice(2));
  if (options.error) throw new Error(options.error);
  const { words, shard, update, matrix } = options;
  const matched = matrix ? selectMatrixPages(words, PAGES) : PAGES.filter((page) => words.length === 0 || words.some((word) => page.includes(word)));
  if (matched.length === 0) throw new Error(`No regression page matches ${words.join(", ")}.`);
  const timings = readTimings(root);
  const pages = shardOf(matched, shard, timings);
  if (pages.length === 0) { console.log(`Shard ${shard.index}/${shard.count} has no pages.`); return 0; }
  const jobs = Math.min(options.jobs, pages.length);
  if (shard || jobs > 1) console.log(`${shard ? `Shard ${shard.index}/${shard.count}: ` : ""}${pages.length} pages, ${jobs} browser${jobs > 1 ? "s" : ""}.`);
  let failed = 0;
  const contrastAllowlist = JSON.parse(readFileSync(path.join(root, "tests/regression/contrast-allowlist.json"), "utf8")).pages;
  const snapshotTally = { same: 0, created: 0, updated: 0, removed: 0 };
  const queue = jobs > 1 ? slowestFirst(pages, timings) : [...pages];
  const coverage = !matrix && wantsCoverage({ words, shard }) ? coverageRecorder({ root }) : null;
  const workerFailures = await withRegressionVite(root, pages[0], (base) => Promise.all(Array.from({ length: jobs }, () => runPagesWithTimeout({
    queue,
    timeoutMs: readPageTotalTimeoutMs(),
    withSession: (use) => withBrowser((session) => { session.onFreshPage(() => prepareSnapshotBrowser(session)); return use(session); }),
    runOne: (session, page) => (matrix
      ? checkPageMatrix({ session, base, page, contrastAllowlist, matrix, runPage, passedChecks })
      : checkPage({ root, session, base, page, update, contrastAllowlist, snapshotTally, coverage })),
    onResult: (result) => console.log(result.lines.join("\n")),
  }))), options.vite);
  failed += workerFailures.reduce((sum, count) => sum + count, 0);
  if (coverage) console.log(coverage.write());
  const { same, created, updated, removed } = snapshotTally;
  if (!matrix) console.log(`Snapshots: ${same} unchanged${created + updated + removed ? `, ${created} created, ${updated} updated, ${removed} removed` : ""}.`);
  console.log(failed === 0 ? `All ${pages.length} regression pages passed.` : `${failed} of ${pages.length} regression pages did not pass.`);
  return failed === 0 ? 0 : 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then((code) => process.exit(code), (error) => { console.error(error instanceof Error ? error.message : error); process.exit(1); });
}
