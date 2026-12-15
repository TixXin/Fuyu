import { Image, type ImageSourcePropType, StyleSheet, View } from "react-native";
import { useTheme } from "../theme/useTheme.ts";
import { providerBrandKey, type BrandKey } from "./agents.ts";
import { Icon } from "./Icon.tsx";

const BRAND_SOURCES: Record<BrandKey, ImageSourcePropType> = {
  claudeCode: require("../../assets/brands/claude-code.png") as ImageSourcePropType,
  codex: require("../../assets/brands/codex.png") as ImageSourcePropType,
  antigravity: require("../../assets/brands/antigravity.png") as ImageSourcePropType,
  cursor: require("../../assets/brands/cursor.png") as ImageSourcePropType,
  copilot: require("../../assets/brands/copilot.png") as ImageSourcePropType,
  opencode: require("../../assets/brands/opencode.png") as ImageSourcePropType,
  qwen: require("../../assets/brands/qwen.png") as ImageSourcePropType,
  kimiCode: require("../../assets/brands/kimi-code.png") as ImageSourcePropType,
  trae: require("../../assets/brands/trae.png") as ImageSourcePropType,
  qoder: require("../../assets/brands/qoder.png") as ImageSourcePropType,
  droid: require("../../assets/brands/droid.png") as ImageSourcePropType,
  dsh: require("../../assets/brands/dsh.png") as ImageSourcePropType,
  grok: require("../../assets/brands/grok.png") as ImageSourcePropType,
  mimo: require("../../assets/brands/mimo.png") as ImageSourcePropType,
  zcode: require("../../assets/brands/zcode.png") as ImageSourcePropType,
  workbuddy: require("../../assets/brands/workbuddy.png") as ImageSourcePropType,
  codebuddy: require("../../assets/brands/codebuddy.png") as ImageSourcePropType,
  doubao: require("../../assets/brands/doubao.png") as ImageSourcePropType,
  hermes: require("../../assets/brands/hermes.png") as ImageSourcePropType,
  pi: require("../../assets/brands/pi.png") as ImageSourcePropType,
};

const LIGHT_BACKDROP: ReadonlySet<BrandKey> = new Set(["codex", "cursor", "copilot", "grok", "opencode", "trae", "zcode"]);

export function AgentLogo({ provider, size = 16 }: { provider: string; size?: number }) {
  const palette = useTheme();
  const brand = providerBrandKey(provider);
  const radius = Math.max(4, Math.round(size * 0.28));
  if (!brand) {
    return (
      <View style={[styles.fallback, { width: size, height: size, borderRadius: radius, backgroundColor: palette.fill }]}>
        <Icon name="term" size={Math.max(10, Math.round(size * 0.68))} color={palette.textMuted} />
      </View>
    );
  }
  const needsBackdrop = palette.scheme === "dark" && LIGHT_BACKDROP.has(brand);
  return (
    <View
      style={[
        styles.frame,
        {
          width: size,
          height: size,
          borderRadius: radius,
          backgroundColor: needsBackdrop ? "#ffffff" : "transparent",
        },
      ]}
    >
      <Image
        source={BRAND_SOURCES[brand]}
        accessibilityIgnoresInvertColors
        style={{ width: size, height: size, borderRadius: radius }}
        resizeMode="contain"
      />
    </View>
  );
}

const styles = StyleSheet.create({
  frame: { overflow: "hidden", alignItems: "center", justifyContent: "center", flexShrink: 0 },
  fallback: { alignItems: "center", justifyContent: "center", flexShrink: 0 },
});
