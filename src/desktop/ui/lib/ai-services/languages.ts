export const TRANSLATION_LANGUAGES = [
  "zh",
  "zht",
  "en",
  "ja",
  "ko",
  "fr",
  "de",
  "es",
  "ru",
  "pt",
  "it",
  "vi",
  "th",
  "ar",
] as const;

export type TranslationLanguage = (typeof TRANSLATION_LANGUAGES)[number];
export type SourceLanguage = "auto" | TranslationLanguage;
export type TargetLanguage = "auto" | TranslationLanguage;
export type Direction = "auto" | `${SourceLanguage}-${TranslationLanguage}`;

const LANGUAGE_SET: ReadonlySet<string> = new Set(TRANSLATION_LANGUAGES);

export function isTranslationLanguage(value: unknown): value is TranslationLanguage {
  return typeof value === "string" && LANGUAGE_SET.has(value);
}

export function isValidDirection(value: unknown): value is Direction {
  if (value === "auto") return true;
  if (typeof value !== "string") return false;
  const parts = value.split("-");
  if (parts.length !== 2) return false;
  const [source, target] = parts;
  return (source === "auto" || isTranslationLanguage(source)) && isTranslationLanguage(target);
}

export function normalizeDirection(value: unknown): Direction {
  return isValidDirection(value) ? value : "auto";
}

export function parseDirection(direction: Direction): { source: SourceLanguage; target: TargetLanguage } {
  if (direction === "auto") return { source: "auto", target: "auto" };
  const [source, target] = direction.split("-");
  if ((source === "auto" || isTranslationLanguage(source)) && isTranslationLanguage(target)) {
    return { source, target };
  }
  return { source: "auto", target: "auto" };
}

function fallbackTargetFor(source: TranslationLanguage): TranslationLanguage {
  return source === "zh" || source === "zht" ? "en" : "zh";
}

export function formatDirection(source: SourceLanguage, target: TargetLanguage): Direction {
  if (source === "auto" && target === "auto") return "auto";
  if (target === "auto") return `${source}-${fallbackTargetFor(source as TranslationLanguage)}`;
  return `${source}-${target}`;
}

export function changeSourceLanguage(current: Direction, nextSource: SourceLanguage): Direction {
  const { source, target } = parseDirection(current);
  if (nextSource === "auto") return formatDirection("auto", target);
  if (target === "auto" || target === nextSource) {
    const nextTarget = source !== "auto" && source !== nextSource ? source : fallbackTargetFor(nextSource);
    return formatDirection(nextSource, nextTarget);
  }
  return formatDirection(nextSource, target);
}

export function changeTargetLanguage(current: Direction, nextTarget: TargetLanguage): Direction {
  const { source, target } = parseDirection(current);
  if (nextTarget === "auto") return "auto";
  if (source === nextTarget) {
    const nextSource: SourceLanguage = target !== "auto" && target !== nextTarget ? target : "auto";
    return formatDirection(nextSource, nextTarget);
  }
  return formatDirection(source, nextTarget);
}

export function swapDirection(direction: Direction): Direction | null {
  const { source, target } = parseDirection(direction);
  if (source === "auto" || target === "auto" || source === target) return null;
  return formatDirection(target, source);
}
