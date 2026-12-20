import { ActivityIndicator, Pressable, StyleSheet } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon, type IconName } from "../Icon.tsx";
import type { PrimaryAction } from "./primaryAction.ts";
import { stopButtonState } from "./sessionControl.ts";

const LOOK: Record<PrimaryAction, { icon: IconName; label: TextKey }> = {
  send: { icon: "send", label: "sessionSend" },
  queue: { icon: "send", label: "composerQueue" },
  stop: { icon: "stop", label: "composerStop" },
  voice: { icon: "mic", label: "composerVoice" },
  idle: { icon: "send", label: "sessionSend" },
};

type Props = { action: PrimaryAction; busy: boolean; online?: boolean; guarded?: boolean; lockedQueue?: boolean; onPress: (action: PrimaryAction) => void };

export function PrimaryButton({ action, busy, online = true, guarded = false, lockedQueue = false, onPress }: Props) {
  const palette = useTheme();
  const t = useText();
  const look = LOOK[action];
  const stop = action === "stop";
  const state = stopButtonState({ action, online, guarded, busy });
  const label = stop && !online
    ? t("composerStopOffline")
    : stop && guarded
      ? t("composerStopCooling")
      : lockedQueue && (action === "send" || action === "queue")
        ? t("composerQueueUnlock")
        : t(look.label);
  const backgroundColor = stop ? (state.muted ? palette.fill : palette.danger) : palette.ink;
  const iconColor = stop && state.muted ? palette.subtle : palette.onInk;
  const opacity = stop && state.muted ? 1 : stop && guarded ? 0.45 : state.disabled && !busy ? 0.35 : 1;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: state.disabled, busy }}
      disabled={state.disabled}
      onPress={() => onPress(action)}
      style={({ pressed }) => [styles.button, { backgroundColor, opacity }, pressed && !state.disabled ? styles.pressed : null]}
    >
      {busy ? <ActivityIndicator color={palette.onInk} /> : <Icon name={look.icon} size={18} color={iconColor} />}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  button: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  pressed: { transform: [{ scale: 0.92 }] },
});
