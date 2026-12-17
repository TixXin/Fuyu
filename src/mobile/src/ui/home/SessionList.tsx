import { router } from "expo-router";
import { useEffect, useMemo, useState, type ReactElement } from "react";
import { RefreshControl, ScrollView, SectionList, StyleSheet, Text, View } from "react-native";
import { connection } from "../../core/connection.ts";
import { localCache } from "../../core/localCache.ts";
import { pickOldestSyncedAt, resolveCacheBannerTime } from "../../core/localCacheFormat.ts";
import { pickRelayError, relayErrorNotice } from "../../core/selfHost.ts";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useFleetRpc, type FleetRpcCache } from "../../core/useFleetRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useApprovals } from "../approvals/useApprovals.ts";
import { CacheSyncBanner } from "../CacheSyncBanner.tsx";
import { SkeletonCards } from "../SkeletonCards.tsx";
import { StateNotice } from "../StateNotice.tsx";
import { buildComputerGroups } from "./computerGroups.ts";
import { ComputerSections } from "./ComputerSections.tsx";
import { filterSessions, resolveMultiHomeState, resolveMultiOfflineBanner, resolveSingleHomeState, shouldShowSessionSearch } from "./homeState.ts";
import { SessionFilterBar } from "./SessionFilterBar.tsx";
import { applySessionFilter, countMultiComputerFilters, countSessionFilters, filterComputerGroups, shouldShowSessionFilters, type SessionFilter } from "./sessionFilters.ts";
import { sessionFilterStore } from "./sessionFilterStore.ts";
import { ShiftWatch } from "../approvals/ShiftWatch.tsx";
import { announceShift } from "../approvals/shiftClock.ts";
import { groupSessions, inlineApprovals, pendingBySession } from "./sessionGroups.ts";
import { attentionBySession, pendingFromSessions, resolveSessionAttention } from "./sessionMeta.ts";
import { SessionRow, type RowApprovalProps, type SessionEntry } from "./SessionRow.tsx";
import { SessionSearchBar } from "./SessionSearchBar.tsx";

const CLOCK_MS = 30_000;

const SESSION_CACHE: FleetRpcCache<{ sessions?: SessionEntry[] }> = {
  async read(desktopId) {
    const snap = await localCache.readSessions<SessionEntry>(desktopId);
    return snap ? { data: { sessions: snap.sessions }, syncedAt: snap.syncedAt } : null;
  },
  write(desktopId, data) {
    if (Array.isArray(data?.sessions)) void localCache.saveSessions(desktopId, data.sessions);
  },
  onCleared: localCache.onCleared,
};

function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_MS);
    return () => clearInterval(timer);
  }, []);
  return now;
}

