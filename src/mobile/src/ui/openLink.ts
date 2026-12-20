import { Alert, Linking, Platform } from "react-native";
import { inspectLink, type LinkCheck } from "../core/linkTarget.ts";
import { en } from "../i18n/en.ts";
import { fill, type Lang } from "../i18n/format.ts";
import { zh } from "../i18n/zh.ts";
import { confirmAction } from "./confirm.ts";

const BLOCKED = { scheme: "linkBlockedScheme", credentials: "linkBlockedCredentials", invalid: "linkBlockedInvalid" } as const;

export function linkPrompt(check: LinkCheck, lang: Lang): { title: string; body: string } {
  const table = lang === "zh" ? zh : en;
  if (check.kind === "blocked") return { title: table.linkBlockedTitle, body: table[BLOCKED[check.reason]] };
  if (check.kind === "mail") return { title: table.linkConfirmTitle, body: fill(table.linkConfirmMail, { address: check.address }) };
  const lead = fill(check.unicode ? table.linkConfirmIdn : table.linkConfirmBody, { host: check.host });
  return { title: table.linkConfirmTitle, body: `${lead}\n\n${fill(table.linkConfirmFull, { url: check.shown ?? check.url })}` };
}

export function openLink(raw: unknown, lang: Lang): void {
  const check = inspectLink(raw);
  const table = lang === "zh" ? zh : en;
  const prompt = linkPrompt(check, lang);
  if (check.kind === "blocked") {
    if (Platform.OS === "web") return;
    Alert.alert(prompt.title, prompt.body, [{ text: table.linkBlockedOk }]);
    return;
  }
  const target = check.kind === "mail" ? `mailto:${check.address}` : check.url;
  confirmAction(prompt.title, prompt.body, { ok: table.linkOpen, cancel: table.linkCancel }, () => void Linking.openURL(target));
}
