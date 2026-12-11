import { router } from "expo-router";
import { StyleSheet, Text } from "react-native";
import { imageLabel } from "../../core/clipboardSurface.ts";
import type { SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useClipboard } from "../clipboard/useClipboard.ts";
import { Tile } from "./Tile.tsx";

export function ClipTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const clip = useClipboard(false, 2);
  const lines = (clip.items ?? []).slice(0, 2);
  return (
    <Tile icon="clip" title={t("clipTitle")} palette={palette} wide off={!info.allowed.read} onPress={() => router.push("/clipboard")}>
      {lines.length === 0 ? (
        <Text style={[styles.line, { color: palette.subtle }]}>{t("clipEmpty")}</Text>
      ) : (
        lines.map((entry) => (
          <Text key={entry.id} numberOfLines={1} style={[styles.line, { color: palette.text }]}>
            {entry.kind === "image" ? t("clipImage", { size: imageLabel(entry.image) }).trim() : entry.text.replace(/\s+/g, " ").trim()}
          </Text>
        ))
      )}
    </Tile>
  );
}

const styles = StyleSheet.create({
  line: { fontSize: 13.5 },
});
