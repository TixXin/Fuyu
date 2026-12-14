import { StyleSheet, Text, View } from "react-native";
import Svg, { Rect } from "react-native-svg";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_MOCK } from "../fontScale.ts";
import { Jellyfish } from "../jelly/Jellyfish.tsx";

const SIZE = 21;

function isFinder(x: number, y: number) {
  const inBox = (ox: number, oy: number) => x >= ox && x < ox + 7 && y >= oy && y < oy + 7;
  return inBox(0, 0) || inBox(SIZE - 7, 0) || inBox(0, SIZE - 7);
}

const CELLS = Array.from({ length: SIZE * SIZE }, (_, i) => [i % SIZE, Math.floor(i / SIZE)] as const).filter(
  ([x, y]) => !isFinder(x, y) && ((x * 7 + y * 13 + x * y) % 5 === 0 || (x ^ y) % 7 === 1),
);

function Finder({ x, y }: { x: number; y: number }) {
  return (
    <>
      <Rect x={x} y={y} width={7} height={7} fill="#111" />
      <Rect x={x + 1} y={y + 1} width={5} height={5} fill="#fff" />
      <Rect x={x + 2} y={y + 2} width={3} height={3} fill="#111" />
    </>
  );
}

function FakeQr({ size }: { size: number }) {
  return (
    <Svg width={size} height={size} viewBox={`-1 -1 ${SIZE + 2} ${SIZE + 2}`}>
      <Rect x={-1} y={-1} width={SIZE + 2} height={SIZE + 2} rx={2} fill="#fff" />
      {CELLS.map(([x, y]) => (
        <Rect key={`${x}-${y}`} x={x} y={y} width={1} height={1} fill="#111" />
      ))}
      <Finder x={0} y={0} />
      <Finder x={SIZE - 7} y={0} />
      <Finder x={0} y={SIZE - 7} />
    </Svg>
  );
}

type Labels = { title: string; scan: string; valid: string };

export function IslandMock({ palette, labels }: { palette: Palette; labels: Labels }) {
  const dark = palette.scheme === "dark";
  return (
    <View style={[styles.wall, { backgroundColor: dark ? "#1d1e23" : "#ebe8e1", borderColor: palette.border }]}>
      <View style={styles.island}>
        <View style={styles.head}>
          <Jellyfish mood="waiting" height={17} light={false} still />
          <Text maxFontSizeMultiplier={FONT_SCALE_MOCK} style={styles.title}>{labels.title}</Text>
          <View style={styles.timer}>
            <View style={styles.live} />
            <Text maxFontSizeMultiplier={FONT_SCALE_MOCK} style={styles.timerText}>01:58</Text>
          </View>
        </View>
        <View style={styles.body}>
          <FakeQr size={64} />
          <View style={styles.meta}>
            <Text maxFontSizeMultiplier={FONT_SCALE_MOCK} style={styles.scan}>{labels.scan}</Text>
            <Text maxFontSizeMultiplier={FONT_SCALE_MOCK} style={styles.valid}>{labels.valid}</Text>
          </View>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wall: { borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingVertical: 18, paddingHorizontal: 14, alignItems: "center" },
  island: { width: "100%", maxWidth: 280, borderRadius: 20, backgroundColor: "#141416", padding: 12, gap: 10 },
  head: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 2 },
  title: { color: "#f5f4f0", fontSize: 13, fontWeight: "700", flex: 1 },
  timer: { flexDirection: "row", alignItems: "center", gap: 5, backgroundColor: "rgba(255,255,255,0.08)", paddingHorizontal: 7, paddingVertical: 2, borderRadius: 999 },
  live: { width: 5, height: 5, borderRadius: 3, backgroundColor: "#5ed69e" },
  timerText: { color: "rgba(245,244,240,0.62)", fontSize: 10.5, fontVariant: ["tabular-nums"] },
  body: { flexDirection: "row", alignItems: "center", gap: 12, backgroundColor: "rgba(255,255,255,0.06)", borderRadius: 14, padding: 9 },
  meta: { flex: 1, gap: 3 },
  scan: { color: "#f5f4f0", fontSize: 13, fontWeight: "700" },
  valid: { color: "rgba(245,244,240,0.6)", fontSize: 11 },
});
