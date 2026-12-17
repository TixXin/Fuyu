import { toBase64Url } from "../client.ts";
import { demoClipPng, demoWindowPng, utf8Bytes } from "./image.ts";
import { demoError, type DemoClip, type DemoFixtures } from "./types.ts";

type Level = "read" | "write" | "control";
type MethodDef = { name: string; level: Level };
type SurfaceDef = {
  plugin: string;
  surface: string;
  title: { "zh-CN": string; en: string };
  card: unknown;
  methods: MethodDef[];
  events: string[];
};

type DemoTimer = {
  id: string;
  kind: "countdown" | "stopwatch";
  durationMs: number;
  elapsedMs: number;
  runningSince: number | null;
  alerted: boolean;
};

type DemoAudit = {
  at: number;
  device: string;
  plugin: string;
  level: Level;
  method: string;
  outcome: string;
};

const CHUNK = 48 * 1024;
const QUIET = new Set(["status", "windows", "snapshot"]);

const makeMethods = (read: string[] = [], write: string[] = [], control: string[] = []): MethodDef[] => [
  ...read.map((name): MethodDef => ({ name, level: "read" })),
  ...write.map((name): MethodDef => ({ name, level: "write" })),
  ...control.map((name): MethodDef => ({ name, level: "control" })),
];

export type DemoSurfacesController = {
  list: () => { surfaces: unknown[] };
  call: (params: Record<string, unknown>) => unknown;
  audit: () => { entries: DemoAudit[] };
  revoke: (params: Record<string, unknown>) => { allowed: Record<Level, boolean> };
  keepAwake: () => boolean;
  updateFixtures: (fixtures: DemoFixtures) => void;
};

