import { useCallback, useEffect, useState } from "react";
import { Alert, AppState, StyleSheet, Text, View } from "react-native";
import { biometricApproval } from "../../core/biometricAuth.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { toggleBiometricSetting, type BiometricAvailability } from "../approvals/biometricGate.ts";
import { SwitchRow } from "../notifications/SwitchRow.tsx";
import { SettingsDivider, SettingsIconBadge } from "./SettingsRow.tsx";

export function BiometricApprovalCard({ embedded = false }: { embedded?: boolean } = {}) {
  const palette = useTheme();
  const t = useText();
  const { demo } = useConnection();
  const setting = biometricApproval.useSetting();
  const displayed = demo ? setting.demoEnabled : setting.enabled;
  const supported = biometricApproval.hasModule();
  const [availability, setAvailability] = useState<BiometricAvailability>(supported ? "ready" : "unsupported");
  const [busy, setBusy] = useState(false);

  const probe = useCallback(async () => {
    if (!supported) return;
    if (!demo) biometricApproval.refresh();
    const status = await biometricApproval.checkAvailability();
    setAvailability(status);
  }, [supported, demo]);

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
    : setting.readError
      ? t("biometricReadError")
      : availability === "no-hardware"
        ? t("biometricNoHardware")
        : availability === "not-enrolled"
          ? t("biometricNotEnrolled")
          : t("biometricHint");

  const disabled = busy || (!demo && !setting.enabled && availability !== "ready");

  const onChange = (next: boolean) => {
    if (busy) return;
    setBusy(true);
    void toggleBiometricSetting({
      current: displayed,
      next,
      demo,
      availability,
      authenticate: (intent) =>
        biometricApproval.authenticate(
          intent === "enable" ? t("biometricPromptEnable") : t("biometricPromptDisable"),
          t("cancel"),
        ),
      save: (value) => (demo ? Promise.resolve() : biometricApproval.setEnabled(value)),
      markVerified: () => {
        if (!demo) biometricApproval.markVerified();
      },
      invalidate: () => {
        if (!demo) biometricApproval.invalidate();
      },
    })
      .then((outcome) => {
        if (demo && outcome.changed) {
          biometricApproval.setDemoEnabled(outcome.value);
        } else if (!demo && !outcome.changed && outcome.reason === "save-failed") {
          Alert.alert(t("biometricTitle"), t("biometricSaveFailed"));
        }
      })
      .finally(() => setBusy(false));
  };

  if (embedded) {
    return (
      <>
        <View style={styles.embedded}>
          <SettingsIconBadge icon="lock" />
          <View style={styles.embeddedBody}>
            <SwitchRow title={t("biometricTitle")} hint={hint} value={displayed} disabled={disabled} onChange={onChange} />
          </View>
        </View>
        <SettingsDivider />
      </>
    );
  }

  return (
    <>
      <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>
        {t("biometricSection")}
      </Text>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <SwitchRow title={t("biometricTitle")} hint={hint} value={displayed} disabled={disabled} onChange={onChange} />
      </View>
    </>
  );
}

const styles = StyleSheet.create({
  section: { fontSize: font.caption, fontWeight: "600", textTransform: "uppercase" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: space.lg, paddingVertical: space.md },
  embedded: { flexDirection: "row", alignItems: "center", gap: space.md, paddingHorizontal: 14, paddingVertical: 11 },
  embeddedBody: { flex: 1, minWidth: 0 },
});
