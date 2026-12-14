import { Alert } from "react-native";
import { connection } from "../../core/connection.ts";
import type { TextKey } from "../../i18n/zh.ts";

type Translate = (key: TextKey, vars?: Record<string, string | number>) => string;

export function confirmUnpair(
  t: Translate,
  options: { id: string; title: string; online: boolean },
) {
  Alert.alert(options.title, options.online ? t("unpairConfirmOnline") : t("unpairConfirmOffline"), [
    { text: t("cancel"), style: "cancel" },
    {
      text: t("settingsForget"),
      style: "destructive",
      onPress: () => {
        void connection.forget(options.id).then((outcome) => {
          if (outcome === "unsupported") {
            Alert.alert(t("unpairOldTitle"), t("unpairOldBody"));
          } else if (outcome === "slow") {
            Alert.alert(t("unpairSlowTitle"), t("unpairSlowBody"));
          } else if (outcome === "queued") {
            Alert.alert(t("unpairQueuedTitle"), t("unpairQueuedBody"));
          }
        });
      },
    },
  ]);
}
