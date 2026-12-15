import { Pressable, StyleSheet, Text, View } from "react-native";
import { formatResetClock, type SessionQuotaStop } from "../../core/agentUsage.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

type Props = {
  agent: string;
  stop: SessionQuotaStop;
  onViewDetail?: () => void;
};

export function SessionQuotaBanner({ agent, stop, onViewDetail }: Props) {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const resetClock = formatResetClock(stop.resetsAt, Date.now(), lang);
  const title = resetClock ? t("usageStoppedTitleReset", { time: resetClock }) : t("usageStoppedTitleUnknown");

  return (
    <View
      accessibilityRole="alert"
      style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.danger }]}
    >
      <View style={styles.top}>
        <View style={[styles.iconWrap, { backgroundColor: palette.fill }]}>
          <Icon name="zap" size={16} color={palette.danger} />
        </View>
        <View style={styles.copy}>
          <Text style={[styles.title, { color: palette.danger }]}>{title}</Text>
          <Text style={[styles.body, { color: palette.textMuted }]}>{t("usageStoppedBody", { agent })}</Text>
        </View>
      </View>
      {onViewDetail ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("usageViewDetail")}
          onPress={() => {
            hapticTap();
            onViewDetail();
          }}
          style={({ pressed }) => [styles.action, { backgroundColor: palette.fill }, pressed && styles.pressed]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.actionText, { color: palette.text }]}>
            {t("usageViewDetail")}
          </Text>
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { marginHorizontal: 12, marginTop: 8, borderRadius: 16, borderWidth: 1, padding: 12, gap: 10 },
  top: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  iconWrap: { width: 30, height: 30, borderRadius: 15, alignItems: "center", justifyContent: "center", marginTop: 1 },
  copy: { flex: 1, minWidth: 0, gap: 3 },
  title: { fontSize: 14.5, fontWeight: "700", lineHeight: 20 },
  body: { fontSize: 13, lineHeight: 18 },
  action: { alignSelf: "flex-start", minHeight: 44, minWidth: 88, borderRadius: 12, paddingHorizontal: 14, alignItems: "center", justifyContent: "center" },
  actionText: { fontSize: 13.5, fontWeight: "600" },
  pressed: { opacity: 0.72 },
});
