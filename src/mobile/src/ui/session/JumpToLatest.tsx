import { useEffect, useRef } from "react";
import { Animated, Easing, Pressable, StyleSheet, Text } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { PulseDot } from "../PulseDot.tsx";
import { useReducedMotion } from "../useReducedMotion.ts";

export function JumpToLatest({ fresh, onPress }: { fresh: boolean; onPress: () => void }) {
  const palette = useTheme();
  const t = useText();
  const reduced = useReducedMotion();
  const enter = useRef(new Animated.Value(reduced ? 1 : 0)).current;

  useEffect(() => {
    if (reduced) {
      enter.setValue(1);
      return undefined;
    }
    Animated.timing(enter, {
      toValue: 1,
      duration: 180,
      easing: Easing.out(Easing.cubic),
      useNativeDriver: true,
    }).start();
    return undefined;
  }, [reduced, enter]);

  const translateY = enter.interpolate({ inputRange: [0, 1], outputRange: [10, 0] });
  const scale = enter.interpolate({ inputRange: [0, 1], outputRange: [0.9, 1] });

  return (
    <Animated.View style={[styles.wrap, { opacity: enter, transform: [{ translateY }, { scale }] }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={fresh ? t("sessionNewMessages") : t("sessionJumpLatest")}
        onPress={() => {
          hapticTap();
          onPress();
        }}
        style={({ pressed }) => [
          styles.button,
          fresh ? styles.pill : styles.circle,
          {
            backgroundColor: fresh ? palette.ink : palette.surface,
            borderColor: fresh ? palette.ink : palette.border,
            opacity: pressed ? 0.84 : 1,
          },
        ]}
      >
        {fresh ? (
          <>
            <PulseDot color={palette.run} size={7} active />
            <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.label, { color: palette.onInk }]}>
              {t("sessionNewMessages")}
            </Text>
          </>
        ) : null}
        <Icon name="down" size={18} color={fresh ? palette.onInk : palette.text} />
      </Pressable>
    </Animated.View>
  );
}

const styles = StyleSheet.create({
  wrap: { position: "absolute", right: 16, bottom: 12 },
  button: {
    minHeight: 44,
    borderRadius: 22,
    borderWidth: StyleSheet.hairlineWidth,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 6,
    shadowColor: "#000000",
    shadowOpacity: 0.16,
    shadowRadius: 10,
    shadowOffset: { width: 0, height: 3 },
    elevation: 4,
  },
  circle: { width: 44, height: 44 },
  pill: { paddingHorizontal: 14 },
  label: { fontSize: 13, fontWeight: "700" },
});
