import { Alert } from "react-native";
import { connection } from "../core/connection.ts";
import type { TextKey } from "../i18n/zh.ts";

type Translate = (key: TextKey, values?: Record<string, string | number>) => string;

function confirmReplace(t: Translate, name: string): Promise<boolean> {
  return new Promise((resolve) => {
    Alert.alert(
      t("pairReplaceTitle", { name }),
      t("pairReplaceBody", { name }),
      [
        { text: t("cancel"), style: "cancel", onPress: () => resolve(false) },
        { text: t("pairReplaceConfirm"), style: "destructive", onPress: () => resolve(true) },
      ],
      { cancelable: true, onDismiss: () => resolve(false) },
    );
  });
}

export async function pairWithCode(code: string, t: Translate): Promise<boolean> {
  const replacing = connection.replacementFor(code);
  if (!replacing) return connection.pair(code);
  if (!(await confirmReplace(t, replacing.name || t("settingsComputer")))) return false;
  return connection.pair(code, { replace: replacing.id });
}
