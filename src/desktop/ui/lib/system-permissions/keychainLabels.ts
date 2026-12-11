import type { Translations } from "../../i18n";
import { isBuiltinTranslationProvider } from "../ai-services/providers.ts";
import type { KeychainItem, KeychainKind, KeychainLabel } from "./api";

export function describeKeychainItem(t: Translations, kind: KeychainKind, detail: string | null): string {
  const items = t.settings.permissions.keychain.items;
  const shown = kind === "translationKey" && isBuiltinTranslationProvider(detail) ? t.translator.providers[detail] : detail ?? "";
  return (items[kind] ?? items.other)(shown);
}

export function wantedKeychainLabels(t: Translations, items: readonly KeychainItem[]): KeychainLabel[] {
  return items.map((item) => ({
    service: item.service,
    account: item.account,
    label: t.settings.permissions.keychain.label(describeKeychainItem(t, item.kind, item.detail)),
  }));
}

export function labelsToFix(items: readonly KeychainItem[], wanted: readonly KeychainLabel[]): KeychainLabel[] {
  return wanted.filter((label, index) => !items[index].needsApproval && items[index].label !== label.label);
}
