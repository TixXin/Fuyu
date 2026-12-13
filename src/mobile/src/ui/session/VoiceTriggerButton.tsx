import { useMemo, useRef } from "react";
import { ActivityIndicator, PanResponder, Pressable, StyleSheet, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { voiceButtonLabelKind, type VoiceLabelKind, type VoiceState } from "./voiceMachine.ts";

const LABEL_KEYS: Record<VoiceLabelKind, TextKey> = {
  idle: "voiceLabelIdle",
  requesting: "voiceLabelRequesting",
  listeningHold: "voiceLabelListeningHold",
  listeningCancel: "voiceLabelListeningCancel",
  listeningTap: "voiceLabelListeningTap",
  processing: "voiceLabelProcessing",
};

type Props = {
  state: VoiceState;
  screenReader: boolean;
  disabled?: boolean;
  secondary?: boolean;
  onPressIn: () => void;
  onPressOut: () => void;
  onSlideMove: (dy: number) => void;
  onTapToggle: () => void;
};

export function VoiceTriggerButton({
  state,
  screenReader,
  disabled = false,
  secondary = false,
  onPressIn,
  onPressOut,
  onSlideMove,
  onTapToggle,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const callbacksRef = useRef({ disabled, onPressIn, onPressOut, onSlideMove, onTapToggle });
  callbacksRef.current = { disabled, onPressIn, onPressOut, onSlideMove, onTapToggle };

  const responder = useMemo(
    () =>
      PanResponder.create({
        onStartShouldSetPanResponder: () => !callbacksRef.current.disabled,
        onMoveShouldSetPanResponder: () => !callbacksRef.current.disabled,
        onPanResponderGrant: () => {
          callbacksRef.current.onPressIn();
        },
        onPanResponderMove: (_event, gesture) => {
          callbacksRef.current.onSlideMove(gesture.dy);
        },
        onPanResponderRelease: () => {
          callbacksRef.current.onPressOut();
        },
        onPanResponderTerminate: () => {
          callbacksRef.current.onPressOut();
        },
      }),
    [],
  );

  const labelKind = voiceButtonLabelKind(state);
  const label = secondary && labelKind === "idle" ? t("voiceContinueA11y") : t(LABEL_KEYS[labelKind]);
  const busy = state.phase === "requesting" || state.phase === "processing";
  const listening = state.phase === "listening";
  const cancelArmed = listening && state.cancelArmed;
  const icon: IconName = cancelArmed ? "close" : listening && state.mode === "tap" ? "stop" : "mic";
  const backgroundColor = cancelArmed ? palette.danger : listening ? palette.run : palette.fill;
  const iconColor = cancelArmed || listening ? palette.onInk : palette.text;

  const content = busy ? <ActivityIndicator size="small" color={palette.text} /> : <Icon name={icon} size={18} color={iconColor} />;

  if (screenReader) {
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityState={{ disabled: disabled || busy, busy, selected: listening }}
        disabled={disabled || busy}
        onPress={onTapToggle}
        style={({ pressed }) => [styles.button, { backgroundColor, opacity: disabled ? 0.35 : pressed ? 0.8 : 1 }]}
      >
        {content}
      </Pressable>
    );
  }

  return (
    <View
      {...responder.panHandlers}
      accessible
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: disabled || busy, busy, selected: listening }}
      accessibilityActions={[{ name: "activate" }]}
      onAccessibilityAction={(event) => {
        if (event.nativeEvent.actionName === "activate" && !disabled && !busy) onTapToggle();
      }}
      style={[styles.button, { backgroundColor, opacity: disabled ? 0.35 : 1 }]}
    >
      {content}
    </View>
  );
}

const styles = StyleSheet.create({
  button: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
});
