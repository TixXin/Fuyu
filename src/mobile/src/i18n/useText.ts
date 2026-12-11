import { useLocales } from "expo-localization";
import { useMemo } from "react";
import { en } from "./en.ts";
import { fill, resolveLang, type Lang } from "./format.ts";
import { useLangChoice } from "./language.ts";
import { zh, type TextKey } from "./zh.ts";

export function useText() {
  const locales = useLocales();
  const choice = useLangChoice();
  return useMemo(() => {
    const table = resolveLang(choice, locales.map((locale) => locale.languageTag)) === "zh" ? zh : en;
    return (key: TextKey, values?: Record<string, string | number>) => fill(table[key], values);
  }, [locales, choice]);
}

export function useLang(): Lang {
  const locales = useLocales();
  const choice = useLangChoice();
  return resolveLang(choice, locales.map((locale) => locale.languageTag));
}
