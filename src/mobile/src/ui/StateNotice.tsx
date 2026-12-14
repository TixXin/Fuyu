import { useEffect, useState } from "react";
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import type { Palette } from "../theme/tokens.ts";
import { useTheme } from "../theme/useTheme.ts";
import { Icon, type IconName } from "./Icon.tsx";

export const LOADING_TIMEOUT_MS = 8_000;

export type StateKind = "loading" | "empty" | "error" | "offline" | "no-permission" | "outdated";

export type StateAction = {
  label: string;
  onPress: () => void;
  tone?: "primary" | "secondary";
  busy?: boolean;
};

export type StateNoticeProps = {
  kind: StateKind;
  title: string;
  body?: string;
  icon?: IconName;
  action?: StateAction;
  secondaryAction?: StateAction;
  compact?: boolean;
};

const DEFAULT_ICON: Record<Exclude<StateKind, "loading">, IconName> = {
  empty: "chat",
  error: "refresh",
  offline: "cloud",
  "no-permission": "lock",
  outdated: "laptop",
};

function toneColor(kind: StateKind, palette: Palette): string {
  if (kind === "error") return palette.danger;
  if (kind === "offline" || kind === "no-permission" || kind === "outdated") return palette.wait;
  return palette.textMuted;
}

export function useLoadingTimeout(active: boolean, resetKey?: string | number): boolean {
  const [timedOut, setTimedOut] = useState(false);
  useEffect(() => {
    setTimedOut(false);
    if (!active) return undefined;
    const timer = setTimeout(() => setTimedOut(true), LOADING_TIMEOUT_MS);
    return () => clearTimeout(timer);
  }, [active, resetKey]);
  return active && timedOut;
}

function ActionButton({ action, palette, defaultTone }: { action: StateAction; palette: Palette; defaultTone: "primary" | "secondary" }) {
  const tone = action.tone ?? defaultTone;
  const primary = tone === "primary";
  const busy = Boolean(action.busy);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={action.label}
      accessibilityState={{ busy, disabled: busy }}
      disabled={busy}
      onPress={action.onPress}
      style={({ pressed }) => [
        styles.button,
        {
          backgroundColor: primary ? palette.ink : palette.fill,
          opacity: busy ? 0.6 : pressed ? 0.82 : 1,
        },
      ]}
    >
      {busy ? <ActivityIndicator size="small" color={primary ? palette.onInk : palette.text} /> : null}
      <Text style={[styles.buttonText, { color: primary ? palette.onInk : palette.text }]}>{action.label}</Text>
    </Pressable>
  );
}

export function StateNotice({ kind, title, body, icon, action, secondaryAction, compact = false }: StateNoticeProps) {
  const palette = useTheme();
  const color = toneColor(kind, palette);
  const badge = (
    <View style={[styles.badge, { backgroundColor: palette.fill }]}>
      {kind === "loading" ? <ActivityIndicator size="small" color={palette.textMuted} /> : <Icon name={icon ?? DEFAULT_ICON[kind]} size={20} color={color} />}
    </View>
  );
  const buttons =
    action || secondaryAction ? (
      <View style={[styles.actions, compact && styles.actionsStart]}>
        {action ? <ActionButton action={action} palette={palette} defaultTone="primary" /> : null}
        {secondaryAction ? <ActionButton action={secondaryAction} palette={palette} defaultTone="secondary" /> : null}
      </View>
    ) : null;

  if (compact) {
    return (
      <View style={[styles.compactCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <View style={styles.compactRow}>
          {badge}
          <View style={styles.compactCopy}>
            <Text style={[styles.title, styles.left, { color: palette.text }]}>{title}</Text>
            {body ? <Text style={[styles.body, styles.left, { color: palette.textMuted }]}>{body}</Text> : null}
          </View>
        </View>
        {buttons}
      </View>
    );
  }

  return (
    <View style={styles.wrap}>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        {badge}
        <Text style={[styles.title, { color: palette.text }]}>{title}</Text>
        {body ? <Text style={[styles.body, { color: palette.textMuted }]}>{body}</Text> : null}
        {buttons}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { flexGrow: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 20, paddingVertical: 24 },
  card: { width: "100%", maxWidth: 400, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 20, paddingVertical: 22, alignItems: "center", gap: 10 },
  compactCard: { width: "100%", borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, padding: 14, gap: 12 },
  compactRow: { flexDirection: "row", alignItems: "flex-start", gap: 12 },
  compactCopy: { flex: 1, minWidth: 0, gap: 4 },
  badge: { width: 42, height: 42, borderRadius: 21, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  title: { fontSize: 16, lineHeight: 22, fontWeight: "700", textAlign: "center" },
  body: { fontSize: 14, lineHeight: 20, textAlign: "center" },
  left: { textAlign: "left" },
  actions: { flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 10, marginTop: 4 },
  actionsStart: { justifyContent: "flex-start", marginTop: 0 },
  button: { minHeight: 44, paddingHorizontal: 18, paddingVertical: 10, borderRadius: 22, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8 },
  buttonText: { fontSize: 14.5, lineHeight: 20, fontWeight: "600", textAlign: "center" },
});
