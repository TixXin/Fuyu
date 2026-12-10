import { useSyncExternalStore } from "react";
import { readJsonNow, writeJson } from "../core/storage.ts";
import { readLangChoice, type LangChoice } from "./format.ts";

const LANG_KEY = "fuyu.lang.v1";
const listeners = new Set<() => void>();
let choice: LangChoice | null = null;

function current(): LangChoice {
  if (choice === null) choice = readLangChoice(readJsonNow<unknown>(LANG_KEY));
  return choice;
}

export const language = {
  get: current,
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
  async set(next: LangChoice) {
    if (next === current()) return;
    choice = next;
    for (const listener of listeners) listener();
    await writeJson(LANG_KEY, next);
  },
};

export function useLangChoice(): LangChoice {
  return useSyncExternalStore(language.subscribe, language.get, language.get);
}
