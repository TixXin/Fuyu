import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { MarketFocusTarget } from "../marketTarget.ts";

export type SearchIsland = {
  openedAt: number;
  query: string;
  collapse: () => void;
  openPage: (page: string) => void;
  openMarket: (target?: MarketFocusTarget) => void;
};

export const searchIsland = createRunnerStore<SearchIsland | null>(null);

let shown = false;

export function setSearchShown(next: boolean): void {
  shown = next;
}

export function isSearchShown(): boolean {
  return shown;
}
