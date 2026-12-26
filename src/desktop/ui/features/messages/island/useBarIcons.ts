import { useState } from "react";
import type { MessagePreview } from "../messagePreview";
import { nextBarIcons, NO_BAR_ICONS, type BarIcon } from "./messageBarIcons.ts";

export function useBarIcons(preview: MessagePreview | null): readonly BarIcon[] {
  const [icons, setIcons] = useState(NO_BAR_ICONS);
  const next = nextBarIcons(icons, preview);
  if (next !== icons) setIcons(next);
  return next;
}
