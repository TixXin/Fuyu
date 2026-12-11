import { ActivityIndicator, Pressable, StyleSheet } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon, type IconName } from "../Icon.tsx";
import type { PrimaryAction } from "./primaryAction.ts";

const LOOK: Record<PrimaryAction, { icon: IconName; label: TextKey }> = {
  send: { icon: "send", label: "sessionSend" },
  queue: { icon: "send", label: "composerQueue" },
  stop: { icon: "stop", label: "composerStop" },
  voice: { icon: "mic", label: "composerVoice" },
  idle: { icon: "send", label: "sessionSend" },
};

type Props = { action: PrimaryAction; busy: boolean; onPress: (action: PrimaryAction) => void };

export function PrimaryButton({ action, busy, onPress }: Props) {
  const palette = useTheme();
  const t = useText();
  const look = LOOK[action];
  const stop = action === "stop";
  const enabled = action !== "idle" && !busy;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t(look.label)}
      disabled={!enabled}
      onPress={() => onPress(action)}
      style={[styles.button, { backgroundColor: stop ? palette.danger : palette.ink, opacity: enabled || busy ? 1 : 0.35 }]}
    >
      {busy ? <ActivityIndicator color={palette.onInk} /> : <Icon name={look.icon} size={18} color={stop ? "#ffffff" : palette.onInk} />}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
});
