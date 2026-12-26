import { tellThisWindow } from "../../lib/settings-backup/storage.ts";
import { ISLAND_PAGES_KEY, loadIslandPages, readIslandPages, sameIslandPages, type IslandPagesLayout } from "../../lib/settings/islandPages.ts";
import { applySideDockSplitPreset, SIDE_DOCKS_KEY, loadSideDocks, normalizeSideDocks, readSideDocks, type SideDocksSettings } from "../../lib/settings/sideDocks.ts";
import { STORAGE_KEY, loadSettings } from "../../lib/settings/storage.ts";
import type { IslandForm } from "../../lib/settings/types";
import { readJson, readString, removeItem, writeJson, writeString } from "../../lib/storage.ts";
import { ISLAND_POSITION_STORAGE_KEY } from "../island/storage.ts";
import type { DirectorDispatchState } from "./directorDispatch.ts";
import { ONBOARDING_ORIGINAL_STORAGE_KEY } from "./storage.ts";

type DemoOriginal = {
  place: { islandForm: IslandForm; position: string | null; demoForm?: IslandForm };
  sides: { sideDocks: string | null; pages: string | null };
};

type CapturedInMemory = Pick<DirectorDispatchState, "savedAnchor" | "savedSideDocks">;

const isText = (value: unknown): value is string | null => value === null || typeof value === "string";

function readDemoOriginal(): DemoOriginal | null {
  const raw = readJson(ONBOARDING_ORIGINAL_STORAGE_KEY) as Partial<DemoOriginal> | null | undefined;
  if (!raw || typeof raw !== "object" || !raw.place || !raw.sides) return null;
  if (typeof raw.place.islandForm !== "string" || !isText(raw.place.position)) return null;
  if (!isText(raw.sides.sideDocks) || !isText(raw.sides.pages)) return null;
  return { place: raw.place, sides: raw.sides };
}

export function splitForDemo(sideDocks: SideDocksSettings, layout: IslandPagesLayout) {
  return sideDocks.left.enabled && sideDocks.right.enabled ? null : applySideDockSplitPreset(sideDocks, layout);
}

export function keepDemoOriginal(captured: CapturedInMemory, shownForm?: IslandForm) {
  const kept = readDemoOriginal();
  const demoForm = shownForm ?? (captured.savedAnchor ? kept?.place.demoForm : undefined);
  const original: DemoOriginal = {
    place: {
      ...(kept && captured.savedAnchor ? kept.place : { islandForm: loadSettings().islandForm, position: readString(ISLAND_POSITION_STORAGE_KEY) }),
      demoForm,
    },
    sides: kept && captured.savedSideDocks
      ? kept.sides
      : { sideDocks: readString(SIDE_DOCKS_KEY), pages: readString(ISLAND_PAGES_KEY) },
  };
  writeJson(ONBOARDING_ORIGINAL_STORAGE_KEY, original);
}

export function forgetDemoOriginal() {
  removeItem(ONBOARDING_ORIGINAL_STORAGE_KEY);
}

function readPlace(raw: string | null): { edge?: unknown; taskbar?: unknown } | null {
  try {
    return JSON.parse(raw ?? "null") as { edge?: unknown; taskbar?: unknown } | null;
  } catch {
    return null;
  }
}

export function takeUpDemoOriginal(): CapturedInMemory {
  const kept = readDemoOriginal();
  if (!kept) return { savedAnchor: null, savedSideDocks: null };
  const position = readPlace(kept.place.position);
  const edge = position?.edge;
  return {
    savedAnchor: {
      islandForm: kept.place.islandForm,
      edge: edge === "left" || edge === "right" || edge === "bottom" ? edge : "top",
      taskbarDocked: position?.taskbar === true,
    },
    savedSideDocks: { sideDocks: readSideDocks(kept.sides.sideDocks), layout: readIslandPages(kept.sides.pages) },
  };
}

function put(key: string, value: string | null) {
  const old = readString(key);
  if (old === value) return;
  if (value === null) removeItem(key);
  else writeString(key, value);
  tellThisWindow(key, old, value);
}

function withoutLastPages(sideDocks: SideDocksSettings) {
  const { left, right } = sideDocks;
  return { ...sideDocks, left: { ...left, lastPage: null }, right: { ...right, lastPage: null } };
}

function putBackPlace({ islandForm, position, demoForm }: DemoOriginal["place"]) {
  const form = loadSettings().islandForm;
  const settings = readJson(STORAGE_KEY) as Record<string, unknown> | null | undefined;
  if (!settings || typeof settings !== "object" || Array.isArray(settings)) return;
  if (form !== islandForm && form !== demoForm) return;
  if (form !== islandForm) put(STORAGE_KEY, JSON.stringify({ ...settings, islandForm }));
  put(ISLAND_POSITION_STORAGE_KEY, position);
}

function putBackSides(sides: DemoOriginal["sides"]) {
  const before = { settings: readSideDocks(sides.sideDocks), layout: readIslandPages(sides.pages) };
  const demo = splitForDemo(before.settings, before.layout) ?? before;
  const docks = JSON.stringify(withoutLastPages(loadSideDocks()));
  const pages = loadIslandPages();
  const docksUntouched = [before, demo].some(({ settings }) => JSON.stringify(withoutLastPages(normalizeSideDocks(settings))) === docks);
  const pagesUntouched = [before, demo].some(({ layout }) => sameIslandPages(layout, pages));
  if (!docksUntouched || !pagesUntouched) return;
  put(SIDE_DOCKS_KEY, sides.sideDocks);
  put(ISLAND_PAGES_KEY, sides.pages);
}

export function putBackDemoOriginal() {
  const kept = readDemoOriginal();
  if (kept) {
    putBackPlace(kept.place);
    putBackSides(kept.sides);
  }
  forgetDemoOriginal();
}
