import { storedChoice } from "../../core/storedChoice.ts";
import { readJellyLook, readJellyStyle, shownStyle, type JellyLook, type JellyStyle } from "./jellyLook.ts";

export const jellyLook = storedChoice<JellyLook>("fuyu.jelly.v1", readJellyLook);
export const desktopJelly = storedChoice<JellyStyle>("fuyu.jelly.desktop.v1", readJellyStyle);

export function useJellyLook(): JellyLook {
  return jellyLook.useValue();
}

export function useJellyStyle(look?: JellyLook): JellyStyle {
  const chosen = jellyLook.useValue();
  const desktop = desktopJelly.useValue();
  return shownStyle(look ?? chosen, desktop);
}
