import { screenshotActionsV1, type ScreenshotActionEntry } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import { keepScreenshot, readKeptScreenshotText } from "./api";
import { executeCardAction, type CardAction } from "./cardActionRun.ts";
import { screenshotActions, type ScreenshotActionContext, type ScreenshotActionItem, type ScreenshotActionResult } from "./host/actions.mjs";

export type { CardAction };

type RemoteActionEntry = ScreenshotActionEntry & { readsText?: boolean };

const host = windowServices.get(screenshotActionsV1);
const listeners = new Set<() => void>();
const NONE: readonly CardAction[] = [];
let hostList: readonly RemoteActionEntry[] = [];
let combined: readonly CardAction[] = NONE;
let combinedKey = "";
let started = false;

export function mergeActions(local: readonly ScreenshotActionItem[], remote: readonly RemoteActionEntry[]): CardAction[] {
  const ids = new Set(local.map((action) => action.id));
  const fromHost = remote
    .filter((action) => !ids.has(action.id))
    .map((action) => ({
      ...action,
      keeps: action.keeps === true,
      ...(action.readsText === true ? { readsText: true } : {}),
      where: "host" as const,
    }));
  return [...local.map((action) => ({ ...action, where: "window" as const })), ...fromHost].sort((a, b) => a.order - b.order);
}

function recompute() {
  const next = mergeActions(screenshotActions.list(), hostList);
  const key = JSON.stringify(next);
  if (key === combinedKey) return;
  combinedKey = key;
  combined = next.length === 0 ? NONE : next;
  for (const listener of [...listeners]) listener();
}

function takeHost(list: unknown) {
  hostList = Array.isArray(list) ? (list as RemoteActionEntry[]) : [];
  recompute();
}

function start() {
  if (started) return;
  started = true;
  screenshotActions.subscribe(recompute);
  const load = () => {
    host.list().then((answer) => takeHost(answer?.actions), () => takeHost([]));
  };
  load();
  void host.on("changed", (event) => takeHost(event?.actions));
  windowServices.watch(load);
}

export function subscribeCardActions(listener: () => void) {
  start();
  listeners.add(listener);
  recompute();
  return () => {
    listeners.delete(listener);
  };
}

export function cardActions() {
  return combined;
}

export function runCardAction(action: CardAction, context: ScreenshotActionContext): Promise<ScreenshotActionResult> {
  return executeCardAction(action, context, {
    keepScreenshot,
    readKeptScreenshotText,
    runWindow: (id, ready) => screenshotActions.run(id, ready),
    runHost: (id, ready) => host.run({ id, context: ready }),
  });
}
