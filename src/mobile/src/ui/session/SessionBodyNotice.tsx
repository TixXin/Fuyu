import { router } from "expo-router";
import { useEffect, useState } from "react";
import { ScrollView, StyleSheet } from "react-native";
import { errorKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { NEW_SESSION_PENDING_TIMEOUT_MS } from "../newSession/newSessionState.ts";
import { StateNotice } from "../StateNotice.tsx";
import type { SessionBodyState } from "./sessionControl.ts";

type Props = {
  state: Exclude<SessionBodyState, "ready">;
  problem: string | null;
  pending?: boolean;
  sessionKey?: string;
  onRetry: () => void;
  onReconnect: () => void;
};

export function SessionBodyNotice({ state, problem, pending, sessionKey, onRetry, onReconnect }: Props) {
  const t = useText();
  const [pendingTimedOut, setPendingTimedOut] = useState(false);

  useEffect(() => {
    setPendingTimedOut(false);
    if (!pending || (state !== "empty" && state !== "loading")) return undefined;
    const timer = setTimeout(() => setPendingTimedOut(true), NEW_SESSION_PENDING_TIMEOUT_MS);
    return () => clearTimeout(timer);
  }, [pending, state, sessionKey]);

  const specificError = problem ? errorKey(problem) : null;
  const errorBody = specificError && specificError !== "errFAILED" ? t(specificError) : t("sessionErrorBody");

  const notice = (() => {
    if (pending && (state === "empty" || state === "loading")) {
      if (pendingTimedOut) {
        return (
          <StateNotice
            kind="empty"
            title={t("newSessionPendingTimeoutTitle")}
            body={t("newSessionPendingTimeoutBody")}
            action={{ label: t("newSessionPendingCheckDesktop"), onPress: () => router.push("/desktop") }}
          />
        );
      }
      return <StateNotice kind="loading" title={t("newSessionPendingTitle")} body={t("newSessionPendingBody")} />;
    }
    switch (state) {
      case "loading":
        return <StateNotice kind="loading" title={t("sessionLoadingTitle")} body={t("sessionLoadingBody")} />;
      case "connecting":
        return <StateNotice kind="loading" title={t("homeConnectingTitle")} body={t("sessionConnectingBody")} />;
      case "timeout":
        return (
          <StateNotice
            kind="error"
            title={t("sessionErrorTitle")}
            body={t("sessionTimeoutBody")}
            action={{ label: t("stateRetry"), onPress: onRetry }}
          />
        );
      case "offline":
        return (
          <StateNotice
            kind="offline"
            title={t("homeOfflineTitle")}
            body={t("sessionOfflineBody")}
            action={{ label: t("stateReconnect"), onPress: onReconnect }}
          />
        );
      case "outdated":
        return (
          <StateNotice
            kind="outdated"
            title={t("sessionOutdatedTitle")}
            body={t("sessionOutdatedBody")}
            action={{ label: t("stateCheckAgain"), onPress: onRetry }}
          />
        );
      case "no-permission":
        return (
          <StateNotice
            kind="no-permission"
            title={t("sessionNoPermissionTitle")}
            body={t("sessionNoPermissionBody")}
            action={{ label: t("stateRetry"), onPress: onRetry }}
          />
        );
      case "error":
        return (
          <StateNotice
            kind="error"
            title={t("sessionErrorTitle")}
            body={errorBody}
            action={{ label: t("stateRetry"), onPress: onRetry }}
          />
        );
      case "empty":
        return <StateNotice kind="empty" title={t("sessionEmptyTitle")} body={t("sessionEmptyBody")} />;
    }
  })();

  return <ScrollView contentContainerStyle={styles.scroll}>{notice}</ScrollView>;
}

const styles = StyleSheet.create({
  scroll: { flexGrow: 1, justifyContent: "center" },
});
