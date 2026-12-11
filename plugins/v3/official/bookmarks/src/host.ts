import { readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { messagesV1 } from "@fuyu/plugin-services";
import { isProfileDir, parseBookmarks, profileRoots, viewFor, type Bookmark, type BookmarkFile } from "./model.ts";
import { COMMAND_TITLE, TEXT, type Locale } from "./text.ts";

export const name = "@fuyu/bookmarks";
export const inject = { commands: null, "messages/v1": null };

const COMMAND = "search";

type Cached = { mtimeMs: number; bookmarks: Bookmark[] };

function listFiles(): BookmarkFile[] {
  const files: BookmarkFile[] = [];
  // eslint-disable-next-line fuyu/review-sensitive -- the browsers keep their bookmark files under the user's home folder
  for (const root of profileRoots(process.platform, homedir(), process.env.LOCALAPPDATA)) {
    let names: string[];
    try {
      names = readdirSync(join(...root.parts));
    } catch {
      continue;
    }
    for (const profile of names.filter(isProfileDir).sort()) {
      const path = join(...root.parts, profile, "Bookmarks");
      try {
        if (statSync(path).isFile()) files.push({ browser: root.browser, profile, path });
      } catch {
        continue;
      }
    }
  }
  return files;
}

export function apply(ctx: Context) {
  const localeOf = (): Locale => {
    try {
      return ctx.locale.current === "en" ? "en" : "zh-CN";
    } catch {
      return "zh-CN";
    }
  };
  const cache = new Map<string, Cached>();

  const load = () => {
    const files = listFiles();
    const all: Bookmark[] = [];
    for (const file of files) {
      try {
        const { mtimeMs } = statSync(file.path);
        let entry = cache.get(file.path);
        if (!entry || entry.mtimeMs !== mtimeMs) {
          entry = { mtimeMs, bookmarks: parseBookmarks(readFileSync(file.path, "utf8"), file) };
          cache.set(file.path, entry);
        }
        all.push(...entry.bookmarks);
      } catch {
        cache.delete(file.path);
      }
    }
    return { files: files.length, bookmarks: all };
  };

  const views = typeof ctx.commands.view === "function" && typeof ctx.commands.onAction === "function";
  const messages = ctx.services.get(messagesV1);

  ctx.commands.register(
    COMMAND,
    () => {
      if (views) return null;
      const text = TEXT[localeOf()];
      void Promise.resolve(messages.notify({ source: name, pluginId: name, title: text.title, body: text.needsUpdate, durationMs: 5000, layout: "inline" })).catch(() => undefined);
      return null;
    },
    { title: COMMAND_TITLE },
  );

  if (!views) return;
  const commands = ctx.commands as Required<Context["commands"]>;

  commands.view("search", ({ query, args, locale }) => {
    const { files, bookmarks } = load();
    return viewFor(bookmarks, args, query, locale as Locale, files);
  });

  commands.onAction("search", ({ action, item }) => {
    if (action === "details" && item) return { push: { command: COMMAND, args: { id: item.id } } };
    return undefined;
  });
}
