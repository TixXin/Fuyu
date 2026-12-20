import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import type { OriginalJob } from "./useOriginal.ts";

export function OriginalBar({
  job,
  palette,
  bottom,
  labelKey = "clipFetching",
  onCancel,
}: {
  job: OriginalJob;
  palette: Palette;
  bottom: number;
  labelKey?: "clipFetching" | "clipSendingImage";
  onCancel: () => void;
}) {
  const t = useText();
  const percent = job.total ? Math.min(100, Math.floor((job.done * 100) / job.total)) : 0;
  return (
    <View style={[styles.bar, { bottom: bottom + 96, backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.head}>
        <Icon name="image" size={16} color={palette.textMuted} />
        <Text numberOfLines={1} style={[styles.label, { color: palette.text }]}>
          {t(labelKey, { percent })}
        </Text>
        <Pressable accessibilityRole="button" accessibilityLabel={t("clipCancel")} onPress={onCancel} style={styles.cancelBtn}>
          <Icon name="close" size={18} color={palette.textMuted} />
        </Pressable>
      </View>
      <View style={[styles.track, { backgroundColor: palette.group }]}>
        <View style={[styles.fill, { width: `${percent}%`, backgroundColor: palette.ink }]} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { position: "absolute", left: 16, right: 16, padding: 12, gap: 8, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 8 },
  label: { flex: 1, fontSize: 14, fontWeight: "600" },
  cancelBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center", marginRight: -8 },
  track: { height: 4, borderRadius: 2, overflow: "hidden" },
  fill: { height: 4, borderRadius: 2 },
});
