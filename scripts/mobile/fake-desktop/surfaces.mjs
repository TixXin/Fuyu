import { createHash } from "node:crypto";
import { deflateSync } from "node:zlib";

const CHUNK = 48 * 1024;
const VIEW_PROTOCOL = "fuyu-view/v1";
const CRC = Array.from({ length: 256 }, (_, n) => {
  let value = n;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  return value >>> 0;
});

function pngChunk(type, body) {
  const head = Buffer.from(type);
  let crc = 0xffffffff;
  for (const byte of Buffer.concat([head, body])) crc = CRC[(crc ^ byte) & 255] ^ (crc >>> 8);
  const out = Buffer.alloc(12 + body.length);
  out.writeUInt32BE(body.length, 0);
  head.copy(out, 4);
  body.copy(out, 8);
  out.writeUInt32BE((crc ^ 0xffffffff) >>> 0, 8 + body.length);
  return out;
}

export function png(width, height) {
  const raw = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const at = y * (width * 3 + 1) + 1 + x * 3;
      raw[at] = Math.floor((x * 255) / width);
      raw[at + 1] = Math.floor((y * 255) / height);
      raw[at + 2] = 160;
    }
  }
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), pngChunk("IHDR", head), pngChunk("IDAT", deflateSync(raw)), pngChunk("IEND", Buffer.alloc(0))]);
}

const QUIET = new Set(["status", "windows", "snapshot"]);

const methods = (read = [], write = [], control = []) => [
  ...read.map((name) => ({ name, level: "read" })),
  ...write.map((name) => ({ name, level: "write" })),
  ...control.map((name) => ({ name, level: "control" })),
];

const DEFS = [
  ["builtin:clipboard", "clipboard", "剪贴板", "Clipboard", methods(["history", "image", "imageOpen", "imageChunk", "imageDone"], ["copyText", "imagePut", "imagePutChunk", "imagePutDone", "imagePutCancel", "setFavorite", "remove"], ["pasteText"]), ["captured", "changed"]],
  ["builtin:media", "media", "音乐", "Music", methods(["nowPlaying"], ["playPause", "next", "previous"]), []],
  ["builtin:system", "system", "声音与屏幕", "Sound and screen", methods(["snapshot"], [], ["setVolume", "setBrightness", "setMuted", "setKeepAwake"]), []],
  ["builtin:timers", "timers", "计时器", "Timers", methods(["list"], ["start", "pause", "resume", "extend", "remove", "dismissRinging"]), []],
  ["builtin:file-shelf", "files", "文件中转", "File shelf", methods(["list", "fetch", "fetchChunk", "fetchDone"], ["put", "putChunk", "putDone", "putCancel"]), []],
  ["builtin:actions", "actions", "动作", "Actions", methods(["list"], [], ["run"]), []],
  ["builtin:desktop", "desktop", "桌面视图", "Desktop view", methods([], [], ["status", "windows", "snapshot", "capture", "act", "stop"]), []],
];

