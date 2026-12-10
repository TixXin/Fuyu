import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const SRC = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../src/desktop/ui");
const jsxRuntime = { jsx: (type, props) => ({ type, props }), jsxs: (type, props) => ({ type, props }) };
const transpile = (rel) => ts.transpileModule(readFileSync(path.join(SRC, rel), "utf8"), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
}).outputText;

function parseRules(css, media = []) {
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const out = [];
  let depth = 0, prelude = 0, body = 0;
  for (let i = 0; i < clean.length; i += 1) {
    if (clean[i] === "{" && depth++ === 0) body = i;
    else if (clean[i] === "}" && --depth === 0) {
      const head = clean.slice(prelude, body).trim();
      const inner = clean.slice(body + 1, i);
      prelude = i + 1;
      if (!head.startsWith("@keyframes")) {
        if (head.startsWith("@")) out.push(...parseRules(inner, [...media, head]));
        else out.push({ head, inner, media });
      }
    }
  }
  return out;
}

function runningInfiniteHeads(rel, matchHead) {
  return parseRules(readFileSync(path.join(SRC, rel), "utf8"))
    .filter((r) => !r.media.some((m) => /prefers-reduced-motion:\s*reduce/.test(m)))
    .filter(({ inner }) => {
      const d = Object.fromEntries(inner.split(";").map((s) => s.split(":")).filter((p) => p.length > 1).map(([k, ...v]) => [k.trim(), v.join(":").trim()]));
      return /(^|\s)infinite(\s|$)/.test(`${d.animation ?? ""} ${d["animation-iteration-count"] ?? ""}`)
        && !/(^|\s)paused(\s|!|$)/.test(`${d.animation ?? ""} ${d["animation-play-state"] ?? ""}`);
    })
    .map((r) => r.head)
    .filter(matchHead);
}

function createFakeClock() {
  let now = 0, seq = 0, rafRequests = 0;
  const timeouts = new Map(), frames = new Map();
  const timers = {
    now: () => now,
    setTimeout: (cb, ms) => { const id = seq++; timeouts.set(id, { at: now + Math.max(0, ms), cb }); return id; },
    clearTimeout: (id) => timeouts.delete(id),
    requestAnimationFrame: (cb) => { rafRequests += 1; const id = seq++; frames.set(id, cb); return id; },
    cancelAnimationFrame: (id) => frames.delete(id),
  };
  const drainUntil = (limitMs, onFired) => {
    while (true) {
      let nextId = null, nextAt = Infinity;
      for (const [id, item] of timeouts) if (item.at <= limitMs && item.at < nextAt) { nextAt = item.at; nextId = id; }
      if (nextId === null) break;
      const item = timeouts.get(nextId);
      timeouts.delete(nextId);
      now = item.at;
      item.cb();
      onFired?.();
    }
    now = limitMs;
  };
  const stepVsync = (durationMs, hz) => {
    const stepMs = 1000 / hz, end = now + durationMs;
    while (now + stepMs <= end + 1e-6) {
      drainUntil(now + stepMs);
      const ready = [...frames.values()];
      frames.clear();
      for (const cb of ready) cb(now);
    }
  };
  return { timers, timeouts, frames, drainUntil, stepVsync, rafCount: () => rafRequests, resetRafCount: () => { rafRequests = 0; } };
}

function loadModule(rel, mocks = {}, globals = {}) {
  const exports = {}, dir = path.posix.dirname(rel);
  runInNewContext(transpile(rel), {
    exports,
    module: { exports },
    ...globals,
    require: (spec) => {
      if (spec in mocks) return mocks[spec];
      if (spec === "react/jsx-runtime") return jsxRuntime;
      if (spec.endsWith(".css")) return {};
      if (spec.startsWith(".")) {
        const next = path.posix.normalize(`${dir}/${spec}`);
        return loadModule(/\.(ts|tsx)$/.test(next) ? next : `${next}.ts`, mocks, globals);
      }
      throw new Error(`Unexpected import: ${spec}`);
    },
  });
  return exports;
}

function createShaderHarness() {
  const clock = createFakeClock(), slots = [], canvasStub = { addEventListener() {}, removeEventListener() {} };
  let draws = 0, cursor = 0;
  const react = {
    useRef: (init) => { const i = cursor++; if (!(i in slots)) slots[i] = { current: init === null ? canvasStub : init }; return slots[i]; },
    useEffect: (fn, deps) => {
      const i = cursor++, prev = slots[i];
      if (!prev || deps.some((d, k) => !Object.is(d, prev.deps[k]))) { prev?.cleanup?.(); slots[i] = { deps, cleanup: fn() }; }
    },
  };
  const globals = { window: clock.timers, performance: { now: clock.timers.now } };
  const realShader = loadModule("windows/island/glassShader.ts", { react }, globals);
  const { IslandGlassShader } = loadModule("windows/island/IslandGlassShader.tsx", {
    react,
    "./glassShader": { ...realShader, createGlassShader: () => ({ draw: () => { draws += 1; }, dispose: () => {} }) },
  }, globals);
  return {
    clock,
    render: (props) => { cursor = 0; return IslandGlassShader(props); },
    unmount: () => slots.forEach((s) => s?.cleanup?.()),
    stats: () => ({ rafRequests: clock.rafCount(), draws, pending: clock.timeouts.size + clock.frames.size }),
    reset: () => { clock.resetRafCount(); draws = 0; },
  };
}

