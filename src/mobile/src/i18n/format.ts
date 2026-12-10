export type Lang = "zh" | "en";

export function pickLang(tags: readonly string[]): Lang {
  return tags.some((tag) => tag.toLowerCase().startsWith("zh")) ? "zh" : "en";
}

export function fill(template: string, values: Record<string, string | number> = {}): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (key in values ? String(values[key]) : match));
}
