import { StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { canCall, type ListItem, type SurfaceInfo } from "../../core/surfaces.ts";
import { iconFor } from "../../core/surfaceIcons.ts";
import { actionMethodOf, iconNameOf, isSafeHttpUrl, resolveViewText, type ViewAction, type ViewListItem } from "../../core/viewProtocol.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { isLargeFontScale } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { openLink } from "../openLink.ts";
import { runGated } from "./runGated.ts";
import { Chip } from "./Tile.tsx";
import type { useSurfaceAction } from "./useSurfaceAction.ts";
import { surfaceCall } from "./useSurfaces.ts";

type AnyItem = ListItem | ViewListItem;
type Props = { items: AnyItem[]; info: SurfaceInfo; palette: Palette; act: ReturnType<typeof useSurfaceAction> };

function isViewItem(item: AnyItem): item is ViewListItem {
  return "actions" in item || "subtitle" in item || typeof item.title !== "string" || (item.icon !== undefined && typeof item.icon !== "string");
}

function itemAction(item: AnyItem): { label: string; method: string | null; openUrl: string | null; destructive?: boolean } | null {
  if (isViewItem(item)) {
    const first: ViewAction | undefined = item.actions?.[0];
    if (!first) return null;
    if (first.dispatch.kind === "openUrl") {
      return isSafeHttpUrl(first.dispatch.url) ? { label: typeof first.title === "string" ? first.title : "", method: null, openUrl: first.dispatch.url } : null;
    }
    return { label: typeof first.title === "string" ? first.title : "", method: actionMethodOf(first), openUrl: null, destructive: first.destructive === true };
  }
  return item.action ? { label: item.action.label, method: item.action.method, openUrl: null } : null;
}

export function PluginCardList({ items, info, palette, act }: Props) {
  const lang = useLang();
  const t = useText();
  const lines = isLargeFontScale(useWindowDimensions().fontScale) ? 3 : 1;
  return (
    <>
      {items.map((item) => {
        const viewItem = isViewItem(item) ? item : null;
        const iconName = viewItem ? iconNameOf(viewItem.icon) : (item as ListItem).icon;
        const title = viewItem ? resolveViewText(viewItem.title, lang) : (item as ListItem).title;
        const caption = viewItem ? resolveViewText(viewItem.subtitle, lang) : ((item as ListItem).caption ?? "");
        const action = itemAction(item);
        const actionLabel = viewItem && viewItem.actions?.[0] ? resolveViewText(viewItem.actions[0].title, lang, viewItem.actions[0].id) : action?.label ?? "";
        const dim = action ? (action.openUrl ? false : !action.method || !canCall(info, action.method)) : false;
        return (
          <View key={item.id} style={styles.item}>
            <Icon name={iconFor(iconName, "right")} size={iconName ? 16 : 12} color={palette.subtle} />
            <View style={styles.text}>
              <Text numberOfLines={lines} style={[styles.label, { color: palette.text }]}>{title}</Text>
              {caption ? <Text numberOfLines={lines} style={[styles.small, { color: palette.textMuted }]}>{caption}</Text> : null}
            </View>
            {action ? (
              <Chip
                label={actionLabel}
                a11yLabel={title ? `${title}，${actionLabel}` : actionLabel}
                palette={palette}
                dim={dim}
                onPress={() => {
                  if (action.openUrl) {
                    openLink(action.openUrl, lang);
                    return;
                  }
                  if (action.method) {
                    runGated({ destructive: action.destructive, dispatch: { kind: "callback" } }, actionLabel || title, t, () =>
                      act(action.method ?? "", () => surfaceCall({ plugin: info.plugin, surface: info.surface }, action.method ?? "", { id: item.id })).then((done) => done !== null),
                    );
                  }
                }}
              />
            ) : null}
          </View>
        );
      })}
    </>
  );
}

const styles = StyleSheet.create({
  item: { flexDirection: "row", alignItems: "center", gap: 8 },
  text: { flex: 1, minWidth: 0 },
  label: { fontSize: 14, fontWeight: "600" },
  small: { fontSize: 13 },
});
