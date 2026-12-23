import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { messagesV1 } from "@fuyu/plugin-services";
import { bindLocale, currentLocale } from "./locale.ts";
import { registerCountdownService } from "./countdownService.ts";
import {
  MAX_ITEMS,
  METHODS,
  TOPICS,
  applyDraft,
  cleanKind,
  cleanTitle,
  moveItem,
  normalizeSettings,
  normalizeStored,
  resolveDateDraft,
  sampleItems,
  sanitizeBackground,
  toView,
  togglePin,
  withRepeat,
  type CountdownSettings,
  type CountdownSnapshot,
  type ItemDraft,
  type StoredCountdown,
} from "./model.ts";
import { dueReminders, markReminded, type DueReminder } from "./reminders.ts";
import { cleanRepeatRule } from "./repeat.ts";
import { text } from "./text.ts";

export const name = "@fuyu/countdown";
export const inject = { clients: null, settings: { required: false } };

const SETUP_HINT = { "zh-CN": "添加一个日期", en: "Add a date" };

function readStored(file: string): StoredCountdown {
  if (!existsSync(file)) {
    return { ...normalizeStored(null), items: sampleItems(currentLocale() === "zh-CN"), sample: true };
  }
  try {
    return normalizeStored(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return normalizeStored(null);
  }
}

function requireRepeat(draft: ItemDraft | undefined) {
  const rule = draft?.repeatRule;
  if (rule !== undefined && rule !== null && !cleanRepeatRule(rule)) throw new Error("Invalid repeat");
}

function notice(due: DueReminder): { title: string; body: string } {
  const { item } = due;
  if (due.type === "ahead") return { title: text.remindAheadTitle(item.title, due.days), body: text.remindAheadBody(due.date) };
  const title = due.years > 0 ? text.remindTodayYears(item.title, due.years) : text.remindTodayTitle(item.title);
  return { title, body: text.remindTodayBody };
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const messages = ctx.services.get(messagesV1);
  const stateFile = join(ctx.dataDir, "countdown.json");
  let stored = readStored(stateFile);
  let writeSeq = 0;

  function saveStrict() {
    mkdirSync(ctx.dataDir, { recursive: true });
    const temp = `${stateFile}.${Date.now()}.${++writeSeq}.tmp`;
    try {
      writeFileSync(temp, `${JSON.stringify(stored, null, 2)}\n`, "utf8");
      renameSync(temp, stateFile);
    } catch (error) {
      try {
        rmSync(temp, { force: true });
      } catch {
        void 0;
      }
      throw error;
    }
  }

  function saveQuietly() {
    try {
      saveStrict();
    } catch {
      void 0;
    }
  }

  function settings(): CountdownSettings {
    const { items: _items, reminded: _reminded, sample: _sample, ...rest } = stored;
    return rest;
  }

  function snapshot(): CountdownSnapshot {
    return { items: stored.items.map(toView), settings: settings(), sample: Boolean(stored.sample), at: Date.now() };
  }

  function reportSetup() {
    try {
      ctx.settings?.setup?.({ needed: stored.items.length === 0, hint: SETUP_HINT })?.catch(() => {});
    } catch {}
  }

  const countdownService = registerCountdownService(ctx, snapshot);

  function mutate(change: () => void): CountdownSnapshot {
    const before = JSON.parse(JSON.stringify(stored)) as typeof stored;
    change();
    try {
      saveStrict();
    } catch (error) {
      stored = before;
      throw error;
    }
    reportSetup();
    const next = snapshot();
    ctx.clients.publish(TOPICS.snapshot, next);
    countdownService.notifyChanged(next);
    return next;
  }

  function quiet(id: string) {
    stored.reminded = markReminded(stored.reminded, [id], Date.now());
  }

  let reminding = false;
  async function remind() {
    if (reminding) return;
    reminding = true;
    try {
      const at = Date.now();
      for (const entry of dueReminders(stored.items.map(toView), settings(), stored.reminded, at)) {
        const sent = await messages
          .notify({ source: name, pluginId: name, ...notice(entry), durationMs: 10_000 })
          .then(() => true, () => false);
        if (!sent) break;
        stored.reminded = markReminded(stored.reminded, [entry.item.id], at);
        saveQuietly();
      }
    } finally {
      reminding = false;
    }
  }

  const idOf = (params: unknown) => {
    const id = (params as { id?: unknown } | undefined)?.id;
    return typeof id === "string" ? id : "";
  };

  ctx.clients.handle(METHODS.snapshot, () => snapshot());

  ctx.clients.handle(METHODS.add, (params?: ItemDraft) => {
    const title = cleanTitle(params?.title);
    const resolved = resolveDateDraft(params ?? {});
    if (!title || !resolved) throw new Error("Invalid title or date");
    requireRepeat(params);
    if (stored.items.length >= MAX_ITEMS) throw new Error(`At most ${MAX_ITEMS} dates`);
    const id = randomUUID();
    return mutate(() => {
      stored.items = [
        ...stored.items,
        withRepeat(
          {
            id,
            title,
            date: resolved.date,
            ...(resolved.calendar === "lunar" && resolved.lunar ? { calendar: "lunar" as const, lunar: resolved.lunar } : {}),
            pinned: stored.items.length === 0,
            kind: cleanKind(params?.kind),
            repeat: false,
            bgRev: null,
            backgroundDataUrl: null,
          },
          params?.repeat === true,
          params?.repeatRule,
        ),
      ];
      delete stored.sample;
      quiet(id);
    });
  });

  ctx.clients.handle(METHODS.update, (params?: ItemDraft & { id?: string }) => {
    const id = idOf(params);
    requireRepeat(params);
    return mutate(() => {
      stored.items = stored.items.map((item) => (item.id === id ? applyDraft(item, params ?? {}) : item));
      delete stored.sample;
      quiet(id);
    });
  });

  ctx.clients.handle(METHODS.remove, (params?: { id?: string }) => {
    const id = idOf(params);
    return mutate(() => {
      stored.items = stored.items.filter((item) => item.id !== id);
      delete stored.sample;
    });
  });

  ctx.clients.handle(METHODS.pin, (params?: { id?: string }) =>
    mutate(() => {
      stored.items = togglePin(stored.items, idOf(params));
      delete stored.sample;
    }),
  );

  ctx.clients.handle(METHODS.move, (params?: { id?: string; to?: number }) =>
    mutate(() => {
      stored.items = moveItem(stored.items, idOf(params), Number(params?.to));
      delete stored.sample;
    }),
  );

  ctx.clients.handle(METHODS.setBackground, (params?: { id?: string; backgroundDataUrl?: string | null }) => {
    const id = idOf(params);
    const bg = sanitizeBackground(params?.backgroundDataUrl);
    if (params?.backgroundDataUrl && !bg) throw new Error("Background image is too large or not an image");
    return mutate(() => {
      stored.items = stored.items.map((item) =>
        item.id === id ? { ...item, backgroundDataUrl: bg, bgRev: bg ? Date.now() : null } : item,
      );
      delete stored.sample;
    });
  });

  ctx.clients.handle(METHODS.background, (params?: { id?: string }) => {
    const id = idOf(params);
    return { dataUrl: stored.items.find((item) => item.id === id)?.backgroundDataUrl ?? null };
  });

  ctx.clients.handle(METHODS.setSettings, (params?: Partial<CountdownSettings>) =>
    mutate(() => {
      stored = {
        ...normalizeSettings(params, settings()),
        items: stored.items,
        reminded: stored.reminded,
        ...(stored.sample ? { sample: true } : {}),
      };
    }),
  );

  ctx.clients.handle(METHODS.restoreSample, () => {
    if (stored.items.length > 0 && !stored.sample) return snapshot();
    return mutate(() => {
      stored.items = sampleItems(currentLocale() === "zh-CN");
      stored.sample = true;
    });
  });

  reportSetup();
  ctx.setTimeout(() => void remind(), 5_000);
  ctx.setInterval(() => void remind(), 60_000);
}
