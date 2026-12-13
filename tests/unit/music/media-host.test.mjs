import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { RUST_METHODS, lyricsV1, mediaV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { fromRust, positionOf, serviceNowPlaying } from "../../../src/desktop/ui/features/media/host/index.mjs";
import { lyricsQueryOf, normalizeLyricsResult } from "../../../src/desktop/ui/features/media/host/lyricsSources.mjs";
import { CHANGE_SETTLE_MS } from "../../../src/desktop/ui/features/media/host/nowPlayingFeed.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  assert.deepEqual(Object.keys(methods).filter((method) => !RUST_METHODS.includes(method)), [], "the fake answers only methods Rust registers");
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function open(methods) {
  const dir = mkdtempSync(join(tmpdir(), "media-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let media;
  let lyrics;
  await host.ctx.plugin({
    name: "asker",
    apply: (ctx) => {
      media = ctx.services.get(mediaV1);
      lyrics = ctx.services.get(lyricsV1);
    },
  });
  return { host, rust, media, lyrics };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

const PLAYING = {
  available: true,
  playing: true,
  audible: true,
  title: "Song",
  artist: "Singer",
  album: null,
  sourceApp: "Spotify.exe",
  sourceFrontmost: false,
  positionMs: 42_000,
  durationMs: 214_000,
  canSeek: true,
  canNext: true,
  canPrevious: true,
  updatedAt: 10,
};

test("the music plugin provides media/v1 and drives the player through Rust", async () => {
  const { host, rust, media } = await open({
    "media.nowPlaying": () => PLAYING,
    "media.playPause": () => ({ ...PLAYING, playing: false }),
    "media.next": () => ({ ...PLAYING, title: "Next" }),
    "media.previous": () => ({ ...PLAYING, title: "Before" }),
    "media.seek": ({ positionMs }) => ({ ...PLAYING, positionMs }),
  });
  assert.equal(host.status().find((plugin) => plugin.id === "music").state, "running");
  assert.deepEqual(await media.nowPlaying(), PLAYING);
  assert.equal((await media.playPause()).playing, false);
  assert.equal((await media.next()).title, "Next");
  assert.equal((await media.previous()).title, "Before");
  assert.equal((await media.seek({ positionMs: 5000 })).positionMs, 5000);
  assert.deepEqual(rust.asked("media.seek"), [{ positionMs: 5000 }]);
  await assert.rejects(media.seek({ positionMs: -1 }), { code: "bad-params" });
  await assert.rejects(media.seek({ positionMs: 1.5 }), { code: "bad-params" });
  await assert.rejects(media.seek({ positionMs: 1, target: "x" }), { code: "bad-params" });
  assert.equal(rust.asked("media.seek").length, 1);
});

test("a switched-off player is peer-gone, and a stopped music plugin is not-ready", async () => {
  const { host, media } = await open({
    "media.nowPlaying": () => {
      throw Object.assign(new Error("The music plugin is switched off."), { code: "inactive" });
    },
  });
  await assert.rejects(media.nowPlaying(), (error) => error.code === "peer-gone" && error.data.reason === "inactive");
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "music").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "media/v1")));
  await assert.rejects(media.nowPlaying(), { code: "not-ready" });
});

async function listen(host, name) {
  const heard = [];
  const fiber = host.ctx.plugin({
    name,
    apply: (ctx) => void ctx.services.get(mediaV1).on("changed", (state) => heard.push(state)),
  });
  await fiber;
  return { heard, fiber };
}

const SETTLED = CHANGE_SETTLE_MS * 3;
const TRACK = { kind: "track", at: 1, sessionId: "Spotify.exe" };

test("one change from Rust reaches a listener once, with what nowPlaying() answers", async () => {
  let current = PLAYING;
  const { host, rust, media } = await open({ "media.nowPlaying": () => current });
  const { heard } = await listen(host, "listener");
  current = { ...PLAYING, title: "Next Song" };
  rust.send("media.changed", TRACK);
  await sleep(SETTLED);
  assert.deepEqual(heard, [await media.nowPlaying()]);
  current = { ...current, playing: false };
  rust.send("media.changed", { ...TRACK, kind: "playback" });
  await sleep(SETTLED);
  assert.equal(heard.length, 2);
  assert.equal(heard[1].playing, false);
});

test("a burst of changes turns into one event, and a position-only change sends none", async () => {
  let current = PLAYING;
  const { host, rust } = await open({ "media.nowPlaying": () => current });
  const { heard } = await listen(host, "listener");
  for (const title of ["One", "Two", "Three", "Four"]) {
    current = { ...PLAYING, title };
    rust.send("media.changed", TRACK);
  }
  await sleep(SETTLED);
  assert.deepEqual(heard.map((state) => state.title), ["Four"]);
  current = { ...current, positionMs: 90_000, updatedAt: 20 };
  rust.send("media.changed", { ...TRACK, kind: "playback" });
  await sleep(SETTLED);
  assert.equal(heard.length, 1);
  assert.ok(rust.asked("media.nowPlaying").length <= 3);
});

