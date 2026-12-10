import { router } from "expo-router";
import { connection } from "../../core/connection.ts";
import type { LinkMode } from "../../core/selfHost.ts";
import { useConnection } from "../../core/useConnection.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { ChoiceCard } from "./ChoiceCard.tsx";

type Mode = LinkMode | "hosted";

const OPTIONS: { mode: Mode; title: TextKey; hint: TextKey }[] = [
  { mode: "auto", title: "modeAuto", hint: "modeAutoHint" },
  { mode: "direct", title: "modeDirect", hint: "modeDirectHint" },
  { mode: "selfHost", title: "modeSelfHost", hint: "modeSelfHostHint" },
  { mode: "hosted", title: "modeHosted", hint: "modeHostedHint" },
];

export function LinkModeCard() {
  const t = useText();
  const settings = useConnection().linkSettings;

  const choose = (mode: Mode) => {
    if (mode === "hosted") return;
    if (mode === "selfHost") {
      router.push("/self-host");
      return;
    }
    if (mode !== settings.mode) void connection.setLinkSettings({ ...settings, mode });
  };

  const choices = OPTIONS.map((option) => ({
    key: option.mode,
    title: t(option.title),
    hint: option.mode === "selfHost" && settings.relayUrl ? settings.relayUrl : t(option.hint),
    disabled: option.mode === "hosted",
    more: option.mode === "selfHost",
  }));
  return <ChoiceCard<Mode> choices={choices} value={settings.mode} onChoose={choose} />;
}
