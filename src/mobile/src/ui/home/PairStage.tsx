import { useEffect, useRef, type ReactNode } from "react";
import { Animated, Easing, StyleSheet, Text, View } from "react-native";
import Svg, { Defs, Ellipse, RadialGradient, Stop } from "react-native-svg";
import type { Palette } from "../../theme/tokens.ts";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import type { JellyMood } from "../jelly/jellyShape.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

function useLoop(period: number, enabled: boolean, easing = Easing.linear) {
  const value = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    if (!enabled) {
      value.setValue(0);
      return undefined;
    }
    const loop = Animated.loop(Animated.timing(value, { toValue: 1, duration: period, easing, useNativeDriver: true }));
    loop.start();
    return () => loop.stop();
  }, [enabled, period, easing, value]);
  return value;
}

const HALF_INPUT = [0, 0.5, 0.5001, 1];

function shifted(from: number, to: number) {
  const mid = (from + to) / 2;
  return { inputRange: HALF_INPUT, outputRange: [mid, to, from, mid] };
}

function Wave({ t, color, half }: { t: Animated.Value; color: string; half: boolean }) {
  const scale = t.interpolate(half ? shifted(0.85, 2.35) : { inputRange: [0, 1], outputRange: [0.85, 2.35] });
  const opacity = t.interpolate(half ? shifted(0.55, 0) : { inputRange: [0, 1], outputRange: [0.55, 0] });
  return <Animated.View style={[styles.wave, { borderColor: color, opacity, transform: [{ scale }] }]} />;
}

function Sleepy({ palette, moving }: { palette: Palette; moving: boolean }) {
  const t = useLoop(3600, moving, Easing.inOut(Easing.sin));
  const letter = (size: number, from: number, offset: { right: number; top: number }) => {
    const opacity = moving ? t.interpolate({ inputRange: [0, from, Math.min(from + 0.3, 1), 1], outputRange: [0, 0, 0.8, 0], extrapolate: "clamp" }) : 0.65;
    return (
      <Animated.Text key={size} style={[styles.z, offset, { fontSize: size, color: palette.subtle, opacity }]}>
        z
      </Animated.Text>
    );
  };
  return (
    <View pointerEvents="none" style={styles.zWrap}>
      {letter(20, 0, { right: 0, top: 14 })}
      {letter(15, 0.33, { right: -12, top: 0 })}
      {letter(11, 0.66, { right: -22, top: -10 })}
    </View>
  );
}

function Glow({ id, color, width, height, style }: { id: string; color: string; width: number; height: number; style: object }) {
  return (
    <Svg width={width} height={height} style={[styles.glow, style]} pointerEvents="none">
      <Defs>
        <RadialGradient id={id} cx="50%" cy="50%" r="50%">
          <Stop offset={0} stopColor={color} stopOpacity={1} />
          <Stop offset={1} stopColor={color} stopOpacity={0} />
        </RadialGradient>
      </Defs>
      <Ellipse cx={width / 2} cy={height / 2} rx={width / 2} ry={height / 2} fill={`url(#${id})`} />
    </Svg>
  );
}

function Shadow({ palette }: { palette: Palette }) {
  return <Glow id="jelly-shadow" color={palette.scheme === "dark" ? "rgba(0,0,0,0.6)" : "rgba(20,20,20,0.14)"} width={84} height={12} style={styles.shadow} />;
}

export function SearchArt({ mood, palette, waves }: { mood: JellyMood; palette: Palette; waves: boolean }) {
  const reduced = useReducedMotion();
  const t = useLoop(3200, waves && !reduced, Easing.bezier(0.22, 0.61, 0.36, 1));
  const light = palette.scheme === "light";
  return (
    <View style={styles.rings}>
      {waves && !reduced ? (
        <>
          <Wave t={t} color={palette.run} half={false} />
          <Wave t={t} color={palette.run} half />
        </>
      ) : null}
      <View style={[styles.ring, styles.r1, { borderColor: palette.border }]} />
      <View style={[styles.ring, styles.r2, { borderColor: palette.border }]} />
      <View style={[styles.halo, { backgroundColor: mood === "waiting" ? "rgba(255,205,60,0.16)" : light ? "rgba(47,134,214,0.08)" : "rgba(109,182,244,0.1)" }]} />
      <View>
        {mood === "sleep" ? <Sleepy palette={palette} moving={!reduced} /> : null}
        <Jellyfish mood={mood} height={64} light={light} />
      </View>
    </View>
  );
}

