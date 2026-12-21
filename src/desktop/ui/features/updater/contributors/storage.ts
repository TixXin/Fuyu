import { readString, writeString } from "../../../lib/storage.ts";
import { CONTRIBUTORS_VIEWS, type ContributorsViewId } from "./types.ts";

export const CONTRIBUTORS_VIEW_STORAGE_KEY = "fuyu-about-contributors-view";

export const DEFAULT_CONTRIBUTORS_VIEW: ContributorsViewId = "isles";

export function normalizeContributorsView(value: unknown): ContributorsViewId {
  if (typeof value === "string" && (CONTRIBUTORS_VIEWS as readonly string[]).includes(value)) {
    return value as ContributorsViewId;
  }
  return DEFAULT_CONTRIBUTORS_VIEW;
}

export function loadContributorsView(): ContributorsViewId {
  return normalizeContributorsView(readString(CONTRIBUTORS_VIEW_STORAGE_KEY));
}

export function saveContributorsView(view: ContributorsViewId): boolean {
  return writeString(CONTRIBUTORS_VIEW_STORAGE_KEY, normalizeContributorsView(view));
}

export function cycleContributorsView(current: ContributorsViewId, delta: -1 | 1): ContributorsViewId {
  const index = CONTRIBUTORS_VIEWS.indexOf(current);
  const start = index >= 0 ? index : 0;
  return CONTRIBUTORS_VIEWS[(start + delta + CONTRIBUTORS_VIEWS.length) % CONTRIBUTORS_VIEWS.length];
}
