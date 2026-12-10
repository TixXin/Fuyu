import { useEffect, useId, useRef } from "react";
import { Animated, Easing } from "react-native";
import Svg, { Circle, Defs, Ellipse, G, LinearGradient, Path, Stop } from "react-native-svg";
import { useReducedMotion } from "../useReducedMotion.ts";
import { JELLY_ASPECT, JELLY_BELL, JELLY_CHEEK, JELLY_INK, JELLY_LOBES, jellyFill, jellyOutline, sparkle, type JellyMood } from "./jellyShape.ts";

const PAD_TOP = 6;
const PAD_RIGHT = 8;
const JELLY_PADDED_BOX = `3 ${4 - PAD_TOP} ${58 + PAD_RIGHT} ${43 + PAD_TOP}`;

type Props = { mood: JellyMood; height: number; light: boolean; still?: boolean };

const BOB: Partial<Record<JellyMood, { lift: number; period: number }>> = {
  idle: { lift: 1.5, period: 4800 },
  sleep: { lift: 2, period: 4800 },
  running: { lift: 1.5, period: 1200 },
  waiting: { lift: 3, period: 2400 },
};

function Eyes() {
  return (
    <>
      <Ellipse cx={24} cy={25} rx={2.9} ry={4.1} fill={JELLY_INK} />
      <Ellipse cx={40} cy={25} rx={2.9} ry={4.1} fill={JELLY_INK} />
    </>
  );
}

const line = { fill: "none", stroke: JELLY_INK, strokeWidth: 2.8, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };

function Face({ mood }: { mood: JellyMood }) {
  if (mood === "sleep") return <Path {...line} d="M20.6 25.2a3.4 3.4 0 0 0 6.8 0M36.6 25.2a3.4 3.4 0 0 0 6.8 0" />;
  if (mood === "done") return <Path {...line} d="M20.6 26.4a3.4 3.4 0 0 1 6.8 0M36.6 26.4a3.4 3.4 0 0 1 6.8 0" />;
  if (mood === "stale") {
    return (
      <>
        <Circle cx={24} cy={26} r={2.3} fill={JELLY_INK} />
        <Circle cx={40} cy={26} r={2.3} fill={JELLY_INK} />
        <Path {...line} strokeWidth={2.2} d="M28.6 32.2h6.8" />
      </>
    );
  }
  if (mood === "running") {
    return (
      <>
        <G transform="translate(-2.2 .6)">
          <Eyes />
        </G>
        <Path {...line} strokeWidth={2.2} d="M27.4 31.8h4" />
      </>
    );
  }
  if (mood === "waiting") {
    return (
      <>
        <G transform="translate(0 -1)">
          <Eyes />
        </G>
        <Path fill={JELLY_INK} d="M28.2 30.4h7.6a3.8 3.8 0 0 1-7.6 0Z" />
        <Ellipse cx={32} cy={33.1} rx={2} ry={1.1} fill="#ff6b7a" />
      </>
    );
  }
  return (
    <>
      <Eyes />
      {mood === "failed" ? <Path {...line} d="M18.5 17.2l8 3.2M45.5 17.2l-8 3.2" /> : null}
    </>
  );
}

function Effect({ mood }: { mood: JellyMood }) {
  if (mood === "waiting") return <Path fill="none" stroke="#f5b800" strokeWidth={3.4} strokeLinecap="round" d="M55 6l1.4-5M59 9.5l4.2-3.4M61 15l5-1" />;
  if (mood === "done") {
    return (
      <>
        <Path fill="#ffd23f" d={sparkle(57, 4, 4.4)} />
        <Path fill="#ffd23f" d={sparkle(62.5, 12, 2.8)} />
      </>
    );
  }
  if (mood === "failed") {
    return <Path fill="none" stroke="#e5352b" strokeWidth={3} strokeLinecap="round" d="M55.5 3.5c1.6 0 2.5-.9 2.5-2.5M62.5 3.5c-1.6 0-2.5-.9-2.5-2.5M55.5 7.5c1.6 0 2.5.9 2.5 2.5M62.5 7.5c-1.6 0-2.5.9-2.5 2.5" />;
  }
  return null;
}

function Body({ mood, light, shade }: { mood: JellyMood; light: boolean; shade: string }) {
  const fill = jellyFill(mood, light);
  const outline = jellyOutline(mood, light);
  const parts = (paint: { fill?: string; stroke?: string; strokeWidth?: number }) => (
    <G {...paint}>
      {JELLY_LOBES.map((x) => (
        <Circle key={x} cx={x} cy={39} r={6.6} />
      ))}
      <Path d={JELLY_BELL} />
    </G>
  );
  return (
    <>
      {outline ? parts({ fill: "none", stroke: outline, strokeWidth: 2.4 }) : null}
      {parts({ fill })}
      {parts({ fill: `url(#${shade})` })}
      <Ellipse cx={19} cy={14} rx={7.5} ry={3.4} fill="#ffffff" opacity={0.6} transform="rotate(-26 19 14)" />
      <Ellipse cx={17.6} cy={31.5} rx={3.6} ry={2.2} fill={JELLY_CHEEK} opacity={0.72} />
      <Ellipse cx={46.4} cy={31.5} rx={3.6} ry={2.2} fill={JELLY_CHEEK} opacity={0.72} />
      <Face mood={mood} />
    </>
  );
}

export function VectorJellyfish({ mood, height, light, still = false }: Props) {
  const shade = `jelly-shade-${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const reduced = useReducedMotion();
  const lift = useRef(new Animated.Value(0)).current;
  const bob = BOB[mood];
  const moving = Boolean(bob) && !still && !reduced;

  useEffect(() => {
    if (!moving || !bob) {
      lift.setValue(0);
      return undefined;
    }
    const half = { duration: bob.period / 2, easing: Easing.inOut(Easing.sin), useNativeDriver: true };
    const loop = Animated.loop(Animated.sequence([Animated.timing(lift, { toValue: 1, ...half }), Animated.timing(lift, { toValue: 0, ...half })]));
    loop.start();
    return () => loop.stop();
  }, [moving, bob, lift]);

  const unit = height / 43;
  const shift = bob ? lift.interpolate({ inputRange: [0, 1], outputRange: [0, (-bob.lift * height) / 43] }) : 0;
  return (
    <Animated.View style={{ width: height * JELLY_ASPECT, height, transform: [{ translateY: shift }] }} accessible={false}>
      <Svg width={(58 + PAD_RIGHT) * unit} height={(43 + PAD_TOP) * unit} viewBox={JELLY_PADDED_BOX} style={{ position: "absolute", left: 0, top: -PAD_TOP * unit }}>
        <Defs>
          <LinearGradient id={shade} gradientUnits="userSpaceOnUse" x1={0} y1={6} x2={0} y2={48}>
            <Stop offset={0} stopColor="#ffffff" stopOpacity={0.5} />
            <Stop offset={0.5} stopColor="#ffffff" stopOpacity={0} />
            <Stop offset={1} stopColor="#000000" stopOpacity={0.14} />
          </LinearGradient>
        </Defs>
        <Body mood={mood} light={light} shade={shade} />
        <Effect mood={mood} />
      </Svg>
    </Animated.View>
  );
}
