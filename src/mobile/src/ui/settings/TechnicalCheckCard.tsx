import { useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { runSelfCheck, runtimeFeatures, type SelfCheckResult } from "../../core/selfCheck.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

export function TechnicalCheckCard() {
  const palette = useTheme();
  const t = useText();
  const [expanded, setExpanded] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<SelfCheckResult | null>(null);
  const features = result?.features ?? runtimeFeatures();

  const run = async () => {
    setRunning(true);
    setResult(await runSelfCheck());
    setRunning(false);
  };

  const rows: [string, boolean][] = [
    [t("diagCheckCrypto"), features.subtle],
    [t("diagCheckUrl"), features.url],
    [t("diagCheckText"), features.textDecoder],
  ];

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded }}
        accessibilityLabel={`${t("diagAdvancedTitle")}, ${expanded ? t("diagCollapse") : t("diagExpand")}`}
        onPress={() => setExpanded((open) => !open)}
        style={styles.toggle}
      >
        <View style={styles.headText}>
          <Text style={[styles.title, { color: palette.text }]}>{t("diagAdvancedTitle")}</Text>
          <Text style={[styles.hint, { color: palette.textMuted }]}>{t("diagAdvancedHint")}</Text>
        </View>
        <Icon name={expanded ? "down" : "right"} size={18} color={palette.subtle} />
      </Pressable>
      {expanded ? (
        <View style={[styles.body, { borderTopColor: palette.border }]}>
          {rows.map(([name, ok]) => (
            <View key={name} style={styles.row}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{name}</Text>
              <Text style={[styles.status, { color: ok ? palette.success : palette.danger }]}>{ok ? t("featureYes") : t("featureNo")}</Text>
            </View>
          ))}
          {result ? (
            <Text testID="self-check-result" style={[styles.result, { color: result.ok ? palette.success : palette.danger }]}>
              {result.ok ? t("selfCheckPassed", { ms: result.ms }) : t("selfCheckFailed", { error: result.error ?? "" })}
            </Text>
          ) : null}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={running ? t("selfCheckRunning") : t("selfCheckRun")}
            disabled={running}
            onPress={run}
            style={[styles.button, { backgroundColor: palette.ink, opacity: running ? 0.5 : 1 }]}
          >
            <Text style={[styles.buttonText, { color: palette.onInk }]}>{running ? t("selfCheckRunning") : t("selfCheckRun")}</Text>
          </Pressable>
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  toggle: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, minHeight: 56, paddingHorizontal: space.lg, paddingVertical: space.md },
  headText: { flex: 1, minWidth: 0, gap: 2 },
  title: { fontSize: font.body, fontWeight: "600" },
  hint: { fontSize: font.caption, lineHeight: 17 },
  body: { borderTopWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.sm },
  row: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", gap: space.md },
  label: { fontSize: font.body, flexShrink: 1 },
  status: { fontSize: font.body, fontWeight: "600" },
  result: { fontSize: font.body, marginTop: space.xs },
  button: { marginTop: space.sm, minHeight: 44, borderRadius: 22, paddingVertical: 10, paddingHorizontal: space.lg, alignItems: "center", justifyContent: "center" },
  buttonText: { fontSize: font.body, fontWeight: "600" },
});
