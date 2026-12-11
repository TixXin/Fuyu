import type { SettingsPluginMarketText } from "../../i18n/sections/settings/pluginMarket.ts";

export function sourceErrorText(error: unknown, text: SettingsPluginMarketText["sources"], fallback: (error: unknown) => string): string {
  const code = typeof error === "object" && error !== null && "code" in error ? String((error as { code: unknown }).code) : "";
  return code in text.errors ? text.errors[code as keyof typeof text.errors] : fallback(error);
}
