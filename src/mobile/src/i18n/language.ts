import { storedChoice } from "../core/storedChoice.ts";
import { readLangChoice, type LangChoice } from "./format.ts";

export const language = storedChoice<LangChoice>("fuyu.lang.v1", readLangChoice);

export function useLangChoice(): LangChoice {
  return language.useValue();
}