export function createSurfaces(state, events = {}) {
  const uploads = new Map();
  const clipUploads = new Map();
  const clipImages = new Map();
  const transfers = new Map();
  const picture = png(1280, 720);
  const thumb = png(320, 180);

  const card = {
    plugin: "fuyu.weather",
    surface: "today",
    title: { "zh-CN": "天气", en: "Weather" },
    card: { kind: "list", title: "上海", items: [{ id: "now", title: "12° 多云", caption: "傍晚有雨" }, { id: "tomorrow", title: "明天 9° 小雨", action: { method: "refresh", label: "刷新" } }] },
    methods: methods(["get"], ["refresh"]),
    events: [],
  };

  const cleanup = {
    plugin: "fuyu.cleanup",
    surface: "downloads",
    title: { "zh-CN": "清理", en: "Cleanup" },
    card: null,
    view: {
      protocol: VIEW_PROTOCOL,
      title: { "zh-CN": "下载文件夹", en: "Downloads" },
      block: {
        type: "metric",
        value: "3.2 GB",
        label: { "zh-CN": "占用", en: "Used" },
        actions: [
          { id: "refresh", title: { "zh-CN": "刷新", en: "Refresh" }, dispatch: { kind: "callback", action: "refresh" } },
          { id: "wipe", title: { "zh-CN": "清空", en: "Empty" }, destructive: true, dispatch: { kind: "callback", action: "wipe" } },
        ],
      },
    },
    methods: methods(["get"], ["refresh", "wipe"]),
    events: [],
  };

  const links = {
    plugin: "fuyu.links",
    surface: "docs",
    title: { "zh-CN": "链接", en: "Links" },
    card: null,
    view: {
      protocol: VIEW_PROTOCOL,
      title: { "zh-CN": "常用链接", en: "Links" },
      block: {
        type: "list",
        items: [
          ["plain", "官网", "https://example.com/docs?a=1"],
          ["cyrillic", "西里尔字母 apple", "https://аpple.com/login"],
          ["dots", "全角句点", "https://google.com。evil.com/x"],
          ["fullwidth", "全角字母", "https://ｇｏｏｇｌｅ.com/"],
          ["persian", "波斯语路径", "https://fa.wikipedia.org/wiki/می\u200cخواهم"],
        ].map(([id, title, url]) => ({ id, title, actions: [{ id: `open-${id}`, title: { "zh-CN": "打开", en: "Open" }, dispatch: { kind: "openUrl", url } }] })),
      },
    },
    methods: methods(["get"]),
    events: [],
  };

  const defs = () => [
    ...DEFS.map(([plugin, surface, zh, en, list, events]) => ({ plugin, surface, title: { "zh-CN": zh, en }, card: null, methods: list, events })),
    card,
    cleanup,
    links,
  ];

  const allowedFor = (plugin) => {
    const none = state.scenario === "no-permission" || state.revoked.has(`${plugin}:read`);
    const has = (level) => !none && !state.revoked.has(`${plugin}:${level}`) && !(level === "control" && plugin === "builtin:actions");
    return { read: has("read"), write: has("write"), control: has("control") };
  };

  const list = () => ({ surfaces: defs().map((item) => ({ ...item, allowed: allowedFor(item.plugin), updatedAt: Date.now() - 60_000 })) });

  const defaultClips = () => {
    const item = (id, text, ago, extra = {}) => ({ id, text, truncated: false, copiedAt: Date.now() - ago * 60_000, favorite: false, kind: "text", ...extra });
    return [
      item("c1", "wss://relay.example.com/ws", 1),
      item("c2", "把截图偏移的修复合进去，顺便看一下多屏缩放的单测。这一条故意很长，看列表里怎么截断、点开能不能看全文。".repeat(3), 2, { truncated: true }),
      item("c3", "", 5, { kind: "image", image: { width: 1280, height: 720, bytes: picture.length }, favorite: true }),
      item("c4", "let origin = monitor.position().to_logical(scale);", 12),
    ];
  };

  const ensureClips = () => {
    if (state.scenario === "empty") return [];
    if (!state.clipsInitialized) {
      state.clips = [...state.clips, ...defaultClips()];
      state.clipsInitialized = true;
    }
    return state.clips;
  };

  const clips = () => ensureClips();

  const files = () => {
    if (state.scenario === "empty") return [];
    return [
      { id: "f1", name: "周报-2026-12.md", isDir: false, size: Buffer.byteLength("# 周报\n\n- 手机网关合入\n".padEnd(1_600, "-")), missing: false },
      { id: "f2", name: "a-very-long-file-name-that-should-truncate-in-the-middle-screenshot-1280x720.png", isDir: false, size: picture.length, missing: false },
      { id: "f3", name: "项目资料", isDir: true, size: 0, missing: false },
      { id: "f4", name: "已删除的文件.zip", isDir: false, size: 1_048_576, missing: true },
      ...state.files,
    ];
  };

  const fetchFile = (name) => {
    if (!name.endsWith(".md")) return open(picture, name);
    const text = Buffer.from("# 周报\n\n- 手机网关合入\n".padEnd(1_600, "-"), "utf8");
    return open(text, name);
  };

  const timers = () => (state.scenario === "empty" ? [] : [{ id: "tm1", kind: "countdown", durationMs: 1_500_000, elapsedMs: 378_000, runningSince: Date.now() - 1000, alerted: false }]);

  const calls = {
    "builtin:clipboard": {
      history: ({ limit = 50 }) => ({ items: clips().slice(0, limit), hidden: state.scenario === "empty" ? 0 : 1, maxImageBytes: 20 * 1024 * 1024 }),
      image: ({ id, size }) => {
        const stored = clipImages.get(id);
        if (stored) {
          return { id, size, mime: stored.mime, width: stored.width, height: stored.height, bytes: stored.data.length, data: stored.data.toString("base64") };
        }
        const data = size === "original" ? picture : thumb;
        return { id, size, mime: "image/png", width: size === "original" ? 1280 : 320, height: size === "original" ? 720 : 180, bytes: data.length, data: data.toString("base64") };
      },
      imageOpen: ({ id }) => {
        const stored = clipImages.get(id);
        return open(stored ? stored.data : picture, stored?.mime === "image/jpeg" ? "clipboard.jpg" : "clipboard.png");
      },
      imageChunk: (params) => chunk(params),
      imageDone: () => ({ ok: true }),
      imagePut: ({ mime, bytes, width = 1280, height = 720 }) => {
        if (mime !== "image/png" && mime !== "image/jpeg") throw Object.assign(new Error("bad mime"), { code: "BAD_PARAMS" });
        if (!Number.isInteger(bytes) || bytes <= 0) throw Object.assign(new Error("bad bytes"), { code: "BAD_PARAMS" });
        if (bytes > 20 * 1024 * 1024) throw Object.assign(new Error("too large"), { code: "TOO_LARGE" });
        const upload = `cu${clipUploads.size + 1}`;
        clipUploads.set(upload, { mime, bytes, width, height, parts: [] });
        return { upload, chunkBytes: CHUNK, chunks: Math.max(1, Math.ceil(bytes / CHUNK)), paceMs: 50, maxBytes: 20 * 1024 * 1024 };
      },
      imagePutChunk: ({ upload, data }) => {
        const entry = clipUploads.get(upload);
        if (!entry) throw Object.assign(new Error("unknown upload"), { code: "NOT_FOUND" });
        const buf = Buffer.from(String(data ?? ""), "base64url");
        entry.parts.push(buf);
        const received = entry.parts.reduce((sum, part) => sum + part.length, 0);
        return { received, paceMs: 50 };
      },
      imagePutDone: ({ upload }) => {
        const entry = clipUploads.get(upload);
        if (!entry) throw Object.assign(new Error("unknown upload"), { code: "NOT_FOUND" });
        clipUploads.delete(upload);
        const raw = Buffer.concat(entry.parts);
        const id = `c-img-${Date.now().toString(36)}-${clipImages.size + 1}`;
        clipImages.set(id, { mime: entry.mime, width: entry.width, height: entry.height, data: raw });
        const item = { id, text: "", truncated: false, copiedAt: Date.now(), favorite: false, kind: "image", image: { width: entry.width, height: entry.height, bytes: raw.length } };
        ensureClips();
        state.clips.unshift(item);
        events.clipboardCaptured?.(item);
        return { ok: true, id, width: entry.width, height: entry.height, bytes: raw.length };
      },
      imagePutCancel: ({ upload }) => {
        clipUploads.delete(upload);
        return { cancelled: true };
      },
      copyText: ({ text }) => ({ ok: true, length: String(text ?? "").length }),
      setFavorite: ({ id, favorite }) => {
        if (typeof id !== "string" || !id || typeof favorite !== "boolean") throw Object.assign(new Error("bad params"), { code: "BAD_PARAMS" });
        const list = ensureClips();
        const found = list.find((item) => item.id === id);
        if (!found) throw Object.assign(new Error("not found"), { code: "NOT_FOUND" });
        found.favorite = favorite;
        events.clipboardChanged?.();
        return { ok: true, id, favorite };
      },
      remove: ({ id }) => {
        if (typeof id !== "string" || !id) throw Object.assign(new Error("bad params"), { code: "BAD_PARAMS" });
        const list = ensureClips();
        const index = list.findIndex((item) => item.id === id);
        if (index < 0) throw Object.assign(new Error("not found"), { code: "NOT_FOUND" });
        if (list[index].favorite) throw Object.assign(new Error("unfavorite this clipboard item before removing it"), { code: "FAVORITE_PROTECTED" });
        list.splice(index, 1);
        events.clipboardChanged?.();
        return { ok: true, id };
      },
      pasteText: () => ({ ok: true, app: "VS Code" }),
    },
    "builtin:media": {
      nowPlaying: () => ({ available: state.scenario !== "empty", playing: state.playing, title: "晴天", artist: "示例歌手", sourceApp: "Music", canNext: true, canPrevious: true }),
      playPause: () => {
        state.playing = !state.playing;
        return calls["builtin:media"].nowPlaying();
      },
      next: () => calls["builtin:media"].nowPlaying(),
      previous: () => calls["builtin:media"].nowPlaying(),
    },
    "builtin:system": {
      snapshot: () => ({ levels: { volume: state.volume, muted: state.muted, brightness: state.brightness, brightnessSettable: true }, keepAwake: { active: state.awake || state.keepAwakeActive, manualActive: state.awake } }),
      setVolume: ({ value, volume }) => set("volume", value ?? volume),
      setBrightness: ({ value, brightness }) => set("brightness", value ?? brightness),
      setMuted: ({ muted, value }) => set("muted", muted ?? value),
      setKeepAwake: ({ active, value }) => {
        const next = active ?? value;
        const snapshot = set("awake", next);
        events.keepAwake?.({ active: Boolean(state.awake || state.keepAwakeActive), agentActive: Boolean(state.keepAwakeActive), manualActive: Boolean(state.awake) });
        return snapshot;
      },
    },
    "builtin:timers": {
      list: () => ({ timers: timers() }),
      start: () => ({ timers: timers() }),
      pause: () => ({ timers: timers() }),
      resume: () => ({ timers: timers() }),
      extend: () => ({ timers: timers() }),
      remove: () => ({ timers: [] }),
      dismissRinging: () => ({ timers: timers() }),
    },
    "builtin:file-shelf": {
      list: () => ({ items: files(), maxBytes: 100 * 1024 * 1024 }),
      put: ({ name, bytes }) => {
        const upload = `u${uploads.size + 1}`;
        uploads.set(upload, { name, bytes });
        return { upload, chunkBytes: CHUNK, chunks: Math.max(1, Math.ceil(bytes / CHUNK)), paceMs: 50 };
      },
      putChunk: () => ({ ok: true }),
      putDone: ({ upload }) => {
        const entry = uploads.get(upload);
        if (!entry) throw Object.assign(new Error("unknown upload"), { code: "NOT_FOUND" });
        const item = { id: upload, name: entry.name, isDir: false, size: entry.bytes, missing: false };
        state.files.push(item);
        return { item: { id: item.id, name: item.name, size: item.size } };
      },
      putCancel: () => ({ ok: true }),
      fetch: ({ id }) => fetchFile(files().find((item) => item.id === id)?.name ?? "file.png"),
      fetchChunk: (params) => chunk(params),
      fetchDone: () => ({ ok: true }),
    },
    "builtin:actions": {
      list: () => ({ actions: state.scenario === "empty" ? [] : [{ id: "a1", title: { "zh-CN": "开会模式", en: "Meeting" }, risk: "low" }, { id: "a2", title: { "zh-CN": "清空下载文件夹", en: "Empty Downloads" }, risk: "high" }] }),
      run: ({ id }) => ({ state: id === "a2" ? "needs-confirm" : "done", output: id === "a2" ? null : "ok", error: null }),
    },
    "builtin:desktop": {
      status: () => ({ available: true, canAct: true, stoppedMs: 0 }),
      windows: () => ({ windows: state.scenario === "empty" ? [] : [
        { windowId: 101, app: "计算器", title: "计算器", focused: true, minimized: false, restricted: false, width: 232, height: 321 },
        { windowId: 102, app: "终端", title: "fuyu — zsh — 120×40 一个很长的窗口标题用来看截断", focused: false, minimized: false, restricted: false, width: 900, height: 600 },
        { windowId: 103, app: "Safari", title: "浮屿官网", focused: false, minimized: true, restricted: false, width: 1200, height: 800 },
        { windowId: 104, app: "1Password", title: "1Password", focused: false, minimized: false, restricted: true, width: 800, height: 600 },
      ] }),
      snapshot: ({ windowId }) => ({ generationId: "g1", windowId, takenAt: Date.now(), truncated: false, nodes: [
        { ref: "n1", role: "button", name: "7", box: { x: 0.05, y: 0.4, w: 0.2, h: 0.12 }, actions: ["press"], enabled: true },
        { ref: "n2", role: "button", name: "8", box: { x: 0.28, y: 0.4, w: 0.2, h: 0.12 }, actions: ["press"], enabled: true },
        { ref: "n3", role: "text field", name: "结果", value: "0", box: { x: 0.05, y: 0.08, w: 0.9, h: 0.18 }, actions: ["focus", "setValue"], enabled: true },
      ] }),
      capture: ({ windowId }) => ({ windowId, mime: "image/png", data: thumb.toString("base64"), width: 320, height: 180, bytes: thumb.length, at: Date.now() }),
      act: () => ({ ok: true }),
      stop: () => ({ stoppedMs: 30_000 }),
    },
    "fuyu.weather": { get: () => ({}), refresh: () => ({ ok: true }) },
    "fuyu.cleanup": { get: () => ({}), refresh: () => ({ ok: true }), wipe: () => ({ ok: true }) },
  };

  function set(key, value) {
    if (value !== undefined) state[key] = value;
    return calls["builtin:system"].snapshot();
  }

  function open(data, name) {
    const transfer = createHash("sha1").update(`${name}${Date.now()}`).digest("hex").slice(0, 12);
    transfers.set(transfer, data);
    return { transfer, name, bytes: data.length, chunkBytes: CHUNK, chunks: Math.max(1, Math.ceil(data.length / CHUNK)), paceMs: 50 };
  }

  function chunk({ transfer, index }) {
    const data = transfers.get(transfer);
    if (!data) throw Object.assign(new Error("unknown transfer"), { code: "NOT_FOUND" });
    return { data: data.subarray(index * CHUNK, (index + 1) * CHUNK).toString("base64url") };
  }

  const call = ({ plugin, surface, method, params }) => {
    const info = defs().find((item) => item.plugin === plugin && item.surface === surface);
    const entry = info?.methods.find((item) => item.name === method);
    if (!entry) throw Object.assign(new Error("not declared"), { code: "NOT_DECLARED" });
    if (!allowedFor(plugin)[entry.level]) throw Object.assign(new Error("denied"), { code: "NOT_GRANTED" });
    const answer = calls[plugin][method](params ?? {});
    if (entry.level !== "read" && !QUIET.has(method)) state.audit.unshift({ at: Date.now(), device: "iPhone 17", plugin, level: entry.level, method, outcome: "succeeded" });
    return answer;
  };

  const audit = () => ({
    entries: state.scenario === "empty" ? [] : [...state.audit, { at: Date.now() - 3_600_000, device: "iPhone", plugin: "builtin:actions", level: "control", method: "run", outcome: "denied" }, { at: Date.now() - 90_000_000, device: "iPad", plugin: "builtin:system", level: "control", method: "setVolume", outcome: "succeeded" }].slice(0, 100),
  });

  const revoke = ({ plugin, level }) => {
    state.revoked.add(`${plugin}:${level}`);
    return list();
  };

  return { list, call, audit, revoke };
}
