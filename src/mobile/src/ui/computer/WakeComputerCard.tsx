import { useEffect, useRef, useState } from "react";
import { ActivityIndicator, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import type { NetworkType } from "../../core/client.ts";
import type { PairedDesktop } from "../../core/pairStore.ts";
import {
  createWakePoller,
  nativeWakeSupported,
  resolveWakeAvailability,
  sendWakeForDesktop,
  type WakeUiStatus,
} from "../../core/wakeOnLan.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

export function WakeComputerCard({
  paired,
  network,
  online,
  connecting,
  demo,
  onReconnect,
}: {
  paired: PairedDesktop | null | undefined;
  network: NetworkType;
  online: boolean;
  connecting: boolean;
  demo: boolean;
  onReconnect: () => void;
}) {
  const palette = useTheme();
  const t = useText();
  const [status, setStatus] = useState<WakeUiStatus>("idle");
  const pollerRef = useRef<ReturnType<typeof createWakePoller> | null>(null);
  const desktopId = paired?.desktop.id ?? "";

  const availability = resolveWakeAvailability({
    paired,
    network,
    online,
    connecting,
    nativeAvailable: nativeWakeSupported(),
    demo,
    platformOs: Platform.OS,
  });

  useEffect(() => {
    setStatus("idle");
    pollerRef.current?.stop();
    return () => {
      pollerRef.current?.stop();
    };
  }, [desktopId]);

  useEffect(() => {
    if (online) {
      pollerRef.current?.stop();
      setStatus("idle");
    }
  }, [online]);

  if (availability.mode === "hidden") return null;

  const triggerWake = async () => {
    if (status === "waking") return;
    setStatus("waking");
    const result = await sendWakeForDesktop(paired);
    if (!result.ok) {
      setStatus("failed");
      return;
    }
    pollerRef.current?.stop();
    pollerRef.current = createWakePoller({
      reconnect: onReconnect,
      onTimeout: () => setStatus("timeout"),
    });
    pollerRef.current.start();
  };

  if (availability.mode === "cellular") {
    return (
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <View style={styles.row}>
          <Icon name="cloud" size={18} color={palette.wait} />
          <View style={styles.copy}>
            <Text style={[styles.title, { color: palette.text }]}>{t("wakeCellularTitle")}</Text>
            <Text style={[styles.body, { color: palette.textMuted }]}>{t("wakeCellularBody")}</Text>
          </View>
        </View>
      </View>
    );
  }

  if (availability.mode === "needs-rebuild") {
    return (
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Text style={[styles.body, { color: palette.textMuted }]}>{t("wakeNeedsRebuild")}</Text>
      </View>
    );
  }

  const waking = status === "waking";
  const statusCopy =
    status === "waking"
      ? t("wakeSending")
      : status === "timeout"
        ? t("wakeTimeout")
        : status === "failed"
          ? t("wakeFailed")
          : t("wakeRequirementHint");

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.row}>
        <Icon name="zap" size={18} color={palette.accent} />
        <View style={styles.copy}>
          <Text style={[styles.title, { color: palette.text }]}>{t("wakeCardTitle")}</Text>
          <Text style={[styles.body, { color: status === "failed" ? palette.danger : palette.textMuted }]}>
            {statusCopy}
          </Text>
        </View>
      </View>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("wakeButtonA11y")}
        accessibilityState={{ busy: waking, disabled: waking }}
        disabled={waking}
        onPress={() => void triggerWake()}
        style={({ pressed }) => [
          styles.button,
          { backgroundColor: palette.ink, opacity: waking ? 0.65 : pressed ? 0.85 : 1 },
        ]}
      >
        {waking ? <ActivityIndicator size="small" color={palette.onInk} /> : null}
        <Text style={[styles.buttonText, { color: palette.onInk }]}>{t("wakeButton")}</Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  card: {
    borderRadius: radius.md,
    borderWidth: StyleSheet.hairlineWidth,
    padding: space.lg,
    gap: space.md,
  },
  row: { flexDirection: "row", alignItems: "flex-start", gap: space.md },
  copy: { flex: 1, minWidth: 0, gap: 4 },
  title: { fontSize: font.body, fontWeight: "700" },
  body: { fontSize: font.caption, lineHeight: 18 },
  button: {
    minHeight: 44,
    borderRadius: radius.pill,
    paddingHorizontal: space.xl,
    paddingVertical: 10,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    alignSelf: "flex-start",
  },
  buttonText: { fontSize: font.body, fontWeight: "600" },
});
