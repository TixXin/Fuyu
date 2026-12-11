import type { PluginMarketSurface } from "../../i18n/sections/settings/pluginMarket";
import { takePendingPluginPackage } from "../../features/plugin-kernel/api";

export interface OpenedPluginPackage {
  seq: number;
  fileName: string;
  base64: string;
}

export type PluginDetailTab = "overview" | "settings" | "commands" | "activity" | "diagnosis";

export interface PluginDetailRequest {
  id: string;
  tab: PluginDetailTab;
}

export interface MarketViewRequest {
  detail?: string;
  query?: string;
  category?: string;
  surface?: PluginMarketSurface;
  bundle?: string;
  bundles?: string[];
}

type PendingResult = { pkg: OpenedPluginPackage | null; error: string | null };

let bufferedPackage: OpenedPluginPackage | null = null;
let inFlightPackage: Promise<PendingResult> | null = null;
let nextPackageSeq = 0;
let detailRequest: PluginDetailRequest | null = null;
const detailListeners = new Set<() => void>();
let marketRequest: MarketViewRequest | null = null;
const marketListeners = new Set<() => void>();

export function offerPluginPackage(fileName: string, base64: string): OpenedPluginPackage {
  nextPackageSeq += 1;
  bufferedPackage = { seq: nextPackageSeq, fileName, base64 };
  return bufferedPackage;
}

export function consumeBufferedPackage(seq: number) {
  if (bufferedPackage?.seq === seq) bufferedPackage = null;
}

export function pullPendingPackage(formatError: (error: unknown) => string): Promise<PendingResult> {
  if (inFlightPackage) return inFlightPackage;
  inFlightPackage = takePendingPluginPackage()
    .then((taken) => {
      if (taken) offerPluginPackage(taken.fileName, taken.base64);
      return { pkg: bufferedPackage, error: null };
    })
    .catch((failure: unknown) => ({ pkg: null, error: formatError(failure) }))
    .finally(() => {
      inFlightPackage = null;
    });
  return inFlightPackage;
}

export function requestPluginDetail(id: string, tab: PluginDetailTab = "overview") {
  detailRequest = { id, tab };
  for (const listener of detailListeners) listener();
}

export function onPluginDetailRequest(listener: () => void): () => void {
  detailListeners.add(listener);
  return () => detailListeners.delete(listener);
}

export function takePluginDetailRequest(): PluginDetailRequest | null {
  const request = detailRequest;
  detailRequest = null;
  return request;
}

export function requestMarketView(request: MarketViewRequest) {
  marketRequest = request;
  for (const listener of [...marketListeners]) listener();
}

export function onMarketViewRequest(listener: () => void): () => void {
  marketListeners.add(listener);
  return () => marketListeners.delete(listener);
}

export function takeMarketViewRequest(): MarketViewRequest | null {
  const request = marketRequest;
  marketRequest = null;
  return request;
}
