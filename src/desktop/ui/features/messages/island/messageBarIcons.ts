import type { MessageBarContent } from "../../../lib/settings/types";
import type { MessagePreview, MessageSource } from "../messagePreview";

export type BarIcon = { source: MessageSource; account: string | null };

export const MAX_BAR_ICONS = 3;
export const NO_BAR_ICONS: readonly BarIcon[] = [];

export function barIconsOnly(content: MessageBarContent, onTaskbar: boolean): boolean {
  return content === "icon" || (content === "auto" && onTaskbar);
}

export function nextBarIcons(current: readonly BarIcon[], preview: Pick<MessagePreview, "source" | "account"> | null): readonly BarIcon[] {
  if (!preview) return NO_BAR_ICONS;
  const { source, account = null } = preview;
  if (source === "plugin") return current;
  if (current[0]?.source === source && current[0].account === account) return current;
  return [{ source, account }, ...current.filter((icon) => icon.source !== source)];
}

export function splitBarIcons(icons: readonly BarIcon[]): { shown: readonly BarIcon[]; more: number } {
  return { shown: icons.slice(0, MAX_BAR_ICONS), more: Math.max(0, icons.length - MAX_BAR_ICONS) };
}
