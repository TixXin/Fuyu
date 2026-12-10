import { useLocales } from "expo-localization";
import { useMemo } from "react";
import { en } from "./en.ts";
import { fill, pickLang } from "./format.ts";
import { zh, type TextKey } from "./zh.ts";

export function useText() {
  const locales = useLocales();
  return useMemo(() => {
    const table = pickLang(locales.map((locale) => locale.languageTag)) === "zh" ? zh : en;
    return (key: TextKey, values?: Record<string, string | number>) => fill(table[key], values);
  }, [locales]);
}
