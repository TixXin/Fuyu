import {
  VIEW_PROTOCOL_VERSION,
  adaptViewForSurface,
  fromTrayCard,
  normalizeTone,
  resolveViewText,
  type ViewDocument,
} from "@fuyu/plugin-view";

export type TrayCardTone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";
export type TrayCardAction = { command: string; label: string };
export type TrayCardItem = { id: string; title: string; caption: string | null; action: TrayCardAction | null };
export type TrayCardButton = { id: string; label: string; command: string };

export type TrayCardBody =
  | { kind: "status"; title: string | null; value: string; caption: string | null; tone: TrayCardTone | null }
  | { kind: "list"; title: string | null; items: TrayCardItem[] }
  | { kind: "controls"; title: string | null; controls: TrayCardButton[] };

export type TrayPluginCard = { plugin: string; name: string; card: TrayCardBody; view?: ViewDocument | null };

export function parseTrayPluginCards(raw: string | null): string[] {
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return [...new Set(parsed.filter((id): id is string => typeof id === "string" && id !== ""))];
  } catch {
    return [];
  }
}

export function toggleTrayPluginCard(ids: readonly string[], plugin: string, on: boolean) {
  const rest = ids.filter((id) => id !== plugin);
  return on ? [...rest, plugin] : rest;
}

export function isTrayViewDocument(value: unknown): value is ViewDocument {
  return (
    value !== null &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    (value as { protocol?: unknown }).protocol === VIEW_PROTOCOL_VERSION &&
    typeof (value as { block?: unknown }).block === "object" &&
    (value as { block?: unknown }).block !== null
  );
}

export function trayCardView(item: TrayPluginCard, locale = "zh-CN"): ViewDocument {
  if (isTrayViewDocument(item.view)) {
    return adaptViewForSurface(item.view, "tray", { locale }).view;
  }
  const legacy = item.card;
  if (legacy.kind === "status") {
    return fromTrayCard(
      {
        kind: "status",
        ...(legacy.title ? { title: legacy.title } : {}),
        value: legacy.value,
        ...(legacy.caption ? { caption: legacy.caption } : {}),
        ...(legacy.tone ? { tone: legacy.tone === "info" ? "accent" : legacy.tone } : {}),
      },
      { title: legacy.title ?? undefined },
    );
  }
  if (legacy.kind === "list") {
    return fromTrayCard(
      {
        kind: "list",
        ...(legacy.title ? { title: legacy.title } : {}),
        items: legacy.items.map((entry) => ({
          id: entry.id,
          title: entry.title,
          ...(entry.caption ? { caption: entry.caption } : {}),
          ...(entry.action ? { action: entry.action } : {}),
        })),
      },
      { title: legacy.title ?? undefined },
    );
  }
  return fromTrayCard(
    {
      kind: "controls",
      ...(legacy.title ? { title: legacy.title } : {}),
      controls: legacy.controls.map((control) => ({
        id: control.id,
        label: control.label,
        command: control.command,
      })),
    },
    { title: legacy.title ?? undefined },
  );
}

export function cardIsEmpty(card: TrayCardBody, view?: ViewDocument | null) {
  if (isTrayViewDocument(view)) {
    const block = view.block;
    if (block.type === "list") return (block.items?.length ?? 0) === 0 && (block.sections?.every((section) => section.items.length === 0) ?? true);
    if (block.type === "controls") return block.items.length === 0;
    if (block.type === "metric") return resolveViewText(block.value, "zh-CN").trim() === "";
    return false;
  }
  if (card.kind === "list") return card.items.length === 0;
  if (card.kind === "controls") return card.controls.length === 0;
  return card.value === "";
}

export function shownTrayCards(cards: readonly TrayPluginCard[], enabled: readonly string[]) {
  const shown: TrayPluginCard[] = [];
  for (const plugin of enabled) {
    const card = cards.find((item) => item.plugin === plugin);
    if (card && !cardIsEmpty(card.card, card.view)) shown.push(card);
  }
  return shown;
}

export function cardCommandId(plugin: string, command: string) {
  return `${plugin}\n${command}`;
}

export function cardActionTarget(plugin: string, actionId: string) {
  return `${plugin}\n${actionId}`;
}

export function trayCardTone(tone: unknown): TrayCardTone {
  return normalizeTone(typeof tone === "string" ? tone : undefined, "neutral");
}
