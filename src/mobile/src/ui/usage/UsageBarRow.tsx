import { StyleSheet, Text, View } from "react-native";
import {
  formatResetClock,
  formatUsagePercent,
  shownUsagePercent,
  windowLabelKey,
  type QuotaWindowEntry,
  type UsageLevel,
  type UsageShowMode,
} from "../../core/agentUsage.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";

export function levelColor(level: UsageLevel, palette: Palette): string {
  if (level === "exhausted") return palette.danger;
  if (level === "warn") return palette.wait;
  return palette.run;
}

type Props = {
  entry: QuotaWindowEntry;
  palette: Palette;
  now: number;
  show?: UsageShowMode;
  compact?: boolean;
};

export function UsageBarRow({ entry, palette, now, show = "used", compact = false }: Props) {
  const t = useText();
  const lang = useLang();
  const namedKey = entry.name ? windowLabelKey(entry.name) : null;
  const label = namedKey
    ? t(namedKey)
    : entry.kind === "fiveHour"
      ? t("usageFiveHour")
      : entry.kind === "sevenDay"
        ? t("usageWeekly")
        : entry.name || t("usageTitle");
  const shown = shownUsagePercent(entry.used, show);
  const rawPct = formatUsagePercent(shown);
  const percentText = show === "remaining"
    ? t("usageRemainingPercent", { percent: rawPct })
    : t("usageUsedPercent", { percent: rawPct });
  const resetClock = formatResetClock(entry.resetsAt, now, lang);
  const resetText = resetClock ? t("usageResetsAt", { time: resetClock }) : null;
  const barColor = levelColor(entry.level, palette);
  const pctColor = entry.level === "normal" ? palette.text : barColor;
  const widthPct = `${Math.min(100, Math.max(0, shown))}%` as `${number}%`;

  return (
    <View style={compact ? styles.compactWrap : styles.wrap}>
      <View style={styles.topRow}>
        <Text style={[styles.label, { color: palette.textMuted }]}>{label}</Text>
        <View style={styles.rightMeta}>
          <Text numberOfLines={1} style={[styles.percent, { color: pctColor }]}>
            {percentText}
          </Text>
          {resetText ? (
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.reset, { color: palette.subtle }]}>
              {resetText}
            </Text>
          ) : null}
        </View>
      </View>
      <View style={[styles.track, { backgroundColor: palette.fill }]}>
        <View style={[styles.bar, { width: widthPct, backgroundColor: barColor }]} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 6 },
  compactWrap: { gap: 4 },
  topRow: { flexDirection: "row", alignItems: "baseline", justifyContent: "space-between", flexWrap: "wrap", columnGap: 8, rowGap: 2 },
  label: { fontSize: 13, fontWeight: "600", flexShrink: 1 },
  rightMeta: { flexDirection: "row", alignItems: "baseline", justifyContent: "flex-end", flexShrink: 0, columnGap: 6 },
  percent: { fontSize: 13, fontWeight: "700", fontVariant: ["tabular-nums"] },
  reset: { fontSize: 12, fontVariant: ["tabular-nums"] },
  track: { height: 6, borderRadius: 3, overflow: "hidden", width: "100%" },
  bar: { height: "100%", borderRadius: 3 },
});
