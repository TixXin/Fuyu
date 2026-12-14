import { useCallback, useEffect, useState } from "react";
import { AppState, StyleSheet, Text, View } from "react-native";
import { biometricApproval } from "../../core/biometricAuth.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { toggleBiometricSetting, type BiometricAvailability } from "../approvals/biometricGate.ts";
import { SwitchRow } from "../notifications/SwitchRow.tsx";

export function BiometricApprovalCard() {
  const palette = useTheme();
  const t = useText();
  const { demo } = useConnection();
  const enabled = biometricApproval.useEnabled();
  const supported = biometricApproval.hasModule();
  const [availability, setAvailability] = useState<BiometricAvailability>(supported ? "ready" : "unsupported");
  const [busy, setBusy] = useState(false);

  const probe = useCallback(async () => {
    if (!supported) return;
    const status = await biometricApproval.checkAvailability();
    setAvailability(status);
  }, [supported]);

  useEffect(() => {
    if (!supported) return undefined;
    void probe();
    const subscription = AppState.addEventListener("change", (next) => {
      if (next === "active") void probe();
    });
    return () => subscription.remove();
  }, [supported, probe]);

  if (!supported) return null;

  const hint = demo
    ? t("biometricDemoHint")
    : availability === "no-hardware"
      ? t("biometricNoHardware")
      : availability === "not-enrolled"
        ? t("biometricNotEnrolled")
        : t("biometricHint");

  const disabled = busy || (!demo && !enabled && availability !== "ready");

  const onChange = (next: boolean) => {
    if (busy) return;
    setBusy(true);
    void toggleBiometricSetting({
      current: enabled,
      next,
      demo,
      availability,
      authenticate: (intent) =>
        biometricApproval.authenticate(
          intent === "enable" ? t("biometricPromptEnable") : t("biometricPromptDisable"),
          t("cancel"),
        ),
      save: (value) => biometricApproval.setEnabled(value),
      markVerified: () => biometricApproval.markVerified(),
      invalidate: () => biometricApproval.invalidate(),
    }).finally(() => setBusy(false));
  };

  return (
    <>
      <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>
        {t("biometricSection")}
      </Text>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <SwitchRow title={t("biometricTitle")} hint={hint} value={enabled} disabled={disabled} onChange={onChange} />
      </View>
    </>
  );
}

const styles = StyleSheet.create({
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: space.lg, paddingVertical: space.md },
});
