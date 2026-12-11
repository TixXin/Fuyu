import type { IslandPageCandidate } from "../plugin-kernel/islandPageRequest.ts";
import { defineSlot } from "../plugin-kernel/slots";
import { pageTarget } from "./pageTarget.ts";

const pageSlot = defineSlot<object>("island.page/v1");

export function islandPages(): IslandPageCandidate[] {
  return pageSlot.items().map(({ id, owner, external }) => ({ id, owner, external }));
}

export function openablePage(page: string | null | undefined, plugin: string | null): string | null {
  if (!page) return null;
  const target = pageTarget(page, plugin, islandPages());
  if (!target) console.warn(`[search] ${plugin ?? "a built-in source"} asked to open island page ${page}, which is not one of its own pages`);
  return target;
}
