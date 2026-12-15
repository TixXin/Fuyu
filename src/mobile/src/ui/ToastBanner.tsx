import { useEffect, useRef } from "react";
import { Animated, Easing, StyleSheet, Text } from "react-native";
import { useTheme } from "../theme/useTheme.ts";
import { Icon, type IconName } from "./Icon.tsx";
import { useReducedMotion } from "./useReducedMotion.ts";

type Props = {
  message: string | null;
  icon?: IconName;
  bottom?: number;
};

export function ToastBanner({ message, icon = "check", bottom = 100 }: Props) {
  const palette = useTheme();
  const reduced = useReducedMotion();
  const progress = useRef(new Animated.Value(0)).current;

  useEffect(() => {
    if (!message) {
      progress.setValue(0);
      return undefined;
    }
    if (reduced) {
      progress.setValue(1);
      return undefined;
    }
    progress.setValue(0);
    Animated.timing(progress, {
      toValue: 1,
      duration: 180,
      easing: Easing.out(Easing.cubic),
      useNativeDriver: true,
    }).start();
    return undefined;
  }, [message, reduced, progress]);

  if (!message) return null;

  const translateY = progress.interpolate({ inputRange: [0, 1], outputRange: [10, 0] });
  const scale = progress.interpolate({ inputRange: [0, 1], outputRange: [0.95, 1] });

  return (
    <Animated.View
      pointerEvents="none"
      accessibilityLiveRegion="polite"
      style={[
        styles.toast,
        {
          bottom,
          backgroundColor: palette.ink,
          opacity: progress,
          transform: [{ translateY }, { scale }],
        },
      ]}
    >
      <Icon name={icon} size={15} color={palette.onInk} />
      <Text numberOfLines={2} style={[styles.text, { color: palette.onInk }]}>
        {message}
      </Text>
    </Animated.View>
  );
}

const styles = StyleSheet.create({
  toast: {
    position: "absolute",
    alignSelf: "center",
    maxWidth: "86%",
    flexDirection: "row",
    alignItems: "center",
    gap: 7,
    paddingHorizontal: 16,
    paddingVertical: 10,
    minHeight: 40,
    borderRadius: 20,
    shadowColor: "#000000",
    shadowOpacity: 0.18,
    shadowRadius: 12,
    shadowOffset: { width: 0, height: 4 },
    elevation: 5,
  },
  text: { fontSize: 13.5, fontWeight: "700" },
});
