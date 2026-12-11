import { StyleSheet, Text, View } from "react-native";
import { canCall, type ListItem, type SurfaceInfo } from "../../core/surfaces.ts";
import { iconFor } from "../../core/surfaceIcons.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import { Chip } from "./Tile.tsx";
import type { useSurfaceAction } from "./useSurfaceAction.ts";
import { surfaceCall } from "./useSurfaces.ts";

type Props = { items: ListItem[]; info: SurfaceInfo; palette: Palette; act: ReturnType<typeof useSurfaceAction> };

export function PluginCardList({ items, info, palette, act }: Props) {
  return (
    <>
      {items.map((item) => (
        <View key={item.id} style={styles.item}>
          <Icon name={iconFor(item.icon, "right")} size={item.icon ? 16 : 12} color={palette.subtle} />
          <View style={styles.text}>
            <Text numberOfLines={1} style={[styles.label, { color: palette.text }]}>{item.title}</Text>
            {item.caption ? <Text numberOfLines={1} style={[styles.small, { color: palette.textMuted }]}>{item.caption}</Text> : null}
          </View>
          {item.action ? (
            <Chip label={item.action.label} palette={palette} dim={!canCall(info, item.action.method)} onPress={() => void act(item.action?.method ?? "", () => surfaceCall({ plugin: info.plugin, surface: info.surface }, item.action?.method ?? "", { id: item.id }))} />
          ) : null}
        </View>
      ))}
    </>
  );
}

const styles = StyleSheet.create({
  item: { flexDirection: "row", alignItems: "center", gap: 8 },
  text: { flex: 1, minWidth: 0 },
  label: { fontSize: 14, fontWeight: "600" },
  small: { fontSize: 13 },
});