test("IslandGlassShader schedules ~30fps without spinning high-refresh rAF and stops when paused or collapsed", () => {
  const palette = ["#112233", "#223344", "#334455"];
  for (const hz of [60, 120, 164]) {
    const h = createShaderHarness();
    h.render({ palette, paused: false, collapsed: false, strength: 0.7, onFail: () => {} });
    h.reset();
    h.clock.stepVsync(1000, hz);
    assert.ok(h.stats().rafRequests >= 28 && h.stats().rafRequests <= 31, `${hz}Hz rAF=${h.stats().rafRequests}`);
    assert.equal(h.stats().rafRequests, h.stats().draws);
    for (const state of [{ paused: false, collapsed: true }, { paused: true, collapsed: false }]) {
      h.render({ palette, ...state, strength: 0.7, onFail: () => {} });
      h.reset();
      h.clock.stepVsync(500, hz);
      assert.deepEqual(h.stats(), { rafRequests: 0, draws: 0, pending: 0 });
    }
    h.unmount();
    assert.equal(h.stats().pending, 0);
  }
});

test("CenterPattern forwards paused to JellyfishMark when rendering the mark pattern", () => {
  let captured = null;
  const JellyfishMark = (props) => { captured = props; return null; };
  const { CenterPattern } = loadModule("features/center-pattern/CenterPattern.tsx", {
    react: { useId: () => "id", useRef: () => ({ current: null }), useEffect: () => {} },
    "../../components/jellyfish/JellyfishMark": { JellyfishMark },
    "./PatternEyes": { PatternEyes: () => null },
    "../../lib/theme/idleBursts": { centerPatternBursts: () => [] },
    "../../lib/theme/useIdleBursts": { useIdleBursts: () => {} },
  });
  const tree = CenterPattern({ pattern: "mark", paused: true, mood: "waiting" });
  const children = Array.isArray(tree.props.children) ? tree.props.children : [tree.props.children];
  const jelly = children.find((c) => c && c.type === JellyfishMark);
  assert.ok(jelly);
  if (!captured) JellyfishMark(jelly.props);
  assert.equal(captured.paused, true);
  assert.equal(captured.mood, "waiting");
});

test("idle jellyfish and intermittent centre patterns do not keep running infinite CSS animations during rest periods", () => {
  assert.deepEqual(runningInfiniteHeads("components/jellyfish/JellyfishMark.css", (h) => h.includes('data-mood="idle"')), []);
  assert.deepEqual(runningInfiniteHeads("features/center-pattern/CenterPattern.css", (h) => /(^|,)\s*\.center-(eyes|bird|cat)-/.test(h)), []);
});

test("scheduleIdleBursts triggers single-shot animations on schedule, resets on finish, and stays silent when paused", async () => {
  const { centerPatternBursts, jellyIdleBursts, scheduleIdleBursts } = await import("../../../src/desktop/ui/lib/theme/idleBursts.ts");
  const clock = createFakeClock(), events = [];
  const makeAnim = (animationName, readNow = clock.timers.now) => {
    const a = {
      animationName, currentTime: 0, playState: "paused", onfinish: null,
      play() { a.playState = "running"; events.push(`${Math.round(readNow())}:${animationName}`); },
      pause() { a.playState = "paused"; },
    };
    return a;
  };
  let live = ["center-jelly-lift", "center-jelly-squash", "center-jelly-kick", "center-jelly-blink"].map((n) => makeAnim(n));
  const finish = () => live.forEach((a) => { if (a.playState === "running" && a.onfinish) a.onfinish(); });

  const pausedStop = scheduleIdleBursts({ bursts: jellyIdleBursts("idle"), paused: true, getAnimations: () => live, timers: clock.timers });
  assert.equal(clock.timeouts.size, 0);
  pausedStop();

  const stop = scheduleIdleBursts({ bursts: jellyIdleBursts("idle"), paused: false, getAnimations: () => live, timers: clock.timers });
  clock.drainUntil(5000, finish);
  assert.deepEqual(events, []);
  clock.drainUntil(9000, finish);
  assert.deepEqual(events, ["5400:center-jelly-blink", "8600:center-jelly-lift", "8600:center-jelly-squash", "8600:center-jelly-kick"]);
  assert.ok(live.every((a) => a.playState === "paused" && a.currentTime === 0));
  stop();
  assert.equal(clock.timeouts.size, 0);

  const rebuildClock = createFakeClock();
  let rebuilt = false;
  events.length = 0;
  live = [];
  const eyesStop = scheduleIdleBursts({
    bursts: centerPatternBursts("eyes"), paused: false, getAnimations: () => live, timers: rebuildClock.timers,
    onMissing: () => { rebuilt = true; live = [makeAnim("center-eyes-blink", rebuildClock.timers.now)]; return live; },
  });
  rebuildClock.drainUntil(5400, finish);
  assert.equal(rebuilt, true);
  assert.deepEqual(events, ["5340:center-eyes-blink"]);
  eyesStop();
  assert.equal(centerPatternBursts("bird").length, 3);
  assert.equal(centerPatternBursts("cat").length, 3);
  assert.equal(centerPatternBursts("orb").length, 0);
});