test("a stopped listener hears nothing more, and a stopped music plugin stops asking Rust", async () => {
  let current = PLAYING;
  const { host, rust } = await open({ "media.nowPlaying": () => current });
  const { heard, fiber } = await listen(host, "listener");
  const other = await listen(host, "other");
  fiber.dispose();
  await host.settle();
  current = { ...PLAYING, title: "After" };
  rust.send("media.changed", TRACK);
  await sleep(SETTLED);
  assert.equal(heard.length, 0);
  assert.equal(other.heard.length, 1);
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "music").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "media/v1")));
  const asked = rust.asked("media.nowPlaying").length;
  current = { ...PLAYING, title: "Off" };
  rust.send("media.changed", TRACK);
  await sleep(SETTLED);
  assert.equal(rust.asked("media.nowPlaying").length, asked);
  assert.equal(other.heard.length, 1);
});

test("the window's media state and the host's answer turn into the same shape", () => {
  const windowState = {
    available: true,
    audioActive: true,
    audioPeak: 0.4,
    playbackStatus: "playing",
    title: "Song",
    artist: "Singer",
    album: "",
    thumbnail: "data:image/png;base64,AA",
    positionMs: 42_000,
    durationMs: 214_000,
    canSeek: true,
    canNext: true,
    canPrevious: true,
    shuffleActive: null,
    canShuffle: false,
    repeatMode: "unknown",
    canRepeat: false,
    volume: 0.5,
    sourceApp: "Spotify.exe",
    activeSessionId: "Spotify.exe",
    sessions: [],
    updatedAt: 10,
  };
  assert.deepEqual(serviceNowPlaying(windowState), {
    ...PLAYING,
    coverDataUrl: "data:image/png;base64,AA",
    activeSessionId: "Spotify.exe",
    canShuffle: false,
    canRepeat: false,
    sessions: [],
  });
  assert.deepEqual(serviceNowPlaying(windowState, { includeCover: false }), {
    ...PLAYING,
    activeSessionId: "Spotify.exe",
    canShuffle: false,
    canRepeat: false,
    sessions: [],
  });
  assert.deepEqual(serviceNowPlaying({ ...PLAYING, extra: 1 }), PLAYING);
  assert.equal(serviceNowPlaying({ ...PLAYING, sourceFrontmost: true }).sourceFrontmost, true);
  assert.deepEqual(serviceNowPlaying(null), { ...PLAYING, available: false, playing: false, audible: false, title: null, artist: null, sourceApp: null, positionMs: 0, durationMs: 0, canSeek: false, canNext: false, canPrevious: false, updatedAt: 0 });
  assert.equal(positionOf({ positionMs: 0 }), 0);
  assert.throws(() => positionOf(undefined), { code: "bad-params" });
  assert.throws(() => positionOf({ positionMs: "10" }), { code: "bad-params" });
  assert.equal(fromRust({ code: "timeout", message: "late" }).code, "timeout");
  assert.equal(fromRust({ code: "inactive", message: "gone" }).code, "peer-gone");
  assert.equal(fromRust("plain").data.reason, "failed");
  assert.equal(lyricsQueryOf({ title: "Song" }).online, true);
  assert.throws(() => lyricsQueryOf({ title: "   " }), { code: "bad-params" });
  assert.throws(() => lyricsQueryOf({ title: "Song", extra: 1 }), { code: "bad-params" });
  assert.deepEqual(normalizeLyricsResult({ lrc: "[00:01.00]hi", translation: "[00:01.00]你好" }, "qq"), {
    source: "qq",
    lrc: "[00:01.00]hi",
    translation: "[00:01.00]你好",
  });
  assert.equal(normalizeLyricsResult({ lrc: "   " }), null);
});

