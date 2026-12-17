import { StyleSheet, View } from "react-native";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import type { PlanStatus } from "./planTypes.ts";

export function PlanRowMark({ status, palette }: { status: PlanStatus; palette: Palette }) {
  return (
    <View style={styles.box} importantForAccessibility="no" accessibilityElementsHidden>
      {status === "done" ? <Icon name="check" size={16} color={palette.textMuted} /> : null}
      {status === "active" ? <View style={[styles.dot, { backgroundColor: palette.run }]} /> : null}
      {status === "todo" ? <View style={[styles.ring, { borderColor: palette.textMuted }]} /> : null}
      {status === "failed" ? <Icon name="close" size={16} color={palette.danger} /> : null}
      {status === "skipped" ? <Icon name="minus" size={16} color={palette.textMuted} /> : null}
      {status === "blocked" ? <Icon name="pause" size={14} color={palette.wait} /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  box: { width: 18, height: 20, alignItems: "center", justifyContent: "center" },
  dot: { width: 9, height: 9, borderRadius: 5 },
  ring: { width: 10, height: 10, borderRadius: 5, borderWidth: 1.5 },
});
