import type { Context } from "@fuyu/plugin-base";

export type Locale = "zh-CN" | "en";

type LocaleSource = Pick<Context["locale"], "current" | "onChange">;

let source: LocaleSource | null = null;
const listeners = new Set<() => void>();

function normalize(language: string): Locale {
  return language.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

function systemLocale(): Locale {
  let language = typeof navigator !== "undefined" && typeof navigator.language === "string" ? navigator.language : "";
  if (!language) {
    try {
      language = Intl.DateTimeFormat().resolvedOptions().locale;
    } catch {
      language = "";
    }
  }
  return normalize(language);
}

export function currentLocale(): Locale {
  try {
    if (source && typeof source.current === "string") return normalize(source.current);
  } catch {
    return systemLocale();
  }
  return systemLocale();
}

export function onLocaleChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function notify(): void {
  for (const listener of [...listeners]) listener();
}

export function bindLocale(ctx: { readonly locale?: LocaleSource | null }): void {
  let next: LocaleSource | null | undefined;
  try {
    next = ctx.locale;
  } catch {
    return;
  }
  if (!next || typeof next.onChange !== "function") return;
  const before = currentLocale();
  source = next;
  next.onChange(notify);
  if (currentLocale() !== before) notify();
}
