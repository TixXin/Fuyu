import { lyricsV1, mediaV1 } from "@fuyu/plugin-services";
import { createLyricsSourceRegistry } from "./lyricsSources.mjs";
import { createNowPlayingFeed } from "./nowPlayingFeed.mjs";

export const name = "music";

const PASSED = new Set(["bad-params", "timeout", "peer-gone"]);
const MAX_COVER_DATA_URL_BYTES = 512 * 1024;
const REPEAT_MODES = { none: "off", off: "off", track: "one", one: "one", list: "all", all: "all" };

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value) => (typeof value === "string" && value.length > 0 ? value : null);
const number = (value) => (typeof value === "number" && Number.isFinite(value) ? value : 0);

function mediaError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return mediaError(code, String(error?.message ?? error), data);
}

function normalizeCover(value) {
  if (typeof value !== "string" || !value.startsWith("data:image/") || value.length > MAX_COVER_DATA_URL_BYTES) return undefined;
  return value;
}

function normalizeRepeatMode(value) {
  if (typeof value !== "string") return undefined;
  return REPEAT_MODES[value];
}

function normalizeSession(item) {
  if (!isObject(item) || typeof item.id !== "string" || item.id.length === 0) return null;
  return {
    id: item.id,
    label: typeof item.label === "string" ? item.label : item.id,
    playing: item.playing === true,
  };
}

export function serviceSessions(answer) {
  const read = isObject(answer) ? answer : {};
  const sessions = Array.isArray(read.sessions) ? read.sessions.map(normalizeSession).filter(Boolean) : [];
  return {
    activeSessionId: text(read.activeSessionId),
    sessions,
  };
}

export function serviceNowPlaying(state, { includeCover = true } = {}) {
  const read = isObject(state) ? state : {};
  const coverSource = read.coverDataUrl !== undefined ? read.coverDataUrl : read.thumbnail;
  const coverDataUrl = includeCover ? normalizeCover(coverSource) : undefined;
  const activeSessionId = text(read.activeSessionId);
  const shuffleActive = typeof read.shuffleActive === "boolean" ? read.shuffleActive : undefined;
  const canShuffle = typeof read.canShuffle === "boolean" ? read.canShuffle : undefined;
  const repeatMode = normalizeRepeatMode(read.repeatMode);
  const canRepeat = typeof read.canRepeat === "boolean" ? read.canRepeat : undefined;
  const trackId = text(read.trackId);
  const sessions = Array.isArray(read.sessions) ? read.sessions.map(normalizeSession).filter(Boolean) : undefined;
  return {
    available: read.available === true,
    playing: typeof read.playing === "boolean" ? read.playing : read.playbackStatus === "playing",
    audible: typeof read.audible === "boolean" ? read.audible : read.audioActive === true,
    title: text(read.title),
    artist: text(read.artist),
    album: text(read.album),
    sourceApp: text(read.sourceApp),
    sourceFrontmost: read.sourceFrontmost === true,
    positionMs: number(read.positionMs),
    durationMs: number(read.durationMs),
    canSeek: read.canSeek === true,
    canNext: read.canNext === true,
    canPrevious: read.canPrevious === true,
    updatedAt: number(read.updatedAt),
    ...(coverDataUrl !== undefined ? { coverDataUrl } : {}),
    ...(activeSessionId !== null ? { activeSessionId } : {}),
    ...(shuffleActive !== undefined ? { shuffleActive } : {}),
    ...(canShuffle !== undefined ? { canShuffle } : {}),
    ...(repeatMode !== undefined ? { repeatMode } : {}),
    ...(canRepeat !== undefined ? { canRepeat } : {}),
    ...(trackId !== null ? { trackId } : {}),
    ...(sessions !== undefined ? { sessions } : {}),
  };
}

function parseSessionId(value, method) {
  if (value === undefined) return undefined;
  if (typeof value !== "string" || value.trim().length === 0 || value.trim().length > 256) {
    throw mediaError("bad-params", `media/v1 ${method} sessionId must be a non-empty string up to 256 characters`);
  }
  return value.trim();
}

export function sessionParamsOf(params, method = "control") {
  if (params === undefined || params === null) return {};
  if (!isObject(params) || !Object.keys(params).every((key) => key === "sessionId")) {
    throw mediaError("bad-params", `media/v1 ${method} takes { sessionId?: string }`);
  }
  const sessionId = parseSessionId(params.sessionId, method);
  return sessionId !== undefined ? { sessionId } : {};
}