test("lyrics/v1 looks up through custom lyrics sources and Rust fallback, and cleans up on plugin stop", async () => {
  const { host, rust, lyrics } = await open({
    "lyrics.lookup": ({ query }) =>
      query.title === "Builtin Song"
        ? { source: "lrclib", lrc: "[00:00.00]builtin line", translation: null }
        : null,
  });
  const changed = [];
  const offChanged = lyrics.on("changed", () => changed.push("changed"));
  cleanup.push(offChanged);

  assert.deepEqual(
    (await lyrics.sources()).sources.map((item) => item.id),
    ["local", "kugou-local", "apple-music", "netease", "lrclib", "kugou", "qq"],
  );
  assert.deepEqual(await lyrics.lookup({ title: "Builtin Song" }), {
    source: "lrclib",
    lrc: "[00:00.00]builtin line",
  });
  assert.equal(rust.asked("lyrics.lookup").length, 1);

  const sub = host.ctx.plugin({
    name: "qq-music-lyrics",
    inject: ["lyrics.sources"],
    apply(ctx) {
      ctx.lyricsSources.register({
        id: "qq-music",
        label: { zh: "QQ 音乐", en: "QQ Music" },
        order: 5,
        lookup: async (query) => {
          if (query.title === "Custom First") {
            return { source: "qq-music", lrc: "[00:01.00]custom priority", translation: "[00:01.00]自定义优先" };
          }
          return null;
        },
      });
      ctx.lyricsSources.register({
        id: "fallback-lyrics",
        label: { zh: "兜底歌词", en: "Fallback Lyrics" },
        order: 120,
        lookup: async (query) => {
          if (query.title === "Fallback Song") {
            return { source: "fallback-lyrics", lrc: "[00:02.00]fallback line" };
          }
          throw new Error("unreachable");
        },
      });
    },
  });
  await host.settle();
  assert.ok(changed.length >= 1);
  assert.deepEqual(
    (await lyrics.sources()).sources.map((item) => item.id),
    ["qq-music", "local", "kugou-local", "apple-music", "netease", "lrclib", "kugou", "qq", "fallback-lyrics"],
  );
  assert.deepEqual(await lyrics.lookup({ title: "Custom First" }), {
    source: "qq-music",
    lrc: "[00:01.00]custom priority",
    translation: "[00:01.00]自定义优先",
  });
  assert.equal(rust.asked("lyrics.lookup").length, 1);

  assert.deepEqual(await lyrics.lookup({ title: "Fallback Song" }), {
    source: "fallback-lyrics",
    lrc: "[00:02.00]fallback line",
  });
  assert.equal(rust.asked("lyrics.lookup").length, 2);

  sub.dispose();
  await host.settle();
  assert.deepEqual(
    (await lyrics.sources()).sources.map((item) => item.id),
    ["local", "kugou-local", "apple-music", "netease", "lrclib", "kugou", "qq"],
  );
  assert.equal(await lyrics.lookup({ title: "Fallback Song" }), null);
});

test("media/v1 exposes rich fields, sessions list and per-sessionId controls", async () => {
  const { rust, media } = await open({
    "media.nowPlaying": (params) => ({
      ...PLAYING,
      coverDataUrl: params?.includeCover === false ? undefined : "data:image/jpeg;base64,AA==",
      activeSessionId: params?.sessionId ?? "spotify",
      shuffleActive: true,
      canShuffle: true,
      repeatMode: "one",
      canRepeat: true,
      trackId: "track-42",
      sessions: [
        { id: "spotify", label: "Spotify", playing: true },
        { id: "music", label: "Music", playing: false },
      ],
    }),
    "media.sessions": () => ({
      activeSessionId: "spotify",
      sessions: [
        { id: "spotify", label: "Spotify", playing: true },
        { id: "music", label: "Music", playing: false },
      ],
    }),
    "media.playPause": (params) => ({ ...PLAYING, playing: false, activeSessionId: params?.sessionId ?? "spotify" }),
    "media.next": (params) => ({ ...PLAYING, title: "Next", activeSessionId: params?.sessionId ?? "spotify" }),
    "media.previous": (params) => ({ ...PLAYING, title: "Prev", activeSessionId: params?.sessionId ?? "spotify" }),
    "media.seek": (params) => ({ ...PLAYING, positionMs: params.positionMs, activeSessionId: params.sessionId ?? "spotify" }),
  });

  const full = await media.nowPlaying();
  assert.equal(full.coverDataUrl, "data:image/jpeg;base64,AA==");
  assert.equal(full.activeSessionId, "spotify");
  assert.equal(full.shuffleActive, true);
  assert.equal(full.canShuffle, true);
  assert.equal(full.repeatMode, "one");
  assert.equal(full.canRepeat, true);
  assert.equal(full.trackId, "track-42");
  assert.equal(full.sessions.length, 2);

  const noCover = await media.nowPlaying({ sessionId: "music", includeCover: false });
  assert.equal(noCover.activeSessionId, "music");
  assert.equal("coverDataUrl" in noCover, false);

  const listed = await media.sessions();
  assert.equal(listed.activeSessionId, "spotify");
  assert.equal(listed.sessions.length, 2);

  assert.equal((await media.playPause({ sessionId: "music" })).activeSessionId, "music");
  assert.equal((await media.next({ sessionId: "music" })).activeSessionId, "music");
  assert.equal((await media.previous({ sessionId: "music" })).activeSessionId, "music");
  assert.equal((await media.seek({ positionMs: 12_000, sessionId: "music" })).activeSessionId, "music");
  assert.deepEqual(rust.asked("media.seek"), [{ positionMs: 12_000, sessionId: "music" }]);
  await assert.rejects(media.playPause({ sessionId: "   " }), { code: "bad-params" });
  await assert.rejects(media.nowPlaying({ includeCover: "no" }), { code: "bad-params" });
});
