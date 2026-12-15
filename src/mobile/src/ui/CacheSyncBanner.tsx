import { StyleSheet, Text, View } from "react-native";
import { formatSyncTime } from "../core/localCacheFormat.ts";
import { useText } from "../i18n/useText.ts";
import { font } from "../theme/tokens.ts";
import { useTheme } from "../theme/useTheme.ts";
import { Icon } from "./Icon.tsx";

export function CacheSyncBanner({ syncedAt, insetHorizontal = 0 }: { syncedAt: number | null; insetHorizontal?: number }) {
  const palette = useTheme();
  const t = useText();
  const time = formatSyncTime(syncedAt);
  if (!time) return null;
  const label = t("cacheLastSynced", { time });
  return (
    <View
      accessible
      accessibilityRole="text"
      accessibilityLabel={label}
      accessibilityLiveRegion="polite"
      style={[
        styles.bar,
        insetHorizontal ? { marginHorizontal: insetHorizontal } : null,
        { backgroundColor: palette.surface, borderColor: palette.border },
      ]}
    >
      <Icon name="timer" size={14} color={palette.textMuted} />
      <Text numberOfLines={2} style={[styles.text, { color: palette.textMuted }]}>
        {label}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: {
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    marginTop: 8,
    marginBottom: 4,
    paddingHorizontal: 12,
    paddingVertical: 7,
    borderRadius: 12,
    borderWidth: StyleSheet.hairlineWidth,
  },
  text: { flex: 1, fontSize: font.caption, lineHeight: 17, fontWeight: "600", fontVariant: ["tabular-nums"] },
});
