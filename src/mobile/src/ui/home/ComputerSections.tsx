import type { ReactElement } from "react";
import { RefreshControl, SectionList, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import { offlineNotice } from "../../core/offlineNotice.ts";
import { linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { announceContent } from "../approvals/shiftClock.ts";
import { HomeShiftWatch } from "./HomeShiftWatch.tsx";
import { Icon } from "../Icon.tsx";
import { StateNotice } from "../StateNotice.tsx";
import { useAgo } from "../useAgo.ts";
import type { ComputerGroup } from "./computerGroups.ts";
import { isRevokedError, resolveComputerFooterState } from "./homeState.ts";
import type { SessionEntry } from "./SessionRow.tsx";

type Props = {
  palette: Palette;
  groups: ComputerGroup<SessionEntry>[];
  header?: ReactElement;
  emptyComponent?: ReactElement;
  failed: Record<string, string>;
  timedOut: Record<string, boolean>;
  refreshing: boolean;
  onRefresh: () => void;
  hidePerSectionRevoked?: boolean;
  hidePerSectionRelay?: boolean;
  onRepair?: () => void;
  isAsking?: (item: SessionEntry, computerId: string) => string | null | undefined;
  renderRow: (item: SessionEntry, group: ComputerGroup<SessionEntry>) => ReactElement;
};

function ComputerHeader({ palette, group, showRevokedCard, showRelayCard, onRepair }: { palette: Palette; group: ComputerGroup<SessionEntry>; showRevokedCard: boolean; showRelayCard: boolean; onRepair?: () => void }) {
  const t = useText();
  const ago = useAgo();
  const { computer } = group;
  const connecting = computer.state === "connecting";
  const revoked = !group.live && !connecting && isRevokedError(computer.error);
  const problemNotice = !group.live && !connecting && !revoked ? offlineNotice(computer.error) : null;
  const dot = group.live ? palette.success : connecting ? palette.wait : palette.danger;
  const status = group.live
    ? t(linkKey(computer.link))
    : connecting
      ? t("homeConnecting")
      : revoked
        ? t("homeRevokedTitle")
        : computer.lastSeenAt
          ? t("computersLastSeen", { when: ago(computer.lastSeenAt) })
          : t("computersNeverSeen");
  return (
    <View>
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
      {revoked && showRevokedCard ? (
        <View style={styles.noticeFooter}>
          <StateNotice
            compact
            kind="no-permission"
            title={t("homeRevokedTitle")}
            body={t("errNOT_PAIRED")}
            action={onRepair ? { label: t("homeRepairAction"), onPress: onRepair } : undefined}
          />
        </View>
      ) : problemNotice && showRelayCard ? (
        <View style={styles.noticeFooter}>
          <StateNotice
            compact
            kind="offline"
            title={t(problemNotice.titleKey)}
            body={t(problemNotice.bodyKey)}
            action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect(computer.id) }}
          />
        </View>
      ) : null}
    </View>
  );
}

export function ComputerSections({ palette, groups, header, emptyComponent, failed, timedOut, refreshing, onRefresh, hidePerSectionRevoked = false, hidePerSectionRelay = false, onRepair, isAsking, renderRow }: Props) {
  const t = useText();
  const sections = groups.map((group) => ({ key: group.computer.id, group, data: group.sessions }));
  return (
    <SectionList
      onContentSizeChange={announceContent}
      sections={sections}
      keyExtractor={(item, index) => `${item.key}:${index}`}
      contentContainerStyle={styles.list}
      stickySectionHeadersEnabled={false}
      keyboardShouldPersistTaps="handled"
      ListHeaderComponent={
        <>
          <HomeShiftWatch groups={sections.map((section) => ({ id: section.key, data: section.data }))} asking={(row, id) => isAsking?.(row, id)} />
          {header}
        </>
      }
      ListEmptyComponent={emptyComponent}
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={onRefresh} tintColor={palette.textMuted} />}
      renderSectionHeader={({ section }) => <ComputerHeader palette={palette} group={section.group} showRevokedCard={!hidePerSectionRevoked} showRelayCard={!hidePerSectionRelay} onRepair={onRepair} />}
      renderSectionFooter={({ section }) => {
        const { group } = section;
        const revoked = !group.live && group.computer.state !== "connecting" && isRevokedError(group.computer.error);
        const footerState = resolveComputerFooterState({
          live: group.live,
          known: group.known,
          sessionCount: group.sessions.length,
          error: failed[group.computer.id] ?? null,
          timedOut: Boolean(timedOut[group.computer.id]),
          revoked,
        });
        if (footerState === "none") return <View style={styles.footer} />;
        if (footerState === "loading") {
          return (
            <View style={styles.noticeFooter}>
              <StateNotice compact kind="loading" title={t("sessionsLoadingTitle")} />
            </View>
          );
        }
        if (footerState === "error" || footerState === "timeout") {
          return (
            <View style={styles.noticeFooter}>
              <StateNotice
                compact
                kind="error"
                title={footerState === "timeout" ? t("multiComputerTimeout") : t("multiComputerError")}
                action={{ label: t("stateRetry"), onPress: onRefresh, busy: refreshing }}
              />
            </View>
          );
        }
        if (footerState === "outdated") {
          return (
            <View style={styles.noticeFooter}>
              <StateNotice
                compact
                kind="outdated"
                title={t("sessionsOutdatedTitle")}
                body={t("sessionsOutdatedBody")}
                action={{ label: t("stateCheckAgain"), onPress: onRefresh, busy: refreshing }}
              />
            </View>
          );
        }
        return (
          <View style={styles.footer}>
            <Text style={[styles.empty, { color: palette.textMuted }]}>
              {footerState === "offline" ? t("multiComputerOffline") : t("multiComputerEmpty")}
            </Text>
          </View>
        );
      }}
      ItemSeparatorComponent={() => <View style={styles.gap} />}
      renderItem={({ item, section }) => renderRow(item, section.group)}
    />
  );
}

const styles = StyleSheet.create({
  list: { paddingHorizontal: 16, paddingBottom: 32, flexGrow: 1 },
  header: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 14, marginBottom: 8, marginHorizontal: 6 },
  dim: { opacity: 0.6 },
  name: { flexShrink: 1, fontSize: 14, fontWeight: "700" },
  status: { flex: 1, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 6, minWidth: 0 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  statusText: { flexShrink: 1, fontSize: 12, fontWeight: "600" },
  gap: { height: 8 },
  footer: { minHeight: 4, alignItems: "center", justifyContent: "center" },
  noticeFooter: { marginTop: 4, marginBottom: 6 },
  empty: { fontSize: 13, lineHeight: 18, paddingVertical: 8, textAlign: "center" },
});
