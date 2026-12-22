import { useCallback, useState, useSyncExternalStore } from "react";
import type { MarketCatalogPlugin, MarketInspectedPackage } from "@fuyu/plugin-services";
import { requestIslandPluginSpotlight, setPluginTrusted } from "../../features/plugin-kernel/api";
import { showsOnIsland } from "../../features/plugin-kernel/islandSpotlight";
import { useErrorText, useLocale } from "../../i18n";
import { openPluginSettingsWindow } from "./api";
import { PluginInstallConfirmModal, type PendingPluginInstall } from "./PluginInstallConfirmModal";
import { PluginInstallGrantPrompt } from "./PluginInstallGrantPrompt";
import { PluginInstalledToast, type InstalledNotice } from "./PluginInstalledToast";
import { marketClient } from "./pluginMarketActions";
import { isFirstFromPublisher, localized } from "./pluginMarketModel";
import { willInstallRestricted } from "./pluginRestrictedPreview";
import { marketActionCandidate } from "./pluginRowStatus";
import { latestPluginStatuses, pluginSetupNeed, subscribePluginStatuses } from "./pluginSetupStore";
import type { PluginStatus } from "./usePluginHostStatus";

type PendingAction =
  | { kind: "market"; name: string; source?: string; title: string; modal: PendingPluginInstall }
  | { kind: "file"; base64: string; title: string; modal: PendingPluginInstall };

export interface PluginInstallFlowOptions {
  plugins?: readonly PluginStatus[] | null;
  onOpenSettings?: (id: string) => void;
  onOpenDetails?: (id: string) => void;
}

function openSettingsOf(id: string) {
  void openPluginSettingsWindow(id).catch((error: unknown) => console.error(`Failed to open the settings of ${id}`, error));
}

export function usePluginInstallFlow(onInstalled?: () => void, catalog?: { plugins: readonly MarketCatalogPlugin[]; manualAllowed: boolean } | null, options: PluginInstallFlowOptions = {}) {
  const errorText = useErrorText();
  const { locale } = useLocale();
  const seen = useSyncExternalStore(subscribePluginStatuses, latestPluginStatuses);
  const statuses = options.plugins === undefined ? seen : options.plugins;
  const [notice, setNotice] = useState<InstalledNotice | null>(null);
  const dismiss = useCallback(() => setNotice(null), []);
  const [pending, setPending] = useState<PendingAction | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const nameRequiredPlugins = (ids: readonly string[] | undefined): Record<string, string> | undefined => {
    if (!ids?.length || !catalog?.plugins) return undefined;
    const byName = new Map(catalog.plugins.map((item) => [item.name, localized(item.displayName, locale, item.name)]));
    const map: Record<string, string> = {};
    for (const id of ids) {
      const title = byName.get(id);
      if (title) map[id] = title;
    }
    return Object.keys(map).length > 0 ? map : undefined;
  };

  const offer = (plugin: MarketCatalogPlugin) => {
    const action = marketActionCandidate(plugin);
    if (!action) return;
    const { candidate, isUpdate } = action;
    setError(null);
    setNotice(null);
    setPending({
      kind: "market",
      name: plugin.name,
      source: plugin.origin?.id,
      title: localized(candidate.confirmation.displayName, locale, "") || localized(plugin.displayName, locale, plugin.name),
      modal: {
        id: plugin.name,
        version: candidate.version,
        kind: isUpdate ? "update" : "install",
        fresh: Boolean(candidate.fresh),
        publisher: plugin.publisher.github,
        firstFromPublisher: catalog ? isFirstFromPublisher(plugin, catalog.plugins) : false,
        confirmation: { ...candidate.confirmation, displayName: candidate.confirmation.displayName || plugin.displayName, description: candidate.confirmation.description || plugin.description },
        icon: plugin.icon ?? null,
        fromVersion: isUpdate ? plugin.installedVersion : null,
        size: candidate.size,
        publishedAt: candidate.publishedAt,
        requiredPluginNames: nameRequiredPlugins(candidate.confirmation.requiredPlugins),
      },
    });
  };

  const offerFile = (inspected: MarketInspectedPackage, base64: string, fileName?: string) => {
    setError(null);
    setPending({
      kind: "file",
      base64,
      title: localized(inspected.confirmation.displayName, locale, inspected.id),
      modal: {
        id: inspected.id,
        version: inspected.version,
        kind: "file",
        confirmation: inspected.confirmation,
        signature: inspected.signature,
        revocation: inspected.revocation ?? null,
        fileName,
        sha256: inspected.sha256,
        manualAllowed: catalog?.manualAllowed ?? false,
        requiredPluginNames: nameRequiredPlugins(inspected.confirmation.requiredPlugins),
      },
    });
  };

  const run = async (action: PendingAction) => {
    if (action.kind === "market") {
      await marketClient.installMarket({
        name: action.name,
        version: action.modal.version,
        ...(action.source ? { source: action.source } : {}),
      });
      return;
    }
    if (!catalog?.manualAllowed) await marketClient.setManualAllowed({ allowed: true });
    await marketClient.installFile({
      base64: action.base64,
      expectedSha256: action.modal.sha256,
    });
  };

  const confirm = (confirmOptions?: { trusted?: boolean }) => {
    if (!pending) return;
    if (pending.kind === "file" && (pending.modal.signature?.blocked || pending.modal.revocation?.level === "disable")) return;
    setBusy(true);
    setError(null);
    void run(pending)
      .then(async () => {
        const trusted = confirmOptions?.trusted === true ? await setPluginTrusted(pending.modal.id, true) : !willInstallRestricted(pending.modal);
        const { id, version, kind, confirmation } = pending.modal;
        setNotice({ id, version, updated: kind === "update", name: pending.title });
        if (trusted && kind !== "update" && showsOnIsland(confirmation.slots)) {
          void requestIslandPluginSpotlight(id).catch((error: unknown) => console.error(`Failed to point out ${id} on the island`, error));
        }
        setPending(null);
        onInstalled?.();
      })
      .catch((failure: unknown) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const setup = notice ? pluginSetupNeed(statuses?.find((plugin) => plugin.id === notice.id), true, locale) : null;
  const toast = notice ? (
    <PluginInstalledToast
      notice={notice}
      setup={setup}
      onDismiss={dismiss}
      onOpenSettings={() => {
        setNotice(null);
        (options.onOpenSettings ?? openSettingsOf)(notice.id);
      }}
    />
  ) : null;

  const confirmModal = pending ? (
    <PluginInstallConfirmModal
      pending={pending.modal}
      busy={busy}
      error={error}
      onConfirm={confirm}
      onCancel={() => {
        if (!busy) setPending(null);
      }}
    />
  ) : null;

  const grantPrompt = notice ? (
    <PluginInstallGrantPrompt
      key={`${notice.id}@${notice.version}`}
      plugin={statuses?.find((plugin) => plugin.id === notice.id)}
      title={notice.name}
      onOpenDetails={() => {
        setNotice(null);
        (options.onOpenDetails ?? openSettingsOf)(notice.id);
      }}
    />
  ) : null;

  const modal = confirmModal || toast ? <>{confirmModal}{toast}{grantPrompt}</> : null;

  return { offer, offerFile, modal, hasPending: pending !== null };
}
