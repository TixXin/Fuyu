import { clearEntryTimer, isSurfaceObject } from "./islandSurfaceCommon.mjs";

export const SURFACE_BUILTIN_PAGE_IDS = Object.freeze([
  "settings",
  "todo",
  "calendar",
  "music",
  "clipboard",
  "shelf",
  "file-shelf",
  "text-actions",
  "screenshots",
  "timer",
  "qq",
  "wechat",
  "agents",
  "translation",
  "fuyu",
  "search",
  "ask",
  "actions",
  "mail",
  "messages",
]);

export function ownedByOtherPlugin(allOwnedPages, plugin, page) {
  if (!allOwnedPages || typeof allOwnedPages !== "object") return false;
  for (const [owner, pages] of Object.entries(allOwnedPages)) {
    if (owner !== plugin && Array.isArray(pages) && pages.includes(page)) return true;
  }
  return false;
}

export function reconcilePendingPageClaims(entries, allOwnedPages, kinds) {
  if (!allOwnedPages || typeof allOwnedPages !== "object") return false;
  let changed = false;
  for (const [plugin, entry] of entries) {
    for (const kind of kinds) {
      const claim = entry[kind];
      if (!claim) continue;
      if (ownedByOtherPlugin(allOwnedPages, plugin, claim.page)) {
        clearEntryTimer(entry, kind);
        entry[kind] = null;
        changed = true;
        continue;
      }
      if (!Object.hasOwn(allOwnedPages, plugin)) continue;
      const owned = allOwnedPages[plugin];
      if (Array.isArray(owned) && owned.includes(claim.page)) {
        if (claim.pending) {
          const { pending: _pending, ...verified } = claim;
          entry[kind] = verified;
          changed = true;
        }
      } else {
        clearEntryTimer(entry, kind);
        entry[kind] = null;
        changed = true;
      }
    }
  }
  return changed;
}

export function normalizeOwnedPagesPolicy(params, current) {
  if (!isSurfaceObject(params.ownedPages)) return current.ownedPages ?? null;
  const next = {};
  for (const [id, pages] of Object.entries(params.ownedPages)) {
    if (!Array.isArray(pages)) continue;
    next[id] = pages.filter((page) => typeof page === "string" && page.trim() !== "").map((page) => page.trim());
  }
  return next;
}
