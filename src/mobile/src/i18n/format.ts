export type Lang = "zh" | "en";
export type LangChoice = "system" | Lang;

export function pickLang(tags: readonly string[]): Lang {
  return tags.some((tag) => tag.toLowerCase().startsWith("zh")) ? "zh" : "en";
}

export function readLangChoice(value: unknown): LangChoice {
  return value === "zh" || value === "en" ? value : "system";
}

export function resolveLang(choice: LangChoice, tags: readonly string[]): Lang {
  return choice === "system" ? pickLang(tags) : choice;
}

export function fill(template: string, values: Record<string, string | number> = {}): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (key in values ? String(values[key]) : match));
}
