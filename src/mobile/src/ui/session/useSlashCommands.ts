import { useEffect, useState } from "react";
import { connection } from "../../core/connection.ts";
import {
  normalizeSlashCommands,
  supportsSlashCommands,
  type SlashCommandItem,
} from "../../core/slashCommands.ts";

const EMPTY: SlashCommandItem[] = [];

export function useSlashCommands(input: {
  desktopId: string | null;
  online: boolean;
  provider: string;
  sessionId: string;
  about: { methods?: string[] } | null;
  canCompose: boolean;
}): readonly SlashCommandItem[] {
  const { desktopId, online, provider, sessionId, about, canCompose } = input;
  const supported = supportsSlashCommands(about);
  const [commands, setCommands] = useState<SlashCommandItem[]>(EMPTY);

  useEffect(() => {
    if (!online || !desktopId || !canCompose || !supported || !provider || !sessionId) {
      setCommands(EMPTY);
      return undefined;
    }
    const client = connection.rpcFor(desktopId);
    if (!client) {
      setCommands(EMPTY);
      return undefined;
    }
    let cancelled = false;
    void client
      .request("control.slashCommands", { provider, sessionId })
      .then((answer) => {
        if (cancelled) return;
        setCommands(normalizeSlashCommands(answer));
      })
      .catch(() => {
        if (!cancelled) setCommands(EMPTY);
      });
    return () => {
      cancelled = true;
    };
  }, [desktopId, online, provider, sessionId, supported, canCompose]);

  return commands;
}