export function nowPlayingParamsOf(params) {
  if (params === undefined || params === null) return {};
  if (!isObject(params) || !Object.keys(params).every((key) => key === "sessionId" || key === "includeCover")) {
    throw mediaError("bad-params", "media/v1 nowPlaying takes { sessionId?: string, includeCover?: boolean }");
  }
  const sessionId = parseSessionId(params.sessionId, "nowPlaying");
  if (params.includeCover !== undefined && typeof params.includeCover !== "boolean") {
    throw mediaError("bad-params", "media/v1 nowPlaying includeCover must be a boolean");
  }
  return {
    ...(sessionId !== undefined ? { sessionId } : {}),
    ...(params.includeCover !== undefined ? { includeCover: params.includeCover } : {}),
  };
}

export function positionOf(params) {
  const ok = isObject(params) && Object.keys(params).every((key) => key === "positionMs" || key === "sessionId");
  const position = ok ? params.positionMs : undefined;
  if (!Number.isSafeInteger(position) || position < 0) {
    throw mediaError("bad-params", "media/v1 seek takes { positionMs: number, sessionId?: string }, whole milliseconds from 0");
  }
  parseSessionId(params.sessionId, "seek");
  return position;
}

export function seekParamsOf(params) {
  const positionMs = positionOf(params);
  const sessionId = parseSessionId(params.sessionId, "seek");
  return sessionId !== undefined ? { positionMs, sessionId } : { positionMs };
}

export function apply(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`media.${method}`, params).catch((error) => {
      throw fromRust(error);
    });
  const answer = async (method, params, options) => serviceNowPlaying(await call(method, params), options);

  const mediaProvider = ctx.services.provide(mediaV1, {
    nowPlaying: (params) => {
      const normalized = nowPlayingParamsOf(params);
      const hasParams = Object.keys(normalized).length > 0;
      return answer("nowPlaying", hasParams ? normalized : null, { includeCover: normalized.includeCover !== false });
    },
    sessions: async () => serviceSessions(await call("sessions", null)),
    playPause: (params) => {
      const normalized = sessionParamsOf(params, "playPause");
      return answer("playPause", Object.keys(normalized).length > 0 ? normalized : null, { includeCover: false });
    },
    next: (params) => {
      const normalized = sessionParamsOf(params, "next");
      return answer("next", Object.keys(normalized).length > 0 ? normalized : null, { includeCover: false });
    },
    previous: (params) => {
      const normalized = sessionParamsOf(params, "previous");
      return answer("previous", Object.keys(normalized).length > 0 ? normalized : null, { includeCover: false });
    },
    seek: (params) => answer("seek", seekParamsOf(params), { includeCover: false }),
  });
  const feed = createNowPlayingFeed({
    read: () => answer("nowPlaying", null, { includeCover: false }),
    emit: (state) => mediaProvider.emit("changed", state),
  });
  ctx.effect(() => feed.stop, "media.changed.feed");
  ctx.rust.on("media.changed", () => feed.signal());

  let lyricsProvider = null;
  const lyricsSources = createLyricsSourceRegistry({
    onChange: () => {
      lyricsProvider?.emit("changed", {});
    },
  });
  const stopAccessor = ctx.reflect.accessor("lyricsSources", {
    get() {
      const caller = this;
      return Object.freeze({
        register: (spec) => {
          const off = lyricsSources.register(spec);
          caller.effect(() => off, `lyricsSources.register(${spec?.id ?? ""})`);
          return off;
        },
        sources: () => lyricsSources.sources(),
      });
    },
  });
  ctx.effect(() => stopAccessor, "lyricsSources.accessor");
  ctx.provide(
    "lyrics.sources",
    Object.freeze({
      register: (spec) => lyricsSources.register(spec),
      sources: () => lyricsSources.sources(),
    }),
  );

  lyricsProvider = ctx.services.provide(lyricsV1, {
    lookup: (query) =>
      lyricsSources.lookup(query, (normalized) =>
        ctx.rust.call("lyrics.lookup", { query: normalized }).catch((error) => {
          throw fromRust(error);
        }),
      ),
    sources: () => ({ sources: [...lyricsSources.sources().sources] }),
  });
}