export function createDemoSurfaces(initial: DemoFixtures, now: () => number, emit: (event: string, data: unknown) => void): DemoSurfacesController {
  let fixtures = initial;
  let clips: DemoClip[] = [...initial.clips];
  let trackIndex = 0;
  let playing = true;
  let volume = 50;
  let muted = false;
  let brightness = 70;
  let awake = false;
  let desktopStoppedUntil = 0;
  let nextClipId = 100;
  let nextTimerId = 10;
  let nextTransferId = 1;
  const uploads = new Map<string, { mime: string; bytes: number; width: number; height: number; received: number }>();
  const revoked = new Set<string>();
  const transfers = new Map<string, Uint8Array>();

  let timers: DemoTimer[] = [
    { id: "demo-tm-1", kind: "countdown", durationMs: 1_500_000, elapsedMs: 420_000, runningSince: now(), alerted: false },
  ];

  const auditEntries: DemoAudit[] = [
    { at: now() - 18 * 60_000, device: initial.auditDevices[0], plugin: "builtin:clipboard", level: "write", method: "copyText", outcome: "succeeded" },
    { at: now() - 65 * 60_000, device: initial.auditDevices[1], plugin: "builtin:system", level: "control", method: "setVolume", outcome: "succeeded" },
  ];

  const surfaceDefs = (): SurfaceDef[] => [
    { plugin: "builtin:clipboard", surface: "clipboard", title: { "zh-CN": "剪贴板", en: "Clipboard" }, card: null, methods: makeMethods(["history", "image", "imageOpen", "imageChunk", "imageDone"], ["copyText", "imagePut", "imagePutChunk", "imagePutDone", "imagePutCancel", "setFavorite", "remove"], ["pasteText"]), events: ["captured", "changed"] },
    { plugin: "builtin:media", surface: "media", title: { "zh-CN": "音乐", en: "Music" }, card: null, methods: makeMethods(["nowPlaying"], ["playPause", "next", "previous"]), events: [] },
    { plugin: "builtin:system", surface: "system", title: { "zh-CN": "声音与屏幕", en: "Sound and screen" }, card: null, methods: makeMethods(["snapshot"], [], ["setVolume", "setBrightness", "setMuted", "setKeepAwake"]), events: [] },
    { plugin: "builtin:timers", surface: "timers", title: { "zh-CN": "计时器", en: "Timers" }, card: null, methods: makeMethods(["list"], ["start", "pause", "resume", "extend", "remove", "dismissRinging"]), events: [] },
    { plugin: "builtin:file-shelf", surface: "files", title: { "zh-CN": "文件中转", en: "File shelf" }, card: null, methods: makeMethods(["list", "fetch", "fetchChunk", "fetchDone"], ["put", "putChunk", "putDone", "putCancel"]), events: [] },
    { plugin: "builtin:actions", surface: "actions", title: { "zh-CN": "动作", en: "Actions" }, card: null, methods: makeMethods(["list"], [], ["run"]), events: [] },
    { plugin: "builtin:desktop", surface: "desktop", title: { "zh-CN": "桌面视图", en: "Desktop view" }, card: null, methods: makeMethods([], [], ["status", "windows", "snapshot", "capture", "act", "stop"]), events: [] },
    {
      plugin: "demo.weather",
      surface: "today",
      title: { "zh-CN": "天气", en: "Weather" },
      card: { kind: "list", title: fixtures.weatherTitle, items: fixtures.weatherItems },
      methods: makeMethods(["get"], ["refresh"]),
      events: [],
    },
  ];

  const allowedFor = (plugin: string): Record<Level, boolean> => {
    const read = !revoked.has(`${plugin}:read`);
    const write = read && plugin !== "builtin:file-shelf" && !revoked.has(`${plugin}:write`);
    const control = read && plugin !== "builtin:file-shelf" && !revoked.has(`${plugin}:control`);
    return { read, write, control };
  };

  const openTransfer = (bytes: Uint8Array, name: string) => {
    const transfer = `demo-tx-${nextTransferId++}`;
    transfers.set(transfer, bytes);
    return { transfer, name, bytes: bytes.length, chunkBytes: CHUNK, chunks: Math.max(1, Math.ceil(bytes.length / CHUNK)), paceMs: 10 };
  };

  const readChunk = (params: Record<string, unknown>) => {
    const id = typeof params.transfer === "string" ? params.transfer : "";
    const index = typeof params.index === "number" ? params.index : 0;
    const data = transfers.get(id);
    if (!data) throw demoError("NOT_FOUND", "unknown transfer");
    return { data: toBase64Url(data.subarray(index * CHUNK, (index + 1) * CHUNK)) };
  };

  const nowPlaying = () => {
    const track = fixtures.tracks[trackIndex % fixtures.tracks.length];
    return { available: true, playing, title: track.title, artist: track.artist, sourceApp: track.sourceApp, canNext: true, canPrevious: true };
  };

  const systemSnapshot = () => ({
    levels: { volume, muted, brightness, brightnessSettable: true },
    keepAwake: { active: awake, manualActive: awake },
  });

  const dispatch: Record<string, Record<string, (params: Record<string, unknown>) => unknown>> = {
    "builtin:clipboard": {
      history: (params) => {
        const limit = typeof params.limit === "number" ? Math.max(1, Math.min(100, params.limit)) : 50;
        return { items: clips.slice(0, limit), hidden: 1, maxImageBytes: 20 * 1024 * 1024 };
      },
      image: (params) => {
        const pic = demoClipPng();
        return { id: String(params.id ?? "demo-c3"), size: params.size === "original" ? "original" : "thumb", mime: "image/png", width: pic.width, height: pic.height, bytes: pic.bytes.length, data: pic.base64 };
      },
      imageOpen: () => openTransfer(demoClipPng().bytes, "sample-clipboard.png"),
      imageChunk: (params) => readChunk(params),
      imageDone: (params) => {
        if (typeof params.transfer === "string") transfers.delete(params.transfer);
        return { ok: true };
      },
      imagePut: (params) => {
        const mime = params.mime === "image/png" || params.mime === "image/jpeg" ? params.mime : null;
        const bytes = typeof params.bytes === "number" && Number.isInteger(params.bytes) && params.bytes > 0 ? params.bytes : 0;
        if (!mime || !bytes) throw demoError("BAD_PARAMS");
        if (bytes > 20 * 1024 * 1024) throw demoError("TOO_LARGE");
        const upload = `demo-img-${nextTransferId++}`;
        const width = typeof params.width === "number" && params.width > 0 ? Math.min(4096, Math.round(params.width)) : 1280;
        const height = typeof params.height === "number" && params.height > 0 ? Math.min(4096, Math.round(params.height)) : 720;
        uploads.set(upload, { mime, bytes, width, height, received: 0 });
        return { upload, chunkBytes: CHUNK, chunks: Math.max(1, Math.ceil(bytes / CHUNK)), paceMs: 10, maxBytes: 20 * 1024 * 1024 };
      },
      imagePutChunk: (params) => {
        const id = typeof params.upload === "string" ? params.upload : "";
        const item = uploads.get(id);
        if (!item) throw demoError("NOT_FOUND");
        const data = typeof params.data === "string" ? params.data : "";
        item.received = Math.min(item.bytes, item.received + Math.floor((data.length * 3) / 4));
        return { received: item.received, paceMs: 10 };
      },
      imagePutDone: (params) => {
        const id = typeof params.upload === "string" ? params.upload : "";
        const item = uploads.get(id);
        if (!item) throw demoError("NOT_FOUND");
        uploads.delete(id);
        const entry: DemoClip = { id: `demo-c-${nextClipId++}`, text: "", truncated: false, copiedAt: now(), favorite: false, kind: "image", image: { width: item.width, height: item.height, bytes: item.bytes } };
        clips = [entry, ...clips].slice(0, 50);
        emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { item: entry } });
        return { ok: true, id: entry.id, width: item.width, height: item.height, bytes: item.bytes };
      },
      imagePutCancel: (params) => {
        if (typeof params.upload === "string") uploads.delete(params.upload);
        return { cancelled: true };
      },
      copyText: (params) => {
        const text = typeof params.text === "string" ? params.text : "";
        const entry: DemoClip = { id: `demo-c-${nextClipId++}`, text, truncated: false, copiedAt: now(), favorite: false, kind: "text" };
        clips = [entry, ...clips].slice(0, 50);
        emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { item: entry } });
        return { ok: true, length: text.length };
      },
      setFavorite: (params) => {
        const id = typeof params.id === "string" ? params.id : "";
        const favorite = typeof params.favorite === "boolean" ? params.favorite : null;
        if (!id || favorite === null) throw demoError("BAD_PARAMS");
        if (!clips.some((item) => item.id === id)) throw demoError("NOT_FOUND");
        clips = clips.map((item) => (item.id === id ? { ...item, favorite } : item));
        emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "changed", data: { at: now() } });
        return { ok: true, id, favorite };
      },
      remove: (params) => {
        const id = typeof params.id === "string" ? params.id : "";
        if (!id) throw demoError("BAD_PARAMS");
        const target = clips.find((item) => item.id === id);
        if (!target) throw demoError("NOT_FOUND");
        if (target.favorite) throw demoError("FAVORITE_PROTECTED");
        clips = clips.filter((item) => item.id !== id);
        emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "changed", data: { at: now() } });
        return { ok: true, id };
      },
      pasteText: (params) => {
        const text = typeof params.text === "string" ? params.text : "";
        const entry: DemoClip = { id: `demo-c-${nextClipId++}`, text, truncated: false, copiedAt: now(), favorite: false, kind: "text" };
        clips = [entry, ...clips].slice(0, 50);
        emit("surfaces.changed", { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { item: entry } });
        return { ok: true, app: fixtures.desktopName };
      },
    },
    "builtin:media": {
      nowPlaying,
      playPause: () => {
        playing = !playing;
        return nowPlaying();
      },
      next: () => {
        trackIndex = (trackIndex + 1) % fixtures.tracks.length;
        playing = true;
        return nowPlaying();
      },
      previous: () => {
        trackIndex = (trackIndex + fixtures.tracks.length - 1) % fixtures.tracks.length;
        playing = true;
        return nowPlaying();
      },
    },
    "builtin:system": {
      snapshot: systemSnapshot,
      setVolume: (params) => {
        const next = typeof params.value === "number" ? params.value : typeof params.volume === "number" ? params.volume : volume;
        volume = Math.max(0, Math.min(100, Math.round(next)));
        return systemSnapshot();
      },
      setBrightness: (params) => {
        const next = typeof params.value === "number" ? params.value : typeof params.brightness === "number" ? params.brightness : brightness;
        brightness = Math.max(0, Math.min(100, Math.round(next)));
        return systemSnapshot();
      },
      setMuted: (params) => {
        muted = typeof params.muted === "boolean" ? params.muted : typeof params.value === "boolean" ? params.value : !muted;
        return systemSnapshot();
      },
      setKeepAwake: (params) => {
        awake = typeof params.active === "boolean" ? params.active : typeof params.value === "boolean" ? params.value : !awake;
        emit("desktop.keepAwake", { active: awake, manualActive: awake });
        return systemSnapshot();
      },
    },
    "builtin:timers": {
      list: () => ({ timers }),
      start: (params) => {
        const durationMs = typeof params.durationMs === "number" && params.durationMs > 0 ? params.durationMs : 600_000;
        const kind = params.kind === "stopwatch" ? "stopwatch" : "countdown";
        timers = [{ id: `demo-tm-${nextTimerId++}`, kind, durationMs, elapsedMs: 0, runningSince: now(), alerted: false }, ...timers];
        return { timers };
      },
      pause: (params) => {
        const id = typeof params.id === "string" ? params.id : timers[0]?.id;
        timers = timers.map((item) => (item.id === id && item.runningSince !== null ? { ...item, elapsedMs: item.elapsedMs + Math.max(0, now() - item.runningSince), runningSince: null } : item));
        return { timers };
      },
      resume: (params) => {
        const id = typeof params.id === "string" ? params.id : timers[0]?.id;
        timers = timers.map((item) => (item.id === id && item.runningSince === null ? { ...item, runningSince: now() } : item));
        return { timers };
      },
      extend: (params) => {
        const id = typeof params.id === "string" ? params.id : timers[0]?.id;
        const addMs = typeof params.deltaMs === "number" ? params.deltaMs : 300_000;
        timers = timers.map((item) => (item.id === id ? { ...item, durationMs: item.durationMs + addMs } : item));
        return { timers };
      },
      remove: (params) => {
        const id = typeof params.id === "string" ? params.id : timers[0]?.id;
        timers = timers.filter((item) => item.id !== id);
        return { timers };
      },
      dismissRinging: () => {
        timers = timers.map((item) => ({ ...item, alerted: false }));
        return { timers };
      },
    },
    "builtin:file-shelf": {
      list: () => ({
        items: fixtures.files.map(({ content, ...item }) => ({ ...item, size: content !== undefined ? utf8Bytes(content).length : item.size })),
        maxBytes: 50 * 1024 * 1024,
      }),
      fetch: (params) => {
        const id = typeof params.id === "string" ? params.id : "";
        const file = fixtures.files.find((item) => item.id === id);
        if (!file || file.missing) throw demoError("NOT_FOUND");
        if (file.isDir) throw demoError("IS_FOLDER");
        const bytes = file.content ? utf8Bytes(file.content) : demoClipPng().bytes;
        return openTransfer(bytes, file.name);
      },
      fetchChunk: (params) => readChunk(params),
      fetchDone: (params) => {
        if (typeof params.transfer === "string") transfers.delete(params.transfer);
        return { ok: true };
      },
    },
    "builtin:actions": {
      list: () => ({ actions: fixtures.actions.map(({ output: _output, ...item }) => item) }),
      run: (params) => {
        const id = typeof params.id === "string" ? params.id : "";
        const action = fixtures.actions.find((item) => item.id === id);
        if (!action) throw demoError("NOT_FOUND");
        return action.risk === "high" ? { state: "needs-confirm", output: null, error: null } : { state: "done", output: action.output, error: null };
      },
    },
    "builtin:desktop": {
      status: () => ({ available: true, canAct: false, stoppedMs: Math.max(0, desktopStoppedUntil - now()) }),
      windows: () => ({ windows: fixtures.windows }),
      snapshot: (params) => {
        const windowId = typeof params.windowId === "number" ? params.windowId : fixtures.windows[0]?.windowId ?? 101;
        return { generationId: "demo-g1", windowId, takenAt: now(), truncated: false, nodes: fixtures.windowNodes[windowId] ?? [] };
      },
      capture: (params) => {
        const windowId = typeof params.windowId === "number" ? params.windowId : fixtures.windows[0]?.windowId ?? 101;
        const win = fixtures.windows.find((item) => item.windowId === windowId);
        if (win?.restricted) throw demoError("RESTRICTED_APP");
        if (win?.minimized) throw demoError("UNSUPPORTED");
        const pic = demoWindowPng(windowId);
        return { windowId, mime: "image/png", data: pic.base64, width: pic.width, height: pic.height, bytes: pic.bytes.length, at: now() };
      },
      act: () => {
        throw demoError("COMPUTER_NOT_GRANTED");
      },
      stop: () => {
        desktopStoppedUntil = now() + 30_000;
        return { stoppedMs: 30_000 };
      },
    },
    "demo.weather": {
      get: () => ({}),
      refresh: () => ({ ok: true }),
    },
  };

  const list = () => ({
    surfaces: surfaceDefs().map((item) => ({ ...item, allowed: allowedFor(item.plugin), updatedAt: now() - 30_000 })),
  });

  const call = (params: Record<string, unknown>) => {
    const plugin = typeof params.plugin === "string" ? params.plugin : "";
    const surface = typeof params.surface === "string" ? params.surface : "";
    const method = typeof params.method === "string" ? params.method : "";
    const info = surfaceDefs().find((item) => item.plugin === plugin && item.surface === surface);
    const entry = info?.methods.find((item) => item.name === method);
    if (!entry) throw demoError("NOT_DECLARED", `not declared: ${method}`);
    if (!allowedFor(plugin)[entry.level]) throw demoError("NOT_GRANTED", "denied");
    const handler = dispatch[plugin]?.[method];
    if (!handler) throw demoError("NOT_DECLARED", `missing handler: ${method}`);
    const answer = handler((params.params && typeof params.params === "object" ? params.params : {}) as Record<string, unknown>);
    if (entry.level !== "read" && !QUIET.has(method)) {
      auditEntries.unshift({ at: now(), device: fixtures.phoneName, plugin, level: entry.level, method, outcome: "succeeded" });
      if (auditEntries.length > 50) auditEntries.length = 50;
    }
    return answer;
  };

  const audit = () => ({ entries: [...auditEntries] });

  const revoke = (params: Record<string, unknown>) => {
    const plugin = typeof params.plugin === "string" ? params.plugin : "";
    const level = params.level === "read" || params.level === "write" || params.level === "control" ? params.level : null;
    if (!plugin || !level) throw demoError("BAD_PAYLOAD");
    revoked.add(`${plugin}:${level}`);
    if (level === "read") {
      revoked.add(`${plugin}:write`);
      revoked.add(`${plugin}:control`);
    } else if (level === "write") {
      revoked.add(`${plugin}:control`);
    }
    emit("surfaces.changed", { list: true });
    return { allowed: allowedFor(plugin) };
  };

  const updateFixtures = (next: DemoFixtures) => {
    fixtures = next;
    clips = [...next.clips];
    emit("surfaces.changed", { list: true });
  };

  return { list, call, audit, revoke, keepAwake: () => awake, updateFixtures };
}
