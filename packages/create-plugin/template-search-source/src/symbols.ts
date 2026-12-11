import type { SearchSourceItem, SearchSourceSpec } from "@fuyu/plugin-base";

export const SOURCE_ID = "{{name}}";
export const LABEL = { "zh-CN": "{{displayNameZh}}", en: "{{displayNameEn}}" };

type Locale = "zh-CN" | "en";

interface SymbolEntry {
  id: string;
  char: string;
  name: Record<Locale, string>;
  keywords: string[];
}

export const SYMBOLS: readonly SymbolEntry[] = [
  { id: "arrow-right", char: "→", name: { "zh-CN": "右箭头", en: "Right arrow" }, keywords: ["arrow", "jiantou"] },
  { id: "check", char: "✓", name: { "zh-CN": "对勾", en: "Check mark" }, keywords: ["tick", "done", "duigou"] },
  { id: "degree", char: "°", name: { "zh-CN": "度", en: "Degree" }, keywords: ["temperature", "du"] },
  { id: "multiply", char: "×", name: { "zh-CN": "乘号", en: "Multiplication sign" }, keywords: ["times", "chenghao"] },
  { id: "em-dash", char: "—", name: { "zh-CN": "破折号", en: "Em dash" }, keywords: ["dash", "pozhehao"] },
  { id: "command", char: "⌘", name: { "zh-CN": "Command 键", en: "Command key" }, keywords: ["mac", "cmd"] },
];

export function symbolItems(locale: Locale): SearchSourceItem[] {
  return SYMBOLS.map((symbol) => ({
    id: symbol.id,
    title: `${symbol.char}  ${symbol.name[locale]}`,
    subtitle: locale === "en" ? "Enter copies it" : "回车复制",
    icon: `text:${symbol.char}`,
    keywords: [symbol.name["zh-CN"], symbol.name.en, ...symbol.keywords],
    copy: symbol.char,
  }));
}

export function symbolSource(): SearchSourceSpec {
  return {
    id: SOURCE_ID,
    label: LABEL,
    icon: "star",
    order: 50,
    items: ({ locale }) => symbolItems(locale),
  };
}
