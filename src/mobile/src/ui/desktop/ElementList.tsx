import { FlatList, Modal, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { nodeLabel, type DesktopNode } from "../../core/desktopView.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";

type Props = { visible: boolean; nodes: DesktopNode[]; truncated: boolean; palette: Palette; onPick: (node: DesktopNode) => void; onClose: () => void };

export function ElementList({ visible, nodes, truncated, palette, onPick, onClose }: Props) {
  const t = useText();
  const insets = useSafeAreaInsets();
  return (
    <Modal visible={visible} animationType="slide" presentationStyle="pageSheet" onRequestClose={onClose}>
      <View style={[styles.sheet, { backgroundColor: palette.background, paddingBottom: insets.bottom + 12 }]}>
        <View style={styles.head}>
          <Text accessibilityRole="header" style={[styles.title, { color: palette.text }]}>
            {t("dvElementsTitle", { count: nodes.length })}
          </Text>
          <Pressable accessibilityRole="button" hitSlop={10} onPress={onClose}>
            <Text style={[styles.close, { color: palette.text }]}>{t("dvClose")}</Text>
          </Pressable>
        </View>
        {truncated ? <Text style={[styles.note, { color: palette.subtle }]}>{t("dvTruncated")}</Text> : null}
        <FlatList
          data={nodes}
          keyExtractor={(node) => node.ref}
          ListEmptyComponent={<Text style={[styles.note, { color: palette.textMuted }]}>{t("dvElementsEmpty")}</Text>}
          renderItem={({ item }) => (
            <Pressable
              accessibilityRole="button"
              onPress={() => {
                onPick(item);
                onClose();
              }}
              style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border, opacity: item.enabled ? 1 : 0.5 }]}
            >
              <Text numberOfLines={1} style={[styles.name, { color: palette.text }]}>
                {nodeLabel(item)}
              </Text>
              <Text numberOfLines={1} style={[styles.role, { color: palette.subtle }]}>
                {item.role}
              </Text>
            </Pressable>
          )}
          contentContainerStyle={styles.list}
        />
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1 },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 20, paddingTop: 20, paddingBottom: 10 },
  title: { flex: 1, fontSize: 20, fontWeight: "800" },
  close: { fontSize: 16, fontWeight: "600" },
  note: { fontSize: 13, paddingHorizontal: 20, paddingBottom: 8 },
  list: { paddingHorizontal: 16, gap: 8 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: 50, paddingHorizontal: 14, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  name: { flex: 1, fontSize: 15, fontWeight: "600" },
  role: { fontSize: 12, maxWidth: "40%" },
});
