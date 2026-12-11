import { Pressable, StyleSheet, Text, View } from "react-native";
import { windowName, type DesktopWindow } from "../../core/desktopView.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";

function caption(window: DesktopWindow, t: ReturnType<typeof useText>): string {
  if (window.restricted) return t("dvProtected");
  const tags = [window.app, window.focused ? t("dvFocused") : null, window.minimized ? t("dvMinimized") : null].filter(Boolean);
  return tags.join(" · ");
}

export function WindowList({ windows, palette, onOpen }: { windows: DesktopWindow[]; palette: Palette; onOpen: (window: DesktopWindow) => void }) {
  const t = useText();
  return (
    <View style={[styles.group, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      {windows.map((window, index) => (
        <Pressable
          key={window.windowId}
          accessibilityRole="button"
          accessibilityState={{ disabled: window.restricted }}
          disabled={window.restricted}
          onPress={() => onOpen(window)}
          style={({ pressed }) => [styles.row, index > 0 && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: palette.border }, pressed && { backgroundColor: palette.fill }]}
        >
          <Icon name={window.restricted ? "lock" : "monitor"} size={20} color={window.restricted ? palette.subtle : palette.textMuted} />
          <View style={styles.main}>
            <Text numberOfLines={1} style={[styles.title, { color: window.restricted ? palette.subtle : palette.text }]}>
              {windowName(window)}
            </Text>
            <Text numberOfLines={1} style={[styles.caption, { color: palette.subtle }]}>
              {caption(window, t)}
            </Text>
          </View>
          {window.restricted ? null : <Icon name="right" size={16} color={palette.subtle} />}
        </Pressable>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  group: { borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  row: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 60, paddingHorizontal: 16, paddingVertical: 8 },
  main: { flex: 1, minWidth: 0, gap: 2 },
  title: { fontSize: 16, fontWeight: "600" },
  caption: { fontSize: 13 },
});
