import { Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import type { ShelfFile } from "../../core/computerData.ts";
import { sizeText } from "../../core/fileTransfer.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { isLargeFontScale } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";

export function ShelfRow({ file, palette, tooLarge, onPress }: { file: ShelfFile; palette: Palette; tooLarge: boolean; onPress: () => void }) {
  const t = useText();
  const lang = useLang();
  const lines = isLargeFontScale(useWindowDimensions().fontScale) ? 3 : 1;
  const note = file.isDir ? t("filesFolderRow") : file.missing ? t("filesMissingRow") : tooLarge ? t("filesTooLargeShort") : sizeText(file.size, lang);
  const dim = file.isDir || file.missing || tooLarge;
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={`${file.name}, ${note}`} onPress={onPress} style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}>
      <Icon name={file.isDir ? "folder" : "box"} size={18} color={dim ? palette.subtle : palette.textMuted} />
      <View style={styles.text}>
        <Text numberOfLines={lines} style={[styles.name, { color: dim ? palette.subtle : palette.text }]}>
          {file.name}
        </Text>
        <Text numberOfLines={lines} style={[styles.note, { color: palette.subtle }]}>
          {note}
        </Text>
      </View>
      {dim ? null : <Icon name="right" size={16} color={palette.subtle} />}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 56, paddingHorizontal: 14, paddingVertical: 8, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  text: { flex: 1, gap: 2 },
  name: { fontSize: 15, fontWeight: "600" },
  note: { fontSize: 12 },
});
