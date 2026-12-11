export type TrayCardTone = "neutral" | "accent" | "success" | "warning" | "danger";
export type TrayCardAction = { command: string; label: string };
export type TrayCardItem = { id: string; title: string; caption: string | null; action: TrayCardAction | null };
export type TrayCardButton = { id: string; label: string; command: string };

export type TrayCardBody =
  | { kind: "status"; title: string | null; value: string; caption: string | null; tone: TrayCardTone | null }
  | { kind: "list"; title: string | null; items: TrayCardItem[] }
  | { kind: "controls"; title: string | null; controls: TrayCardButton[] };

export type TrayPluginCard = { plugin: string; name: string; card: TrayCardBody };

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

export function cardIsEmpty(card: TrayCardBody) {
  if (card.kind === "list") return card.items.length === 0;
  if (card.kind === "controls") return card.controls.length === 0;
  return card.value === "";
}

export function shownTrayCards(cards: readonly TrayPluginCard[], enabled: readonly string[]) {
  const shown: TrayPluginCard[] = [];
  for (const plugin of enabled) {
    const card = cards.find((item) => item.plugin === plugin);
    if (card && !cardIsEmpty(card.card)) shown.push(card);
  }
  return shown;
}

export function cardCommandId(plugin: string, command: string) {
  return `${plugin}\n${command}`;
}
