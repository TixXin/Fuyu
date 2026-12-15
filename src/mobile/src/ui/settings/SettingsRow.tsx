import type { ComponentRef, ReactNode, Ref } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon, type IconName } from "../Icon.tsx";

export function SettingsGroup({ title, children }: { title?: string; children: ReactNode }) {
  const palette = useTheme();
  return (
    <View style={styles.group}>
      {title ? (
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>
          {title}
        </Text>
      ) : null}
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        {children}
      </View>
    </View>
  );
}

export function SettingsDivider() {
  const palette = useTheme();
  return <View style={[styles.divider, { backgroundColor: palette.border }]} />;
}

export function SettingsIconBadge({ icon, tone }: { icon: IconName; tone?: "default" | "accent" | "danger" | "ok" }) {
  const palette = useTheme();
  const color =
    tone === "danger"
      ? palette.danger
      : tone === "ok"
        ? palette.success
        : tone === "accent"
          ? palette.run
          : palette.text;
  const bg =
    tone === "danger"
      ? palette.scheme === "dark"
        ? "rgba(242, 85, 76, 0.14)"
        : "rgba(214, 69, 69, 0.1)"
      : tone === "ok"
        ? palette.successSoft
        : tone === "accent"
          ? palette.scheme === "dark"
            ? "rgba(109, 182, 244, 0.15)"
            : "rgba(47, 134, 214, 0.12)"
          : palette.fill;
  return (
    <View style={[styles.badge, { backgroundColor: bg }]}>
      <Icon name={icon} size={17} color={color} />
    </View>
  );
}

type RowProps = {
  icon?: IconName;
  iconTone?: "default" | "accent" | "danger" | "ok";
  lead?: ReactNode;
  title: string;
  subtitle?: string | null;
  value?: string | null;
  role?: "button" | "link";
  danger?: boolean;
  disabled?: boolean;
  busy?: boolean;
  chevron?: boolean;
  triggerRef?: Ref<ComponentRef<typeof View>>;
  onPress: () => void;
};

export function SettingsRow({
  icon,
  iconTone = "default",
  lead,
  title,
  subtitle,
  value,
  role = "button",
  danger = false,
  disabled = false,
  busy = false,
  chevron = true,
  triggerRef,
  onPress,
}: RowProps) {
  const palette = useTheme();
  const a11y = [title, value, subtitle].filter(Boolean).join("，");
  return (
    <Pressable
      ref={triggerRef}
      accessibilityRole={role}
      accessibilityLabel={a11y}
      accessibilityState={{ disabled, busy }}
      disabled={disabled}
      onPress={() => {
        hapticTap();
        onPress();
      }}
      style={({ pressed }) => [styles.row, pressed ? { backgroundColor: palette.fill } : null, disabled ? styles.dim : null]}
    >
      {lead ?? (icon ? <SettingsIconBadge icon={icon} tone={danger ? "danger" : iconTone} /> : null)}
      <View style={styles.main}>
        <Text numberOfLines={2} style={[styles.title, { color: danger ? palette.danger : palette.text }]}>
          {title}
        </Text>
        {subtitle ? (
          <Text numberOfLines={2} style={[styles.subtitle, { color: palette.textMuted }]}>
            {subtitle}
          </Text>
        ) : null}
      </View>
      {value ? (
        <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.value, { color: palette.textMuted }]}>
          {value}
        </Text>
      ) : null}
      {chevron ? <Icon name="right" size={16} color={palette.subtle} /> : null}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  group: { gap: space.sm },
  section: { fontSize: 12, fontWeight: "700", letterSpacing: 0.4, marginLeft: space.xs },
  card: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  divider: { height: StyleSheet.hairlineWidth, marginLeft: 58 },
  badge: { width: 32, height: 32, borderRadius: 10, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  row: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 54, paddingHorizontal: 14, paddingVertical: 11 },
  dim: { opacity: 0.5 },
  main: { flex: 1, minWidth: 0, gap: 2 },
  title: { fontSize: font.body, fontWeight: "500" },
  subtitle: { fontSize: font.caption, lineHeight: 16 },
  value: { fontSize: 13.5, maxWidth: "42%", textAlign: "right", flexShrink: 1 },
});
