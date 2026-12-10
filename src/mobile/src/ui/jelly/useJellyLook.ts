import { storedChoice } from "../../core/storedChoice.ts";
import { readJellyLook, type JellyLook } from "./jellyLook.ts";

export const jellyLook = storedChoice<JellyLook>("fuyu.jelly.v1", readJellyLook);

export function useJellyLook(): JellyLook {
  return jellyLook.useValue();
}
