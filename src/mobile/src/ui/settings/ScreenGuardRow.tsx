import { StyleSheet, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { space } from "../../theme/tokens.ts";
import { SwitchRow } from "../notifications/SwitchRow.tsx";
import { screenGuardAvailable, screenGuardChoice } from "../useScreenGuard.ts";
import { SettingsDivider, SettingsIconBadge } from "./SettingsRow.tsx";

export function ScreenGuardRow() {
  const t = useText();
  const on = screenGuardChoice.useValue() === "on";
  if (!screenGuardAvailable) return null;
  return (
    <>
      <View style={styles.row}>
        <SettingsIconBadge icon="shield" />
        <View style={styles.body}>
          <SwitchRow title={t("screenGuardTitle")} hint={t("screenGuardHint")} value={on} onChange={(next) => void screenGuardChoice.set(next ? "on" : "off")} />
        </View>
      </View>
      <SettingsDivider />
    </>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: space.md, paddingHorizontal: 14, paddingVertical: 11 },
  body: { flex: 1, minWidth: 0 },
});