export function DoneArt({ palette }: { palette: Palette }) {
  const reduced = useReducedMotion();
  const t = useLoop(2800, !reduced, Easing.out(Easing.quad));
  const scale = t.interpolate({ inputRange: [0, 1], outputRange: [0.8, 1.5] });
  const opacity = reduced ? 0.4 : t.interpolate({ inputRange: [0, 0.2, 1], outputRange: [0, 0.7, 0] });
  return (
    <View style={styles.rings}>
      <Glow id="done-bloom" color={palette.success} width={190} height={190} style={{ opacity: palette.scheme === "dark" ? 0.22 : 0.26 }} />
      <Animated.View style={[styles.doneRing, { borderColor: palette.success, opacity, transform: [{ scale }] }]} />
      <Jellyfish mood="done" height={64} light={palette.scheme === "light"} />
      <Shadow palette={palette} />
    </View>
  );
}

export function PairStage({ palette, children, footer }: { palette: Palette; children: ReactNode; footer?: ReactNode }) {
  const cross = (pos: object) => <Text style={[styles.cross, pos, { color: palette.subtle }]}>+</Text>;
  return (
    <View style={[styles.stage, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      {cross({ top: 12, left: 16 })}
      {cross({ top: 12, right: 16 })}
      {cross({ bottom: 12, left: 16 })}
      {cross({ bottom: 12, right: 16 })}
      <View style={[styles.center, footer ? styles.lifted : null]}>{children}</View>
      {footer ? <View style={styles.footer}>{footer}</View> : null}
    </View>
  );
}

export function StageCaption({ palette, text, dot }: { palette: Palette; text: string; dot: string }) {
  return (
    <View style={[styles.caption, { backgroundColor: palette.group, borderColor: palette.border }]}>
      <View style={[styles.dot, { backgroundColor: dot }]} />
      <Text maxFontSizeMultiplier={1.3} style={[styles.captionText, { color: palette.textMuted }]}>{text}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  stage: { flex: 1, minHeight: 220, marginHorizontal: 22, marginTop: 14, marginBottom: 10, borderRadius: 28, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden", alignItems: "center", justifyContent: "center" },
  center: { alignItems: "center", justifyContent: "center", gap: 6 },
  lifted: { marginBottom: 70 },
  footer: { position: "absolute", left: 12, right: 12, bottom: 12 },
  cross: { position: "absolute", fontSize: 11, fontWeight: "600", opacity: 0.55 },
  rings: { width: 220, height: 170, alignItems: "center", justifyContent: "center" },
  ring: { position: "absolute", borderRadius: 999, borderWidth: 1 },
  r1: { width: 108, height: 108 },
  r2: { width: 168, height: 168, borderStyle: "dashed" },
  wave: { position: "absolute", width: 100, height: 100, borderRadius: 50, borderWidth: 1.5 },
  halo: { position: "absolute", width: 82, height: 82, borderRadius: 41 },
  glow: { position: "absolute" },
  doneRing: { position: "absolute", width: 116, height: 116, borderRadius: 58, borderWidth: 1.5 },
  shadow: { bottom: 44 },
  zWrap: { position: "absolute", right: -4, top: -16, width: 30, height: 40 },
  z: { position: "absolute", fontWeight: "800" },
  caption: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 26, paddingVertical: 4, paddingHorizontal: 11, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  dot: { width: 6, height: 6, borderRadius: 3 },
  captionText: { fontSize: 11.5, fontWeight: "600" },
});
