import { useEffect, useRef } from "react";
import { Animated, Easing, StyleSheet, View } from "react-native";
import { useTheme } from "../theme/useTheme.ts";
import { useReducedMotion } from "./useReducedMotion.ts";

export function SkeletonCards({ count = 4 }: { count?: number }) {
  const palette = useTheme();
  const reduced = useReducedMotion();
  const shimmer = useRef(new Animated.Value(0.55)).current;

  useEffect(() => {
    if (reduced) {
      shimmer.setValue(0.6);
      return undefined;
    }
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(shimmer, { toValue: 1, duration: 750, easing: Easing.inOut(Easing.quad), useNativeDriver: true }),
        Animated.timing(shimmer, { toValue: 0.45, duration: 750, easing: Easing.inOut(Easing.quad), useNativeDriver: true }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [reduced, shimmer]);

  return (
    <View style={styles.list} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      {Array.from({ length: count }, (_, index) => (
        <Animated.View
          key={index}
          style={[
            styles.card,
            { backgroundColor: palette.surface, borderColor: palette.border, opacity: shimmer },
          ]}
        >
          <View style={[styles.avatar, { backgroundColor: palette.fill }]} />
          <View style={styles.lines}>
            <View style={[styles.bar, { width: index % 2 === 0 ? "68%" : "54%", backgroundColor: palette.fill }]} />
            <View style={[styles.subBar, { width: index % 2 === 0 ? "44%" : "60%", backgroundColor: palette.group }]} />
          </View>
        </Animated.View>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  list: { gap: 10, paddingTop: 14 },
  card: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 14, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  avatar: { width: 32, height: 32, borderRadius: 12 },
  lines: { flex: 1, gap: 8 },
  bar: { height: 13, borderRadius: 6 },
  subBar: { height: 10, borderRadius: 5 },
});
