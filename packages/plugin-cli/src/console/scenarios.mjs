const HOUR_MS = 3_600_000;
const FORBIDDEN_KEYS = new Set(["__proto__", "prototype", "constructor"]);

function localDate(now) {
  const day = new Date(now);
  return [day.getFullYear(), day.getMonth() + 1, day.getDate()].map((part, index) => String(part).padStart(index === 0 ? 4 : 2, "0")).join("-");
}

const countdown = (now, plugin, done) => ({
  id: "t1",
  kind: "countdown",
  durationMs: 300_000,
  elapsedMs: done ? 300_000 : 0,
  runningSince: done ? null : now,
  alerted: done,
  owner: plugin,
});

const nowPlaying = (now, playing) => ({
  available: true,
  playing,
  audible: playing,
  title: "Blue in Green",
  artist: "Miles Davis",
  album: "Kind of Blue",
  sourceApp: "Spotify",
  sourceFrontmost: false,
  positionMs: 42_000,
  durationMs: 337_000,
  canSeek: true,
  canNext: true,
  canPrevious: true,
  updatedAt: now,
});

const context = (event, about, data) => ({ service: "system-context/v1", event, about, data });

export const SCENARIOS = Object.freeze({
  "agent-changed": { service: "agents/v1", event: "changed", about: "an AI agent session started, changed phase (say, now waits for an answer) or ended; call agents/v1.sessions for the list", data: () => ({ count: 1 }) },
  "agent-next-waiting": { service: "agents/v1", event: "nextWaiting", about: "the user pressed the shortcut that jumps to the next agent waiting for an answer", data: () => ({}) },
  "app-switched": context("app", "another app came to the front", () => ({ name: "Safari", id: "com.apple.Safari" })),
  idle: context("idle", "no keyboard or mouse for a minute", () => ({ idle: true, seconds: 60 })),
  active: context("idle", "the user is back at the keyboard", () => ({ idle: false, seconds: 0 })),
  lock: context("lock", "the screen locked", () => ({ locked: true })),
  unlock: context("lock", "the screen unlocked", () => ({ locked: false })),
  sleep: context("sleep", "the computer is going to sleep", () => ({ asleep: true })),
  wake: context("sleep", "the computer woke up after an hour", ({ now }) => ({ asleep: false, since: now - HOUR_MS })),
  "battery-low": context("power", "running on battery at 15%", () => ({ onBattery: true, percent: 15, saver: false })),
  "plugged-in": context("power", "the charger is plugged in", () => ({ onBattery: false, percent: 80, saver: false })),
  offline: context("network", "the network went away", () => ({ online: false, kind: null, metered: null })),
  online: context("network", "back online on Wi-Fi", () => ({ online: true, kind: "wifi", metered: false })),
  "displays-changed": context("displays", "a second display was plugged in", () => ({ count: 2, primary: { width: 2560, height: 1440, scale: 2 } })),
  "timer-due": { service: "timers/v1", event: "due", about: "a 5-minute countdown this plugin started is due", data: ({ now, plugin }) => ({ timer: countdown(now, plugin, true), at: now }) },
  "timers-changed": { service: "timers/v1", event: "changed", about: "the timers changed: one countdown runs", data: ({ now, plugin }) => ({ timers: [countdown(now, plugin, false)], at: now }) },
  "todos-changed": { service: "todos/v1", event: "changed", about: "today's todos changed", data: ({ now }) => ({ date: localDate(now) }) },
  "media-playing": { service: "media/v1", event: "changed", about: "music started playing", data: ({ now }) => nowPlaying(now, true) },
  "media-paused": { service: "media/v1", event: "changed", about: "the music paused", data: ({ now }) => nowPlaying(now, false) },
  "clipboard-captured": { service: "clipboard/v1", event: "captured", about: "the user copied some text in another app and the clipboard history recorded it; the event has no content, call clipboard/v1.history for the text", data: ({ now }) => ({ id: `${now}-trigger`, kind: "text", copiedAt: now, bytes: 12, files: 0, masked: false, source: "Notes" }) },
  "calendar-changed": { service: "calendar/v1", event: "changed", about: "the calendar sources or their events changed", data: () => ({}) },
  "notice-arrived": { service: "messages/v1", event: "arrived", about: "a message notice came in on the island", data: ({ now }) => ({ source: "wechat", title: "Ann", body: "Lunch at 12?", receivedAt: now }) },
  "notice-action": { service: "messages/v1", event: "action", about: "the user pressed the button on a notice this plugin sent with actions", data: ({ plugin }) => ({ pluginId: plugin, source: plugin, action: "open" }) },
  "activity-press": { press: true, about: "the user pressed a button on one of this plugin's activities", data: () => ({ id: "sync", button: "stop" }) },
});

export function scenarioNames() {
  return Object.keys(SCENARIOS);
}

export function scenarioTarget(scenario) {
  return scenario.press ? "ctx.activities.onPress" : `${scenario.service} ${scenario.event}`;
}

function parseValue(text) {
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

export function applySet(data, assignment) {
  const at = assignment.indexOf("=");
  const path = at > 0 ? assignment.slice(0, at).split(".") : [];
  if (path.length === 0 || path.some((key) => key === "" || FORBIDDEN_KEYS.has(key))) throw Object.assign(new Error(`--set takes path=value, like timer.durationMs=5000 (got ${assignment})`), { usage: true });
  let target = data;
  let known = true;
  for (const key of path.slice(0, -1)) {
    if (target[key] === null || typeof target[key] !== "object") {
      known = false;
      target[key] = {};
    }
    target = target[key];
  }
  const last = path.at(-1);
  known &&= Object.hasOwn(target, last);
  target[last] = parseValue(assignment.slice(at + 1));
  return known;
}

export function scenarioEvent(name, { plugin, now = Date.now(), sets = [] }) {
  const scenario = Object.hasOwn(SCENARIOS, name) ? SCENARIOS[name] : null;
  if (!scenario) return null;
  const data = scenario.data({ now, plugin });
  const unknown = sets.filter((assignment) => !applySet(data, assignment)).map((assignment) => assignment.slice(0, assignment.indexOf("=")));
  return { ...scenario, name, data, unknown };
}
