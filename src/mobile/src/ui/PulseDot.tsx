import { useEffect, useRef } from "react";
import { Animated, Easing, StyleSheet, View } from "react-native";
import { useReducedMotion } from "./useReducedMotion.ts";

type Props = {
  color: string;
  size?: number;
  active?: boolean;
};

export function PulseDot({ color, size = 7, active = true }: Props) {
  const reduced = useReducedMotion();
  const pulse = useRef(new Animated.Value(0)).current;
  const animate = active && !reduced;

  useEffect(() => {
    if (!animate) {
      pulse.setValue(0);
      return undefined;
    }
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(pulse, { toValue: 1, duration: 1100, easing: Easing.out(Easing.quad), useNativeDriver: true }),
        Animated.timing(pulse, { toValue: 0, duration: 0, useNativeDriver: true }),
        Animated.delay(450),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [animate, pulse]);

  const haloSize = size * 2.2;
  const scale = pulse.interpolate({ inputRange: [0, 1], outputRange: [0.5, 1.35] });
  const opacity = pulse.interpolate({ inputRange: [0, 0.25, 1], outputRange: [0.45, 0.35, 0] });

  return (
    <View style={[styles.wrap, { width: size, height: size }]} accessible={false}>
      {animate ? (
        <Animated.View
          pointerEvents="none"
          style={[
            styles.halo,
            {
              width: haloSize,
              height: haloSize,
              borderRadius: haloSize / 2,
              backgroundColor: color,
              opacity,
              transform: [{ scale }],
            },
          ]}
        />
      ) : null}
      <View style={{ width: size, height: size, borderRadius: size / 2, backgroundColor: color }} />
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { alignItems: "center", justifyContent: "center", flexShrink: 0 },
  halo: { position: "absolute" },
});
