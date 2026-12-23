import { act } from "react";
import { emit } from "@tauri-apps/api/event";
import { DEV_ISLAND_ACTION_EVENT } from "../../../src/desktop/ui/features/plugin-kernel/island-bridge/api";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { settingsCategories } from "../../../src/desktop/ui/windows/settings/categories";
import { openSettingsPageId, settingsPageSteps } from "../settings/settingsPageSteps";
import type { IpcLedger } from "../../../src/desktop/ui/features/plugin-kernel/ipcLedger";

export type Places = Map<string, Set<string>>;

export interface Domains {
  classes: ReadonlyMap<string, string>;
  commands: ReadonlyMap<string, string>;
  events: ReadonlyMap<string, string>;
}

const ACTIVE_CLASSES = [
  "settings-sidebar__item--active",
  "settings-tabs__tab--active",
  "settings-subtabs__tab--active",
];

const nextFrame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));

export async function flush() {
  await act(async () => {
    await Promise.resolve();
  });
  await nextFrame();
}

export async function waitUntil(condition: () => boolean, maxFrames = 120): Promise<boolean> {
  if (condition()) return true;
  for (let i = 0; i < maxFrames; i += 1) {
    await nextFrame();
    if (condition()) return true;
  }
  return condition();
}

export async function arrived(condition: () => boolean): Promise<void> {
  while (!condition()) await nextFrame();
}

function isActive(element: HTMLElement): boolean {
  return (
    element.getAttribute("aria-selected") === "true" ||
    element.getAttribute("aria-current") === "page" ||
    ACTIVE_CLASSES.some((name) => element.classList.contains(name))
  );
}

function classesNow(): Set<string> {
  const found = new Set<string>();
  for (const element of document.querySelectorAll("#root [class]")) {
    for (const name of element.classList) found.add(name);
  }
  return found;
}

const hasIslandPageContent = () => Boolean(document.querySelector(".island__content > :not(.island-page-arrow)"));
const hasSettingsContent = () => Boolean(document.querySelector(".editor-panel > *"));

export async function walk(report: (place: string) => void = () => {}): Promise<Places> {
  const places: Places = new Map();
  const record = (label: string) => {
    places.set(label, classesNow());
    report(label);
  };
  report("waiting for the collapsed island");
  await arrived(() => Boolean(document.querySelector(".island__open-button")));
  record("island collapsed");
  await act(async () => {
    document.querySelector<HTMLElement>(".island__open-button")!.click();
  });
  report("waiting for the expanded island");
  await arrived(() => Boolean(document.querySelector(".island--expanded")) && hasIslandPageContent());
  record("island expanded");
  for (const page of windowSlots("island").items("island.page/v1").map((item) => item.id)) {
    await act(async () => {
      await emit(DEV_ISLAND_ACTION_EVENT, { action: "open", page });
    });
    report(`waiting for the island page ${page}`);
    await arrived(hasIslandPageContent);
    record(`island page ${page}`);
  }
  const msgBtn = document.querySelector<HTMLElement>(".island__header button.island-message-button, button.island-message-button");
  if (msgBtn) {
    await act(async () => {
      msgBtn.click();
    });
    await waitUntil(() => Boolean(document.querySelector(".message-panel, .island-message-panel")), 30);
    record("island messages");
  }
  report("waiting for the settings sidebar");
  await arrived(() => Boolean(document.querySelector(".settings-sidebar__item")));
  for (const page of settingsCategories()) {
    if (openSettingsPageId() !== page) {
      const steps = settingsPageSteps(page);
      for (let i = 0; i < steps.length; i += 1) {
        const element = document.querySelector<HTMLElement>(steps[i]);
        if (!element) break;
        const nextSelector = i + 1 < steps.length ? steps[i + 1] : null;
        if (!isActive(element) || (nextSelector !== null && !document.querySelector(nextSelector))) {
          await act(async () => {
            element.click();
          });
        }
        if (nextSelector !== null) {
          await waitUntil(() => openSettingsPageId() === page || Boolean(document.querySelector(nextSelector)), 20);
        } else {
          await waitUntil(() => openSettingsPageId() === page, 20);
        }
      }
    }
    if (openSettingsPageId() === page) {
      report(`waiting for the settings page ${page}`);
      await arrived(hasSettingsContent);
      record(`settings ${page}`);
    }
  }
  return places;
}

export function ownersOfItems(): Set<string> {
  const owners = new Set<string>();
  for (const window of ["island", "settings"] as const) {
    const registry = windowSlots(window);
    for (const name of registry.names()) for (const item of registry.items(name)) owners.add(item.owner);
  }
  return owners;
}

export function seenIn(places: Places, classes: ReadonlyMap<string, string>, id: string): string[] {
  const mine = [...classes].filter(([, owner]) => owner === id).map(([name]) => name);
  return [...places].filter(([, seen]) => mine.some((name) => seen.has(name))).map(([label]) => label);
}

export function residue(id: string, places: Places, domains: Domains, ledger: IpcLedger, callsBefore: Record<string, number>): string[] {
  const found: string[] = [];
  const mine = (table: ReadonlyMap<string, string>) => [...table].filter(([, owner]) => owner === id).map(([name]) => name);
  for (const window of ["island", "settings"] as const) {
    const registry = windowSlots(window);
    for (const name of registry.names()) {
      const items = registry.items(name).filter((item) => item.owner === id);
      if (items.length) found.push(`${id}: ${window} still shows ${items.map((item) => item.id).join(", ")} in ${name}`);
    }
  }
  const classes = mine(domains.classes);
  for (const [label, seen] of places) {
    const left = classes.filter((name) => seen.has(name));
    if (left.length) found.push(`${id}: ${label} still renders .${left.slice(0, 3).join(", .")}${left.length > 3 ? ` (+${left.length - 3})` : ""}`);
  }
  const { calls } = ledger.snapshot();
  for (const command of mine(domains.commands)) {
    const more = (calls[command] ?? 0) - (callsBefore[command] ?? 0);
    if (more > 0) found.push(`${id}: called ${command} ${more} times while off`);
  }
  for (const event of mine(domains.events)) {
    const count = ledger.listening(event);
    if (count > 0) found.push(`${id}: still listens to ${event} (${count})`);
  }
  return found;
}