export function SessionList({ palette, header, onScan }: { palette: Palette; header?: ReactElement; onScan?: () => void }) {
  const t = useText();
  const { computers, demo } = useConnection();
  const fleet = useFleetRpc<{ sessions?: SessionEntry[] }>("agents.sessions", ["agents.changed"], SESSION_CACHE);
  const { list: approvalList, approvals, deciding, decide } = useApprovals();
  const [query, setQuery] = useState("");
  const filter = sessionFilterStore.useValue();
  const setFilter = (next: SessionFilter) => {
    void sessionFilterStore.set(next);
  };
  const now = useClock();

  useEffect(() => {
    for (const [id, answer] of Object.entries(fleet.byDesktop)) if (answer?.sessions) markSessionsBusy(id, answer.sessions);
  }, [fleet.byDesktop]);

  const approvalsOf = useMemo(() => {
    const byDesktop = new Map<string, typeof approvals>();
    for (const item of approvals) byDesktop.set(item.desktopId, [...(byDesktop.get(item.desktopId) ?? []), item]);
    return (id: string) => byDesktop.get(id) ?? [];
  }, [approvals]);

  const approvalsKnown = approvalList.data !== null;
  const pendingOf = (id: string, sessions: SessionEntry[] | undefined) => (approvalsKnown ? pendingBySession(approvalsOf(id)) : pendingFromSessions(sessions ?? []));
  const attentionMapOf = (id: string) => attentionBySession(approvalsOf(id));
  const rowApproval = (id: string, sessionId: string): RowApprovalProps => ({
    ask: inlineApprovals(approvalsOf(id)).get(sessionId),
    deciding,
    onDecide: (item, decision, options) => void decide(item, decision, options),
  });

  const renderRow = (id: string, online: boolean, beforeOffline: boolean, fallbackCounts: Map<string, number>, attentions: Map<string, ReturnType<typeof resolveSessionAttention>>, item: SessionEntry) => (
    <SessionRow
      palette={palette}
      desktopId={id}
      item={item}
      online={online}
      attention={resolveSessionAttention(item.sessionId, approvalsKnown, attentions, fallbackCounts.get(item.sessionId) ?? 0)}
      now={now}
      beforeOffline={beforeOffline}
      approval={rowApproval(id, item.sessionId)}
    />
  );

  const reload = () => void fleet.reload();
  const clearSearch = () => setQuery("");

  const openPair = () => (onScan ? onScan() : router.push("/scan"));

  if (computers.length > 1) {
    const totalLoaded = computers.reduce((sum, item) => sum + (fleet.byDesktop[item.id]?.sessions?.length ?? 0), 0);
    const multiState = resolveMultiHomeState({ computers, hasAnySessions: totalLoaded > 0 });
    const multiBanner = resolveMultiOfflineBanner(computers);
    const multiRelay = multiBanner.kind === "offline" && multiBanner.revokedCount === 0 ? relayErrorNotice(pickRelayError(computers)) : null;
    if (multiState.kind === "all-offline") {
      return (
        <ScrollView
          contentContainerStyle={styles.scrollFill}
          refreshControl={<RefreshControl refreshing={fleet.refreshing} onRefresh={reload} tintColor={palette.textMuted} />}
        >
          {header}
          {multiBanner.kind === "connecting" ? (
            <StateNotice
              kind="loading"
              title={t("multiConnectingTitle")}
              body={t("multiConnectingBody", { total: computers.length })}
              action={{ label: t("stateManageComputers"), onPress: () => router.push("/computers"), tone: "secondary" }}
            />
          ) : multiBanner.kind === "all-revoked" ? (
            <StateNotice
              kind="no-permission"
              title={t("homeRevokedTitle")}
              body={t("errNOT_PAIRED")}
              action={{ label: t("homeRepairAction"), onPress: openPair }}
              secondaryAction={{ label: t("stateManageComputers"), onPress: () => router.push("/computers") }}
            />
          ) : (
            <StateNotice
              kind="offline"
              title={multiRelay ? t(multiRelay.titleKey) : t("multiAllOfflineTitle")}
              body={multiRelay ? t(multiRelay.bodyKey) : multiBanner.kind === "offline" && multiBanner.revokedCount > 0 ? t("multiAllOfflineSomeRevokedBody", { count: multiBanner.revokedCount }) : t("multiAllOfflineBody")}
              action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect() }}
              secondaryAction={{ label: t("stateManageComputers"), onPress: () => router.push("/computers") }}
            />
          )}
        </ScrollView>
      );
    }

    const showSearch = shouldShowSessionSearch(totalLoaded, query);
    const filterCounts = countMultiComputerFilters(
      computers.map((item) => {
        const list = fleet.byDesktop[item.id]?.sessions ?? [];
        return { sessions: list, pending: pendingOf(item.id, list) };
      }),
    );
    const showFilters = shouldShowSessionFilters(filterCounts, filter);
    const groups = buildComputerGroups(
      computers,
      (id) => {
        const list = fleet.byDesktop[id]?.sessions;
        if (!list) return fleet.byDesktop[id] ? [] : undefined;
        const queried = showSearch ? filterSessions(list, query) : list;
        return applySessionFilter(queried, pendingOf(id, list), filter);
      },
      (id) => pendingOf(id, fleet.byDesktop[id]?.sessions),
    );
    const hasQuery = query.trim().length > 0;
    const visibleGroups = filterComputerGroups(groups, {
      filter,
      hasQuery,
      failed: fleet.failed,
      timedOut: fleet.timedOut,
    });
    const filteredEmpty = (hasQuery || filter !== "all") && visibleGroups.length === 0;
    const multiSyncedAt = pickOldestSyncedAt(
      Object.fromEntries(
        computers.map((item) => [
          item.id,
          resolveCacheBannerTime({
            online: item.state === "online",
            cachedAt: fleet.cachedAt[item.id],
            lastSyncedAt: fleet.lastSyncedAt[item.id],
            isDemo: demo,
          }),
        ]),
      ),
    );
    const multiHeader = (
      <View>
        {header}
        {multiSyncedAt !== null ? <CacheSyncBanner syncedAt={multiSyncedAt} /> : null}
        {multiBanner.kind === "connecting" ? (
          <View style={styles.refreshNotice}>
            <StateNotice
              compact
              kind="loading"
              title={t("multiConnectingTitle")}
              body={t("multiConnectingBody", { total: computers.length })}
              action={{ label: t("stateManageComputers"), onPress: () => router.push("/computers"), tone: "secondary" }}
            />
          </View>
        ) : multiBanner.kind === "all-revoked" ? (
          <View style={styles.refreshNotice}>
            <StateNotice
              compact
              kind="no-permission"
              title={t("homeRevokedTitle")}
              body={t("errNOT_PAIRED")}
              action={{ label: t("homeRepairAction"), onPress: openPair }}
              secondaryAction={{ label: t("stateManageComputers"), onPress: () => router.push("/computers") }}
            />
          </View>
        ) : multiBanner.kind === "offline" ? (
          <View style={styles.refreshNotice}>
            <StateNotice
              compact
              kind="offline"
              title={multiRelay ? t(multiRelay.titleKey) : t("multiAllOfflineTitle")}
              body={multiRelay ? t(multiRelay.bodyKey) : multiBanner.revokedCount > 0 ? t("multiAllOfflineSomeRevokedBody", { count: multiBanner.revokedCount }) : t("multiAllOfflineCachedBody")}
              action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect() }}
              secondaryAction={{ label: t("stateManageComputers"), onPress: () => router.push("/computers") }}
            />
          </View>
        ) : null}
        {showFilters ? <SessionFilterBar palette={palette} value={filter} counts={filterCounts} onChange={setFilter} /> : null}
        {showSearch ? <SessionSearchBar palette={palette} value={query} onChange={setQuery} /> : null}
      </View>
    );

    return (
      <ComputerSections
        palette={palette}
        groups={visibleGroups}
        header={multiHeader}
        hidePerSectionRevoked={multiBanner.kind === "all-revoked"}
        hidePerSectionRelay={Boolean(multiRelay)}
        onRepair={openPair}
        emptyComponent={
          filteredEmpty ? (
            hasQuery ? (
              <StateNotice
                kind="empty"
                icon="search"
                title={t("sessionsSearchEmptyTitle")}
                body={t("sessionsSearchEmptyBody")}
                action={{ label: t("stateClearSearch"), onPress: clearSearch }}
              />
            ) : (
              <StateNotice
                kind="empty"
                icon="chat"
                title={t("sessionsFilterEmptyTitle")}
                body={t("sessionsFilterEmptyBody")}
                action={{ label: t("sessionsFilterReset"), onPress: () => setFilter("all") }}
              />
            )
          ) : undefined
        }
        failed={fleet.failed}
        timedOut={fleet.timedOut}
        refreshing={fleet.refreshing}
        onRefresh={reload}
        renderRow={(item, group) =>
          renderRow(
            group.computer.id,
            group.live,
            true,
            pendingFromSessions(fleet.byDesktop[group.computer.id]?.sessions ?? []),
            attentionMapOf(group.computer.id),
            item,
          )
        }
      />
    );
  }

  const only = computers[0];
  const answer = only ? fleet.byDesktop[only.id] : undefined;
  const allSessions = answer?.sessions ?? [];
  const online = only?.state === "online";
  const singleState = only
    ? resolveSingleHomeState({
        online,
        hasAnswer: answer !== undefined,
        sessionCount: allSessions.length,
        error: fleet.failed[only.id] ?? null,
        timedOut: Boolean(fleet.timedOut[only.id]),
      })
    : { kind: "offline" as const };

  if (!only || singleState.kind !== "ready") {
    return (
      <ScrollView
        contentContainerStyle={styles.scrollFill}
        refreshControl={<RefreshControl refreshing={fleet.refreshing} onRefresh={reload} tintColor={palette.textMuted} />}
      >
        {header}
        {singleState.kind === "loading" ? (
          <SkeletonCards count={4} />
        ) : singleState.kind === "outdated" ? (
          <StateNotice
            kind="outdated"
            title={t("sessionsOutdatedTitle")}
            body={t("sessionsOutdatedBody")}
            action={{ label: t("stateCheckAgain"), onPress: reload, busy: fleet.refreshing }}
          />
        ) : singleState.kind === "error" ? (
          <StateNotice
            kind="error"
            title={t("sessionsErrorTitle")}
            body={singleState.timedOut ? t("sessionsTimeoutBody") : t("sessionsErrorBody")}
            action={{ label: t("stateRetry"), onPress: reload, busy: fleet.refreshing }}
          />
        ) : singleState.kind === "empty" ? (
          <StateNotice
            kind="empty"
            icon="chat"
            title={t("sessionsEmptyTitle")}
            body={t("sessionsEmptyBody")}
            action={{ label: t("stateRefresh"), onPress: reload, tone: "secondary", busy: fleet.refreshing }}
          />
        ) : null}
      </ScrollView>
    );
  }

  const showSearch = shouldShowSessionSearch(allSessions.length, query);
  const pending = pendingOf(only.id, allSessions);
  const filterCounts = countSessionFilters(allSessions, pending);
  const showFilters = shouldShowSessionFilters(filterCounts, filter);
  const queriedSessions = showSearch ? filterSessions(allSessions, query) : allSessions;
  const visibleSessions = applySessionFilter(queriedSessions, pending, filter);
  const fallbackCounts = pendingFromSessions(allSessions);
  const attentions = attentionMapOf(only.id);
  const sections = groupSessions(visibleSessions, pending);
  const singleSyncedAt = resolveCacheBannerTime({
    online,
    cachedAt: fleet.cachedAt[only.id],
    lastSyncedAt: fleet.lastSyncedAt[only.id],
    isDemo: demo,
  });
  const listHeader = (
    <View>
      <ShiftWatch
        keys={sections.flatMap((section) => [section.title, ...section.data.map((item) => item.key)])}
        extra={[showFilters, showSearch, singleState.refreshError, singleSyncedAt !== null].join(":")}
      />
      {header}
      {singleSyncedAt !== null ? <CacheSyncBanner syncedAt={singleSyncedAt} /> : null}
      {singleState.refreshError ? (
        <View style={styles.refreshNotice}>
          <StateNotice
            compact
            kind="error"
            title={t("sessionsErrorTitle")}
            body={singleState.refreshError === "timeout" ? t("sessionsTimeoutBody") : t("sessionsErrorBody")}
            action={{ label: t("stateRetry"), onPress: reload, busy: fleet.refreshing }}
          />
        </View>
      ) : null}
      {showFilters ? <SessionFilterBar palette={palette} value={filter} counts={filterCounts} onChange={setFilter} /> : null}
      {showSearch ? <SessionSearchBar palette={palette} value={query} onChange={setQuery} /> : null}
    </View>
  );

  return (
    <SectionList
      onContentSizeChange={announceShift}
      sections={sections}
      keyExtractor={(item) => item.key}
      contentContainerStyle={styles.list}
      stickySectionHeadersEnabled={false}
      keyboardShouldPersistTaps="handled"
      ListHeaderComponent={listHeader}
      refreshControl={<RefreshControl refreshing={fleet.refreshing} onRefresh={reload} tintColor={palette.textMuted} />}
      renderSectionHeader={({ section }) => <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t(section.title)}</Text>}
      ItemSeparatorComponent={() => <View style={styles.gap} />}
      ListEmptyComponent={
        query.trim().length > 0 ? (
          <StateNotice
            kind="empty"
            icon="search"
            title={t("sessionsSearchEmptyTitle")}
            body={t("sessionsSearchEmptyBody")}
            action={{ label: t("stateClearSearch"), onPress: clearSearch }}
          />
        ) : (
          <StateNotice
            kind="empty"
            icon="chat"
            title={t("sessionsFilterEmptyTitle")}
            body={t("sessionsFilterEmptyBody")}
            action={{ label: t("sessionsFilterReset"), onPress: () => setFilter("all") }}
          />
        )
      }
      renderItem={({ item }) => renderRow(only.id, online, false, fallbackCounts, attentions, item)}
    />
  );
}

const styles = StyleSheet.create({
  scrollFill: { paddingHorizontal: 16, paddingBottom: 32, flexGrow: 1 },
  list: { paddingHorizontal: 16, paddingBottom: 32, flexGrow: 1 },
  section: { fontSize: 12, fontWeight: "700", letterSpacing: 0.4, marginTop: 14, marginBottom: 8, marginHorizontal: 6 },
  gap: { height: 8 },
  refreshNotice: { marginTop: 12 },
});
