import type { ReactElement } from "react";
import { ActivityIndicator, RefreshControl, SectionList, StyleSheet, Text, View } from "react-native";
import { linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import { useAgo } from "../useAgo.ts";
import type { ComputerGroup } from "./computerGroups.ts";
import type { SessionEntry } from "./SessionRow.tsx";

type Props = {
  palette: Palette;
  groups: ComputerGroup<SessionEntry>[];
  refreshing: boolean;
  onRefresh: () => void;
  renderRow: (item: SessionEntry, group: ComputerGroup<SessionEntry>) => ReactElement;
};

function ComputerHeader({ palette, group }: { palette: Palette; group: ComputerGroup<SessionEntry> }) {
  const t = useText();
  const ago = useAgo();
  const { computer } = group;
  const connecting = computer.state === "connecting";
  const dot = group.live ? palette.success : connecting ? palette.wait : palette.danger;
  const status = group.live ? t(linkKey(computer.link)) : connecting ? t("homeConnecting") : computer.lastSeenAt ? t("computersLastSeen", { when: ago(computer.lastSeenAt) }) : t("computersNeverSeen");
  return (
    <View style={[styles.header, !group.live && !connecting && styles.dim]}>
      <Icon name="laptop" size={16} color={palette.textMuted} />
      <Text numberOfLines={1} style={[styles.name, { color: palette.text }]}>
        {computer.paired.desktop.name || t("settingsComputer")}
      </Text>
      <View style={styles.status}>
        <View style={[styles.dot, { backgroundColor: dot }]} />
        <Text numberOfLines={1} style={[styles.statusText, { color: palette.textMuted }]}>
          {status}
        </Text>
      </View>
    </View>
  );
}

export function ComputerSections({ palette, groups, refreshing, onRefresh, renderRow }: Props) {
  const t = useText();
  const sections = groups.map((group) => ({ key: group.computer.id, group, data: group.sessions }));
  return (
    <SectionList
      sections={sections}
      keyExtractor={(item, index) => `${item.key}:${index}`}
      contentContainerStyle={styles.list}
      stickySectionHeadersEnabled={false}
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={onRefresh} tintColor={palette.textMuted} />}
      renderSectionHeader={({ section }) => <ComputerHeader palette={palette} group={section.group} />}
      renderSectionFooter={({ section }) => {
        const { group } = section;
        if (group.sessions.length) return <View style={styles.footer} />;
        return (
          <View style={styles.footer}>
            {group.live && !group.known ? <ActivityIndicator color={palette.textMuted} /> : <Text style={[styles.empty, { color: palette.textMuted }]}>{group.known || group.live ? t("computersNoSessions") : t("computersWaiting")}</Text>}
          </View>
        );
      }}
      ItemSeparatorComponent={() => <View style={styles.gap} />}
      renderItem={({ item, section }) => renderRow(item, section.group)}
    />
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingBottom: 32 },
  header: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 14, marginBottom: 8, marginHorizontal: 6 },
  dim: { opacity: 0.6 },
  name: { flexShrink: 1, fontSize: 14, fontWeight: "700" },
  status: { flex: 1, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 6, minWidth: 0 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  statusText: { flexShrink: 1, fontSize: 12, fontWeight: "600" },
  gap: { height: 8 },
  footer: { minHeight: 4, alignItems: "center", justifyContent: "center" },
  empty: { fontSize: 13, paddingVertical: 8 },
});
