import { router } from "expo-router";
import { connection } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { ChoiceCard } from "./ChoiceCard.tsx";
import { SHOW_HOSTED_RELAY_OPTION, visibleLinkModes, type LinkModeOption } from "./screenState.ts";

const META: Record<LinkModeOption, { title: TextKey; hint: TextKey }> = {
  auto: { title: "modeAuto", hint: "modeAutoHint" },
  direct: { title: "modeDirect", hint: "modeDirectHint" },
  selfHost: { title: "modeSelfHost", hint: "modeSelfHostHint" },
  hosted: { title: "modeHosted", hint: "modeHostedHint" },
};

export function LinkModeCard({ showHosted = SHOW_HOSTED_RELAY_OPTION }: { showHosted?: boolean } = {}) {
  const t = useText();
  const settings = useConnection().linkSettings;

  const choose = (mode: LinkModeOption) => {
    if (mode === "hosted") return;
    if (mode === "selfHost") {
      router.push("/self-host");
      return;
    }
    if (mode !== settings.mode) void connection.setLinkSettings({ ...settings, mode });
  };

  const choices = visibleLinkModes(showHosted).map((mode) => ({
    key: mode,
    title: t(META[mode].title),
    hint: mode === "selfHost" && settings.relayUrl ? settings.relayUrl : t(META[mode].hint),
    disabled: mode === "hosted",
    more: mode === "selfHost",
  }));
  return <ChoiceCard<LinkModeOption> choices={choices} value={settings.mode} onChoose={choose} />;
}
