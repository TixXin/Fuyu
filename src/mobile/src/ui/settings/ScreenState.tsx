import { useEffect, useState } from "react";
import { connection } from "../../core/connection.ts";
import { useConnection } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { StateNotice, useLoadingTimeout, type StateKind } from "../StateNotice.tsx";
import { readAboutMethods, type ScreenStateKind } from "./screenState.ts";

export function useLoadTimeout(loading: boolean, resetKey: string | number = 0): boolean {
  return useLoadingTimeout(loading, resetKey);
}

export function useAboutMethods(online: boolean): string[] | null {
  const snap = useConnection();
  const focus = snap.computers.find((item) => item.id === snap.focusId);
  const key = `${focus?.id ?? ""}:${focus?.epoch ?? 0}`;
  const [methods, setMethods] = useState<string[] | null>(null);
  useEffect(() => {
    setMethods(null);
    if (!online) return undefined;
    let alive = true;
    void connection.rpc
      ?.request("desktop.about", {}, { timeoutMs: 5000 })
      .then((answer) => {
        if (alive) setMethods(readAboutMethods(answer));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [online, key]);
  return methods;
}

const MAP_KIND: Record<Exclude<ScreenStateKind, "ready">, StateKind> = {
  loading: "loading",
  empty: "empty",
  error: "error",
  offline: "offline",
  noPermission: "no-permission",
  oldDesktop: "outdated",
};

type Props = {
  kind: Exclude<ScreenStateKind, "ready">;
  title?: string;
  message: string;
  actionLabel?: string;
  onAction?: () => void;
};

export function ScreenState({ kind, title, message, actionLabel, onAction }: Props) {
  const t = useText();
  const buttonLabel = actionLabel ?? (kind === "error" ? t("stateRetry") : kind === "offline" ? t("stateReconnect") : undefined);
  const buttonPress = onAction ?? (kind === "offline" ? () => void connection.reconnect() : undefined);
  return (
    <StateNotice
      kind={MAP_KIND[kind]}
      title={title ?? message}
      body={title ? message : undefined}
      action={buttonLabel && buttonPress ? { label: buttonLabel, onPress: buttonPress } : undefined}
    />
  );
}
