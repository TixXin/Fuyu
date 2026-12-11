import { router } from "expo-router";
import { StyleSheet, Text } from "react-native";
import { readShelf, type ShelfFile } from "../../core/computerData.ts";
import type { SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Tile } from "./Tile.tsx";
import { useSurfaceData } from "./useSurfaceData.ts";

const read = (value: unknown) => readShelf(value);

export function ShelfTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const { data } = useSurfaceData<ShelfFile[]>(info, "list", read);
  const files = data ?? [];
  return (
    <Tile icon="folder" title={t("pcShelf")} palette={palette} off={!info.allowed.read} onPress={() => router.push("/files")}>
      <Text style={[styles.big, { color: files.length ? palette.text : palette.subtle }]}>{files.length ? t("pcShelfCount", { n: files.length }) : t("pcShelfEmpty")}</Text>
      {files.slice(0, 2).map((file) => (
        <Text key={file.id} numberOfLines={1} style={[styles.small, { color: file.missing ? palette.subtle : palette.textMuted }]}>
          {file.name}
        </Text>
      ))}
      <Text numberOfLines={1} style={[styles.small, { color: palette.subtle }]}>
        {t("pcShelfHint")}
      </Text>
    </Tile>
  );
}

const styles = StyleSheet.create({
  big: { fontSize: 17, fontWeight: "700" },
  small: { fontSize: 13 },
});
