import { Pressable, StyleSheet } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { radius } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

export function SessionMuteButton({ muted, onToggle }: { muted: boolean; onToggle: () => void }) {
  const palette = useTheme();
  const t = useText();
  const label = muted ? t("sessionUnmute") : t("sessionMute");
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ selected: muted }}
      onPress={() => {
        hapticTap();
        onToggle();
      }}
      style={({ pressed }) => [
        styles.button,
        muted ? { backgroundColor: palette.fill, borderColor: palette.border, borderWidth: StyleSheet.hairlineWidth } : null,
        pressed && styles.pressed,
      ]}
    >
      <Icon name={muted ? "bellOff" : "bell"} size={19} color={muted ? palette.text : palette.textMuted} />
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: {
    minWidth: 44,
    minHeight: 44,
    borderRadius: radius.pill,
    alignItems: "center",
    justifyContent: "center",
  },
  pressed: { opacity: 0.65 },
});
