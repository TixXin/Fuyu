import { useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import type { Tier } from "../../core/desktopView.ts";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import type { Palette } from "../../theme/tokens.ts";

const COPY: Record<Tier, [TextKey, TextKey]> = {
  control: ["dvTierControl", "dvTierControlBody"],
  view: ["dvTierView", "dvTierViewBody"],
  locked: ["dvTierLocked", "dvTierLockedBody"],
  stopped: ["dvTierStopped", "dvTierStoppedBody"],
  off: ["dvTierOff", "dvTierOffBody"],
};

function useSecondsLeft(until: number) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    setNow(Date.now());
    if (until <= Date.now()) return undefined;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [until]);
  return Math.max(0, Math.ceil((until - now) / 1000));
}

export function TierBanner({ tier, stoppedUntil, palette }: { tier: Tier; stoppedUntil: number; palette: Palette }) {
  const t = useText();
  const seconds = useSecondsLeft(stoppedUntil);
  const [badge, body] = COPY[tier];
  const strong = tier === "control" || tier === "stopped";
  const tone = strong ? palette.danger : palette.wait;
  return (
    <View accessibilityRole="summary" accessibilityLiveRegion={tier === "stopped" ? "polite" : "none"} style={[styles.wrap, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Text style={[styles.badge, { color: tone, borderColor: tone }]}>{t(badge)}</Text>
      <Text style={[styles.body, { color: palette.textMuted }]}>{t(body, { seconds })}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { flexDirection: "row", alignItems: "center", gap: 10, padding: 12, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  badge: { fontSize: 12, fontWeight: "800", paddingHorizontal: 8, paddingVertical: 2, borderRadius: 9, borderWidth: 1, overflow: "hidden" },
  body: { flex: 1, fontSize: 13, lineHeight: 18 },
});
