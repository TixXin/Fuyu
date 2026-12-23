import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { bindLocale, currentLocale } from "./locale.ts";
import {
  DEFAULT_SETTINGS,
  MAX_SCRIPTS,
  METHODS,
  TOPICS,
  clampProgress,
  cleanBody,
  cleanTitle,
  moveScript,
  normalizeSettings,
  normalizeStored,
  sampleScripts,
  type PlaybackResume,
  type PlaybackState,
  type PrompterSettings,
  type ScriptDraft,
  type StoredTeleprompter,
  type TeleprompterSnapshot,
} from "./model.ts";
import { createPopOut } from "./popOut.ts";

export const name = "@fuyu/teleprompter";
export const inject = {
  clients: null,
  commands: null,
  island: { required: false },
  settings: { required: false },
  locale: { required: false },
  windows: { required: false },
};

const PAGE_ID = "teleprompter";
const CONFIG_FILE = "config.json";
const SCRIPTS_FILE = "scripts.json";
const SETUP_HINT = { "zh-CN": "添加一份讲稿", en: "Add a speaking script" };
const WINDOW_TITLE = { "zh-CN": "提词器", en: "Teleprompter" };

type IslandHandle = { open?: (page?: string) => Promise<void> | void };

function readJson(file: string): unknown {
  if (!existsSync(file)) return null;
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

function readInitial(dir: string): StoredTeleprompter {
  const configFile = join(dir, CONFIG_FILE);
  const scriptsFile = join(dir, SCRIPTS_FILE);
  const rawConfig = readJson(configFile);
  const rawScripts = readJson(scriptsFile);
  const settings = normalizeSettings(rawConfig, DEFAULT_SETTINGS);
  if (!existsSync(scriptsFile)) {
    const scripts = sampleScripts(currentLocale() === "zh-CN");
    return { scripts, activeId: scripts[0]?.id ?? null, settings, sample: true };
  }
  const normalized = normalizeStored(rawScripts);
  return { ...normalized, settings };
}

let writeSeq = 0;

function writeJson(dir: string, file: string, data: unknown): void {
  mkdirSync(dir, { recursive: true });
  const target = join(dir, file);
  const temp = `${target}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(data, null, 2)}\n`, "utf8");
    renameSync(temp, target);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const stored = readInitial(ctx.dataDir);
  let playback: PlaybackState = {
    activeId: stored.activeId,
    playing: false,
    progress: 0,
    revision: 0,
  };
  const instance = randomUUID();
  let seq = 0;
  const popOut = createPopOut(ctx, () => emit());

  function saveScripts() {
    writeJson(ctx.dataDir, SCRIPTS_FILE, {
      scripts: stored.scripts,
      activeId: stored.activeId,
      ...(stored.sample ? { sample: true } : {}),
    });
  }

  function reportSetup() {
    try {
      ctx.settings?.setup?.({ needed: stored.scripts.length === 0, hint: SETUP_HINT })?.catch(() => {});
    } catch {
      return;
    }
  }

  function snapshot(): TeleprompterSnapshot {
    const activeId = stored.scripts.some((item) => item.id === playback.activeId)
      ? playback.activeId
      : stored.scripts[0]?.id ?? null;
    if (activeId !== playback.activeId) {
      playback = { ...playback, activeId, playing: false, progress: 0 };
      stored.activeId = activeId;
    }
    const now = Date.now();
    seq = Math.max(now, seq + 1);
    return {
      scripts: stored.scripts,
      settings: stored.settings,
      playback,
      sample: Boolean(stored.sample),
      canPopOut: popOut.available,
      windowOpen: popOut.isOpen(),
      pointer: popOut.pointer(),
      instance,
      at: seq,
    };
  }

  function emit(): TeleprompterSnapshot {
    const next = snapshot();
    ctx.clients.publish(TOPICS.snapshot, next);
    return next;
  }

  function mutateScripts(change: () => void): TeleprompterSnapshot {
    const beforeScripts = stored.scripts.map((item) => ({ ...item }));
    const beforeActiveId = stored.activeId;
    const beforeSample = stored.sample;
    const beforePlayback = { ...playback };
    change();
    try {
      saveScripts();
    } catch (error) {
      stored.scripts = beforeScripts;
      stored.activeId = beforeActiveId;
      if (beforeSample) stored.sample = true;
      else delete stored.sample;
      playback = beforePlayback;
      throw error;
    }
    reportSetup();
    return emit();
  }

  const idOf = (params: unknown) => {
    const id = (params as { id?: unknown } | undefined)?.id;
    return typeof id === "string" ? id : "";
  };

  ctx.clients.handle(METHODS.snapshot, () => snapshot());
  ctx.clients.handle(METHODS.popOut, async () => {
    await popOut.open(WINDOW_TITLE[currentLocale()]);
    return snapshot();
  });
  ctx.clients.handle(METHODS.popIn, async () => {
    await popOut.close();
    return snapshot();
  });

  ctx.clients.handle(METHODS.add, (params?: ScriptDraft) => {
    const title = cleanTitle(params?.title);
    const body = cleanBody(params?.body);
    if (!title && !body.trim()) throw new Error("Title or body is required");
    if (stored.scripts.length >= MAX_SCRIPTS) throw new Error(`At most ${MAX_SCRIPTS} scripts`);
    const id = randomUUID();
    const fallbackTitle = currentLocale() === "zh-CN" ? `讲稿 ${stored.scripts.length + 1}` : `Script ${stored.scripts.length + 1}`;
    const entry = {
      id,
      title: title || fallbackTitle,
      body,
      updatedAt: Date.now(),
    };
    return mutateScripts(() => {
      stored.scripts = [...stored.scripts, entry];
      stored.activeId = id;
      delete stored.sample;
      playback = { activeId: id, playing: false, progress: 0, revision: playback.revision + 1 };
    });
  });

  ctx.clients.handle(METHODS.update, (params?: ScriptDraft & { id?: string }) => {
    const id = idOf(params);
    const current = stored.scripts.find((item) => item.id === id);
    if (!current) throw new Error("Script not found");
    const nextTitle = params?.title !== undefined ? cleanTitle(params.title) : current.title;
    const nextBody = params?.body !== undefined ? cleanBody(params.body) : current.body;
    if (!nextTitle && !nextBody.trim()) throw new Error("Title or body is required");
    return mutateScripts(() => {
      stored.scripts = stored.scripts.map((item) =>
        item.id === id
          ? {
              ...item,
              title: nextTitle || item.title,
              body: nextBody,
              updatedAt: Date.now(),
            }
          : item,
      );
      delete stored.sample;
    });
  });

  ctx.clients.handle(METHODS.remove, (params?: { id?: string }) => {
    const id = idOf(params);
    return mutateScripts(() => {
      stored.scripts = stored.scripts.filter((item) => item.id !== id);
      delete stored.sample;
      if (stored.activeId === id) {
        const fallback = stored.scripts[0]?.id ?? null;
        stored.activeId = fallback;
        playback = { activeId: fallback, playing: false, progress: 0, revision: playback.revision + 1 };
      }
    });
  });

  ctx.clients.handle(METHODS.select, (params?: { id?: string }) => {
    const id = idOf(params);
    if (!stored.scripts.some((item) => item.id === id)) return snapshot();
    return mutateScripts(() => {
      stored.activeId = id;
      playback = { activeId: id, playing: false, progress: 0, revision: playback.revision + 1 };
    });
  });

  ctx.clients.handle(METHODS.move, (params?: { id?: string; to?: number }) =>
    mutateScripts(() => {
      stored.scripts = moveScript(stored.scripts, idOf(params), Number(params?.to));
      delete stored.sample;
    }),
  );

  ctx.clients.handle(METHODS.setSettings, (params?: Partial<PrompterSettings>) => {
    const nextSettings = normalizeSettings(params, stored.settings);
    writeJson(ctx.dataDir, CONFIG_FILE, nextSettings);
    stored.settings = nextSettings;
    return emit();
  });

  ctx.clients.handle(METHODS.setPlaying, (params?: { playing?: boolean; progress?: number }) => {
    if (!playback.activeId) return snapshot();
    const playing = Boolean(params?.playing);
    const nextProgress = params?.progress !== undefined ? clampProgress(params.progress) : playback.progress;
    const restarting = playing && nextProgress >= 0.999;
    playback = {
      ...playback,
      playing,
      resumed: false,
      progress: restarting ? 0 : nextProgress,
      revision: restarting ? playback.revision + 1 : playback.revision,
    };
    return emit();
  });

  ctx.clients.handle(METHODS.setProgress, (params?: { progress?: number; playing?: boolean }) => {
    if (!playback.activeId) return snapshot();
    playback = {
      ...playback,
      progress: clampProgress(params?.progress),
      ...(typeof params?.playing === "boolean" ? { playing: params.playing } : {}),
    };
    return emit();
  });

  ctx.clients.handle(METHODS.reset, () => {
    playback = {
      ...playback,
      playing: false,
      progress: 0,
      revision: playback.revision + 1,
    };
    return emit();
  });

  ctx.clients.handle(METHODS.resume, (params?: Partial<PlaybackResume>) => {
    const untouched = playback.revision === 0 && !playback.playing && playback.progress === 0;
    if (!untouched || !playback.activeId || params?.activeId !== playback.activeId) return snapshot();
    playback = {
      ...playback,
      playing: params.playing === true,
      progress: clampProgress(params.progress),
      revision: 1,
      resumed: true,
    };
    return emit();
  });

  ctx.clients.handle(METHODS.restoreSample, () =>
    mutateScripts(() => {
      const samples = sampleScripts(currentLocale() === "zh-CN");
      stored.scripts = samples;
      stored.activeId = samples[0]?.id ?? null;
      stored.sample = true;
      playback = { activeId: stored.activeId, playing: false, progress: 0, revision: playback.revision + 1 };
    }),
  );

  const island = (ctx as unknown as { island?: IslandHandle }).island;
  if (typeof island?.open === "function") {
    const open = island.open.bind(island);
    ctx.commands.register("open", () => open(PAGE_ID), {
      title: { "zh-CN": "打开提词器", en: "Open Teleprompter" },
    });
  }

  if (popOut.available) {
    ctx.commands.register("pop-out", () => popOut.open(WINDOW_TITLE[currentLocale()]), {
      title: { "zh-CN": "提词器：在独立窗口打开", en: "Teleprompter: Open in its own window" },
    });
  }

  ctx.commands.register(
    "toggle",
    () => {
      if (!playback.activeId) return;
      const nextPlaying = !playback.playing;
      const restarting = nextPlaying && playback.progress >= 0.999;
      playback = {
        ...playback,
        playing: nextPlaying,
        resumed: false,
        progress: restarting ? 0 : playback.progress,
        revision: restarting ? playback.revision + 1 : playback.revision,
      };
      emit();
    },
    { title: { "zh-CN": "提词器：开始或暂停滚动", en: "Teleprompter: Play or pause scrolling" } },
  );

  ctx.commands.register(
    "reset",
    () => {
      playback = { ...playback, playing: false, progress: 0, revision: playback.revision + 1 };
      emit();
    },
    { title: { "zh-CN": "提词器：回到讲稿开头", en: "Teleprompter: Back to start" } },
  );

  reportSetup();
}
