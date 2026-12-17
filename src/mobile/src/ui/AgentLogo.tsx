import { useEffect, useState } from "react";
import { Image, type ImageSourcePropType, StyleSheet, Text, View } from "react-native";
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

type BrandMonogram = { label: string; bg: string; fg: string };

const BRAND_MONOGRAMS: Record<string, BrandMonogram> = {
  claudecode: { label: "C", bg: "#D97757", fg: "#FFFFFF" },
  claude: { label: "C", bg: "#D97757", fg: "#FFFFFF" },
  codex: { label: "O", bg: "#18181B", fg: "#FFFFFF" },
  antigravity: { label: "A", bg: "#2563EB", fg: "#FFFFFF" },
  cursor: { label: "Cu", bg: "#111827", fg: "#FFFFFF" },
  copilot: { label: "Cp", bg: "#1F2937", fg: "#FFFFFF" },
  opencode: { label: "OC", bg: "#27272A", fg: "#FFFFFF" },
  qwen: { label: "Q", bg: "#6366F1", fg: "#FFFFFF" },
  kimicode: { label: "K", bg: "#0F172A", fg: "#FFFFFF" },
  kimi: { label: "K", bg: "#0F172A", fg: "#FFFFFF" },
  glm: { label: "G", bg: "#2563EB", fg: "#FFFFFF" },
  zcode: { label: "Z", bg: "#2563EB", fg: "#FFFFFF" },
  dsh: { label: "D", bg: "#4D6BFE", fg: "#FFFFFF" },
  workbuddy: { label: "W", bg: "#0D9488", fg: "#FFFFFF" },
  codebuddy: { label: "CB", bg: "#0EA5E9", fg: "#FFFFFF" },
  openrouter: { label: "OR", bg: "#6467F2", fg: "#FFFFFF" },
  newapi: { label: "NA", bg: "#0284C7", fg: "#FFFFFF" },
  sub2api: { label: "S2", bg: "#7C3AED", fg: "#FFFFFF" },
  trae: { label: "T", bg: "#059669", fg: "#FFFFFF" },
  qoder: { label: "Qd", bg: "#0EA5E9", fg: "#FFFFFF" },
  droid: { label: "Dr", bg: "#EA580C", fg: "#FFFFFF" },
  grok: { label: "G", bg: "#18181B", fg: "#FFFFFF" },
  mimo: { label: "M", bg: "#F97316", fg: "#FFFFFF" },
  doubao: { label: "豆", bg: "#3B82F6", fg: "#FFFFFF" },
  hermes: { label: "H", bg: "#8B5CF6", fg: "#FFFFFF" },
  pi: { label: "π", bg: "#4F46E5", fg: "#FFFFFF" },
};

const LIGHT_BACKDROP: ReadonlySet<BrandKey> = new Set(["codex", "cursor", "copilot", "grok", "opencode", "trae", "zcode"]);

function MonogramBadge({ monogram, size, radius }: { monogram: BrandMonogram; size: number; radius: number }) {
  const fontSize = Math.max(8, Math.round(size * (monogram.label.length > 1 ? 0.44 : 0.56)));
  return (
    <View style={[styles.fallback, { width: size, height: size, borderRadius: radius, backgroundColor: monogram.bg }]}>
      <Text allowFontScaling={false} style={[styles.monogram, { color: monogram.fg, fontSize, lineHeight: size }]}>
        {monogram.label}
      </Text>
    </View>
  );
}

export function AgentLogo({ provider, size = 16 }: { provider: string; size?: number }) {
  const palette = useTheme();
  const brand = providerBrandKey(provider);
  const [imageFailed, setImageFailed] = useState(false);
  useEffect(() => {
    setImageFailed(false);
  }, [brand]);
  const radius = Math.max(4, Math.round(size * 0.28));
  const monogram = BRAND_MONOGRAMS[provider.trim().toLowerCase()] ?? (brand ? BRAND_MONOGRAMS[brand.toLowerCase()] : undefined);

  if (!brand || imageFailed) {
    if (monogram) return <MonogramBadge monogram={monogram} size={size} radius={radius} />;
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
        onError={() => setImageFailed(true)}
        style={{ width: size, height: size, borderRadius: radius }}
        resizeMode="contain"
      />
    </View>
  );
}

const styles = StyleSheet.create({
  frame: { overflow: "hidden", alignItems: "center", justifyContent: "center", flexShrink: 0 },
  fallback: { alignItems: "center", justifyContent: "center", flexShrink: 0 },
  monogram: { fontWeight: "800", textAlign: "center", includeFontPadding: false },
});
