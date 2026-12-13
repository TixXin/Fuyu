import { ScrollView, StyleSheet } from "react-native";
import { errorKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { StateNotice } from "../StateNotice.tsx";
import type { SessionBodyState } from "./sessionControl.ts";

type Props = {
  state: Exclude<SessionBodyState, "ready">;
  problem: string | null;
  onRetry: () => void;
  onReconnect: () => void;
};

export function SessionBodyNotice({ state, problem, onRetry, onReconnect }: Props) {
  const t = useText();
  const specificError = problem ? errorKey(problem) : null;
  const errorBody = specificError && specificError !== "errFAILED" ? t(specificError) : t("sessionErrorBody");

  const notice = (() => {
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
