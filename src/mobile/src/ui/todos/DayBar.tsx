import { Pressable, StyleSheet, Text, View } from "react-native";
import { monthDay, shiftDate } from "../../core/todoDays.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

type Props = { today: string; offset: number; onChange: (offset: number) => void };

export function useDayLabel() {
  const t = useText();
  return (today: string, offset: number) => {
    if (offset === 0) return t("todosToday");
    if (offset === -1) return t("todosYesterday");
    if (offset === 1) return t("todosTomorrow");
    const parts = monthDay(shiftDate(today, offset));
    return parts ? t("todosDate", parts) : shiftDate(today, offset);
  };
}

export function DayBar({ today, offset, onChange }: Props) {
  const palette = useTheme();
  const t = useText();
  const label = useDayLabel();
  const parts = monthDay(shiftDate(today, offset));
  const sub = offset >= -1 && offset <= 1 && parts ? t("todosDate", parts) : null;
  return (
    <View style={styles.bar}>
      <Pressable accessibilityRole="button" accessibilityLabel={t("todosPrevDay")} onPress={() => onChange(offset - 1)} style={[styles.arrow, { backgroundColor: palette.fill }]}>
        <Icon name="left" size={18} color={palette.text} />
      </Pressable>
      <Pressable accessibilityRole="button" accessibilityLabel={sub ? `${label(today, offset)} ${sub}` : label(today, offset)} accessibilityHint={offset === 0 ? undefined : t("todosBackToToday")} disabled={offset === 0} onPress={() => onChange(0)} style={styles.center}>
        <Text style={[styles.label, { color: palette.text }]}>{label(today, offset)}</Text>
        {sub ? <Text style={[styles.sub, { color: palette.textMuted }]}>{sub}</Text> : null}
      </Pressable>
      <Pressable accessibilityRole="button" accessibilityLabel={t("todosNextDay")} onPress={() => onChange(offset + 1)} style={[styles.arrow, { backgroundColor: palette.fill }]}>
        <Icon name="right" size={18} color={palette.text} />
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { flexDirection: "row", alignItems: "center", gap: 10, marginHorizontal: 16, marginTop: 2, marginBottom: 6 },
  arrow: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  center: { flex: 1, minHeight: 44, alignItems: "center", flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 6 },
  label: { fontSize: 15, fontWeight: "700" },
  sub: { fontSize: 13 },
});
