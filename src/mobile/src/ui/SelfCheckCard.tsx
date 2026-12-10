import { useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { runSelfCheck, runtimeFeatures, type SelfCheckResult } from "../core/selfCheck.ts";
import { useText } from "../i18n/useText.ts";
import { font, radius, space } from "../theme/tokens.ts";
import { useTheme } from "../theme/useTheme.ts";

export function SelfCheckCard() {
  const palette = useTheme();
  const t = useText();
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<SelfCheckResult | null>(null);
  const features = result?.features ?? runtimeFeatures();
  const run = async () => {
    setRunning(true);
    setResult(await runSelfCheck());
    setRunning(false);
  };
  const rows: [string, boolean][] = [
    [t("featureSubtle"), features.subtle],
    [t("featureUrl"), features.url],
    [t("featureTextDecoder"), features.textDecoder],
  ];
  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Text style={[styles.title, { color: palette.text }]}>{t("selfCheckTitle")}</Text>
      {rows.map(([name, ok]) => (
        <View key={name} style={styles.row}>
          <Text style={{ color: palette.textMuted, fontSize: font.body }}>{name}</Text>
          <Text style={{ color: ok ? palette.success : palette.danger, fontSize: font.body }}>{ok ? t("featureYes") : t("featureNo")}</Text>
        </View>
      ))}
      {result ? (
        <Text testID="self-check-result" style={{ color: result.ok ? palette.success : palette.danger, fontSize: font.body }}>
          {result.ok ? t("selfCheckPassed", { ms: result.ms }) : t("selfCheckFailed", { error: result.error ?? "" })}
        </Text>
      ) : null}
      <Pressable
        accessibilityRole="button"
        disabled={running}
        onPress={run}
        style={[styles.button, { backgroundColor: palette.accent, opacity: running ? 0.6 : 1 }]}
      >
        <Text style={[styles.buttonText, { color: palette.onAccent }]}>{running ? t("selfCheckRunning") : t("selfCheckRun")}</Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.sm },
  title: { fontSize: font.title, fontWeight: "600" },
  row: { flexDirection: "row", justifyContent: "space-between" },
  button: { marginTop: space.sm, borderRadius: radius.sm, paddingVertical: space.md, alignItems: "center" },
  buttonText: { fontSize: font.body, fontWeight: "600" },
});
