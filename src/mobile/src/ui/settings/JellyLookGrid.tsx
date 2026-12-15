import { Pressable, StyleSheet, Text, View } from "react-native";
import type { TextKey } from "../../i18n/zh.ts";
import { useText } from "../../i18n/useText.ts";
import { font, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { hapticSelect } from "../haptics.ts";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { JELLY_LOOKS, type JellyLook } from "../jelly/jellyLook.ts";
import { jellyLook, useJellyLook } from "../jelly/useJellyLook.ts";
import { useLayoutMetrics } from "../layout.ts";

export const JELLY_LOOK_NAMES: Record<JellyLook, [TextKey, TextKey]> = {
  desktop: ["jellyDesktop", "jellyDesktopHint"],
  vector: ["jellyVector", "jellyVectorHint"],
  flat: ["jellyFlat", "jellyFlatHint"],
  sticker: ["jellySticker", "jellyStickerHint"],
  mono: ["jellyMono", "jellyMonoHint"],
  neon: ["jellyNeon", "jellyNeonHint"],
  chunky: ["jellyChunky", "jellyChunkyHint"],
  fine: ["jellyFine", "jellyFineHint"],
};

export function JellyLookGrid({ onPicked }: { onPicked?: () => void }) {
  const t = useText();
  const palette = useTheme();
  const value = useJellyLook();
  const { singleColumn } = useLayoutMetrics();
  const light = palette.scheme === "light";

  const pick = (key: JellyLook) => {
    hapticSelect();
    void jellyLook.set(key);
    onPicked?.();
  };

  return (
    <View style={styles.grid}>
      {JELLY_LOOK_NAMES && JELLY_LOOKS.map((key) => {
        const selected = key === value;
        const title = t(JELLY_LOOK_NAMES[key][0]);
        const hint = t(JELLY_LOOK_NAMES[key][1]);
        return (
          <Pressable
            key={key}
            accessibilityRole="radio"
            accessibilityLabel={`${title}, ${hint}`}
            accessibilityState={{ checked: selected }}
            onPress={() => pick(key)}
            style={({ pressed }) => [
              styles.tile,
              singleColumn ? styles.full : styles.half,
              {
                backgroundColor: pressed ? palette.fill : palette.surface,
                borderColor: selected ? palette.ink : palette.border,
                borderWidth: selected ? 1.5 : StyleSheet.hairlineWidth,
              },
            ]}
          >
            <View style={styles.top}>
              <View style={[styles.preview, { backgroundColor: palette.group }]}>
                <Jellyfish look={key} mood="idle" height={30} light={light} />
              </View>
              {selected ? (
                <View style={[styles.check, { backgroundColor: palette.ink }]}>
                  <Icon name="check" size={13} color={palette.onInk} />
                </View>
              ) : null}
            </View>
            <Text numberOfLines={1} style={[styles.title, { color: palette.text }]}>
              {title}
            </Text>
            <Text numberOfLines={2} style={[styles.hint, { color: palette.textMuted }]}>
              {hint}
            </Text>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: space.sm },
  half: { width: "48.5%" },
  full: { width: "100%" },
  tile: { borderRadius: 16, padding: 12, gap: 6, minHeight: 110 },
  top: { flexDirection: "row", alignItems: "flex-start", justifyContent: "space-between" },
  preview: { width: 48, height: 44, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  check: { width: 22, height: 22, borderRadius: 11, alignItems: "center", justifyContent: "center" },
  title: { fontSize: font.body, fontWeight: "700" },
  hint: { fontSize: font.caption, lineHeight: 16 },
});
