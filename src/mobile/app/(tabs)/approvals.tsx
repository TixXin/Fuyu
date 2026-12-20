import { useMemo } from "react";
import { FlatList, RefreshControl, ScrollView, StyleSheet, View } from "react-native";
import { computerOf, connection } from "../../src/core/connection.ts";
import { useConnection } from "../../src/core/useConnection.ts";
import { useFleetRpc } from "../../src/core/useFleetRpc.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ApprovalCard } from "../../src/ui/approvals/ApprovalCard.tsx";
import { resolveApprovalsState } from "../../src/ui/approvals/approvalsState.ts";
import type { TaggedApproval } from "../../src/ui/approvals/taggedApprovals.ts";
import { useApprovalKeyboard } from "../../src/ui/approvals/useApprovalKeyboard.ts";
import { ShiftWatch } from "../../src/ui/approvals/ShiftWatch.tsx";
import { announceContent } from "../../src/ui/approvals/shiftClock.ts";
import { useApprovals } from "../../src/ui/approvals/useApprovals.ts";
import { Screen } from "../../src/ui/Screen.tsx";
import { StateNotice } from "../../src/ui/StateNotice.tsx";

type SessionTitleItem = { provider: string; sessionId: string; title: string | null };

export default function ApprovalsScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const { list, approvals, deciding, decide } = useApprovals();
  const keyboard = useApprovalKeyboard<TaggedApproval>(approvals.length);
  const sessions = useFleetRpc<{ sessions?: SessionTitleItem[] }>("agents.sessions", ["agents.changed"]);
  const computerName = (id: string) => (snap.computers.length > 1 ? computerOf(snap, id)?.paired.desktop.name || t("settingsComputer") : undefined);
  const computerLabel = (id: string) => computerOf(snap, id)?.paired.desktop.name || t("settingsComputer");

  const sessionTitles = useMemo(() => {
    const map = new Map<string, string>();
    for (const [desktopId, answer] of Object.entries(sessions.byDesktop)) {
      for (const entry of answer?.sessions ?? []) {
        const trimmed = entry.title?.trim();
        if (trimmed) map.set(`${desktopId}\u0000${entry.provider}\u0000${entry.sessionId}`, trimmed);
      }
    }
    return map;
  }, [sessions.byDesktop]);

  const sessionTitleOf = (item: TaggedApproval) =>
    sessionTitles.get(`${item.desktopId}\u0000${item.agent}\u0000${item.sessionId}`);

  const view = resolveApprovalsState({
    computers: snap.computers,
    approvalsCount: approvals.length,
    byDesktop: list.byDesktop,
    failed: list.failed,
    timedOut: list.timedOut,
  });

  const reconnect = () => void connection.reconnect();
  const reload = () => void list.reload();

  const renderNotice = () => {
    if (view.kind === "offline") {
      return (
        <StateNotice
          kind="offline"
          title={t("approvalsOfflineTitle")}
          body={view.connecting ? t("approvalsConnectingBody") : t("approvalsOfflineBody")}
          action={{ label: t("stateReconnect"), onPress: reconnect, busy: view.connecting }}
        />
      );
    }
    if (view.kind === "outdated") {
      return (
        <StateNotice
          kind="outdated"
          title={t("approvalsOutdatedTitle")}
          body={t("approvalsOutdatedBody")}
          action={{ label: t("stateCheckAgain"), onPress: reload, busy: list.refreshing }}
        />
      );
    }
    if (view.kind === "error") {
      return (
        <StateNotice
          kind="error"
          title={t("approvalsErrorTitle")}
          body={view.timedOut ? t("approvalsTimeoutBody") : t("approvalsErrorBody")}
          action={{ label: t("stateRetry"), onPress: reload, busy: list.refreshing }}
        />
      );
    }
    if (view.kind === "loading") {
      return <StateNotice kind="loading" title={t("approvalsLoadingTitle")} body={t("approvalsLoadingBody")} />;
    }
    if (view.kind === "empty-partial-offline") {
      return (
        <StateNotice
          kind="offline"
          title={t("approvalsEmptyPartialOfflineTitle")}
          body={t("approvalsEmptyPartialOfflineBody", { count: view.offlineCount })}
          action={{ label: t("stateReconnect"), onPress: reconnect }}
          secondaryAction={{ label: t("stateRefresh"), onPress: reload, busy: list.refreshing }}
        />
      );
    }
    return (
      <StateNotice
        kind="empty"
        icon="shield"
        title={t("approvalsEmptyTitle")}
        body={t("approvalsEmptyBody")}
      />
    );
  };

  const banner =
    view.kind === "ready" && view.banner ? (
      <View style={styles.banner}>
        {view.banner.type === "partial-error" ? (
          <StateNotice
            compact
            kind="error"
            title={t("approvalsPartialErrorTitle", { count: view.banner.count })}
            body={t("approvalsPartialErrorBody")}
            action={{ label: t("stateRetry"), onPress: reload, busy: list.refreshing }}
          />
        ) : (
          <StateNotice
            compact
            kind="offline"
            title={t("approvalsPartialOfflineTitle", { count: view.banner.count })}
            body={t("approvalsPartialOfflineBody")}
            action={{ label: t("stateReconnect"), onPress: reconnect }}
          />
        )}
      </View>
    ) : undefined;

  return (
    <Screen title={t("tabApprovals")}>
      {view.kind !== "ready" ? (
        <ScrollView
          contentContainerStyle={styles.fill}
          refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={reload} tintColor={palette.textMuted} />}
        >
          {renderNotice()}
        </ScrollView>
      ) : (
        <View
          ref={keyboard.containerRef}
          onLayout={keyboard.onContainerLayout}
          style={[styles.listWrap, { paddingBottom: keyboard.inset }]}
        >
          <ShiftWatch keys={approvals.map((item) => item.key)} extra={`${view.banner?.type ?? ""}:${keyboard.inset}`} />
          <FlatList
            ref={keyboard.listRef}
            onContentSizeChange={announceContent}
            data={approvals}
            keyExtractor={(item) => item.key}
            keyboardShouldPersistTaps="handled"
            keyboardDismissMode="interactive"
            automaticallyAdjustKeyboardInsets={false}
            onScrollToIndexFailed={keyboard.onScrollToIndexFailed}
            contentContainerStyle={[styles.list, keyboard.inset > 0 && styles.listWithKeyboard]}
            ListHeaderComponent={banner}
            refreshControl={<RefreshControl refreshing={list.refreshing} onRefresh={reload} tintColor={palette.textMuted} />}
            renderItem={({ item, index }) => (
              <View
                onTouchStart={() => keyboard.markActive(index)}
                onLayout={(event) => keyboard.onCardLayout(item.key, index, event.nativeEvent.layout.height)}
              >
                <ApprovalCard
                  item={item}
                  computer={computerName(item.desktopId)}
                  computerLabel={computerLabel(item.desktopId)}
                  sessionTitle={sessionTitleOf(item)}
                  busy={deciding.has(item.key)}
                  disabled={computerOf(snap, item.desktopId)?.state !== "online"}
                  onDecide={(decision, options) => void decide(item, decision, options)}
                />
              </View>
            )}
          />
        </View>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  listWrap: { flex: 1 },
  list: { paddingHorizontal: 16, paddingTop: 8, paddingBottom: 32, gap: 12 },
  listWithKeyboard: { paddingBottom: 20 },
  banner: { marginBottom: 4 },
  fill: { flexGrow: 1 },
});
