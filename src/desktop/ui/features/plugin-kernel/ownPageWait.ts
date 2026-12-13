import { ownIslandPage, type IslandPageCandidate, type OwnIslandPage } from "./islandPageRequest.ts";

export const OWN_PAGE_WAIT_MS = 8_000;

export interface OwnPageSource {
  pages: () => readonly IslandPageCandidate[];
  settled: (plugin: string) => boolean;
  subscribe: (listener: () => void) => () => void;
}

function look(plugin: string, page: string | undefined, source: OwnPageSource): OwnIslandPage | null {
  const found = ownIslandPage(plugin, page, source.pages());
  if (source.settled(plugin)) return found;
  if ("refusal" in found) return found.refusal === "not-owner" ? found : null;
  return found.page === plugin ? null : found;
}

export function whenOwnIslandPage(plugin: string, page: string | undefined, source: OwnPageSource, waitMs = OWN_PAGE_WAIT_MS): Promise<OwnIslandPage> {
  const now = look(plugin, page, source);
  if (now) return Promise.resolve(now);
  return new Promise((resolve) => {
    const finish = (result: OwnIslandPage) => {
      clearTimeout(timer);
      unsubscribe();
      resolve(result);
    };
    const timer = setTimeout(() => finish({ refusal: "timeout" }), waitMs);
    const unsubscribe = source.subscribe(() => {
      const result = look(plugin, page, source);
      if (result) finish(result);
    });
  });
}
