import { FlatList, Modal, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { nodeLabel, type DesktopNode } from "../../core/desktopView.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

type Props = { visible: boolean; nodes: DesktopNode[]; truncated: boolean; palette: Palette; onPick: (node: DesktopNode) => void; onClose: () => void; returnFocusRef?: FocusTargetRef };

export function ElementList({ visible, nodes, truncated, palette, onPick, onClose, returnFocusRef }: Props) {
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(visible, returnFocusRef);
  return (
    <Modal visible={visible} animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={onClose}>
      <View accessibilityViewIsModal style={[styles.sheet, { backgroundColor: palette.background, paddingBottom: insets.bottom + 12 }]}>
        <View style={styles.column}>
          <View style={styles.head}>
            <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {t("dvElementsTitle", { count: nodes.length })}
            </Text>
            <Pressable accessibilityRole="button" accessibilityLabel={t("dvClose")} onPress={onClose} style={styles.closeBtn}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.close, { color: palette.text }]}>{t("dvClose")}</Text>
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
                accessibilityLabel={`${nodeLabel(item)}，${item.role}`}
                onPress={() => {
                  onPick(item);
                  onClose();
                }}
                style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border, opacity: item.enabled ? 1 : 0.5 }]}
              >
                <Text numberOfLines={2} style={[styles.name, { color: palette.text }]}>
                  {nodeLabel(item)}
                </Text>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.role, { color: palette.subtle }]}>
                  {item.role}
                </Text>
              </Pressable>
            )}
            contentContainerStyle={styles.list}
          />
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: SHEET_MAX_WIDTH, alignSelf: "center" },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 10, paddingHorizontal: 20, paddingTop: 16, paddingBottom: 10 },
  title: { flex: 1, fontSize: 20, fontWeight: "800" },
  closeBtn: { minWidth: 44, minHeight: 44, paddingHorizontal: 10, alignItems: "center", justifyContent: "center" },
  close: { fontSize: 16, fontWeight: "600" },
  note: { fontSize: 13, paddingHorizontal: 20, paddingBottom: 8 },
  list: { paddingHorizontal: 16, gap: 8 },
  row: { flexDirection: "row", alignItems: "center", gap: 10, minHeight: 50, paddingHorizontal: 14, paddingVertical: 10, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth },
  name: { flex: 1, fontSize: 15, fontWeight: "600" },
  role: { fontSize: 12, maxWidth: "40%" },
});
