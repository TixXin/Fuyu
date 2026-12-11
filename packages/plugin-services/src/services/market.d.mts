import type { ServiceDefinition } from "../define.mjs";
import type { ActionSummaryInfo } from "./actions.mjs";

export type MarketLocalizedText = {
  "zh-CN": string;
  en: string;
};

export type MarketTrustChange = "unendorsed-key" | "endorsed-key" | "repo-changed";

export type PluginInstallConfirmation = {
  unreviewed: boolean;
  official?: boolean;
  displayName?: MarketLocalizedText | string;
  description?: MarketLocalizedText | string;
  network: string[];
  nodeApis: string[];
  inject?: { required: string[]; optional: string[] };
  permissions?: string[];
  provides: string[];
  replaces: string[];
  slots: string[];
  trustChange?: MarketTrustChange;
  requiredPlugins?: string[];
};

export type MarketCapabilitySet = {
  nodeApis: string[];
  network: string[];
  replaces: string[];
};

export type MarketAutoUpdateHeld = {
  version: string;
  reason: "new-capabilities";
  newCapabilities: MarketCapabilitySet;
};

export type MarketVersionCandidate = {
  version: string;
  sha256: string;
  size: number;
  publishedAt: string;
  fresh?: boolean;
  cooled?: boolean;
  warned?: boolean;
  urgent?: boolean;
  trustChange?: MarketTrustChange;
  newCapabilities?: MarketCapabilitySet;
  confirmation: PluginInstallConfirmation;
};

export type MarketRevocation = {
  level: "disable" | "warn";
  reasons: MarketLocalizedText[];
};

export type MarketPluginKind = "island" | "desktop-widget" | "hybrid";

export type MarketCurationTier = "official" | "recommended" | "verified" | "community";

export type MarketPluginCuration = {
  tier: MarketCurationTier;
  reviewedBy?: string;
  reviewedAt?: string;
  note?: MarketLocalizedText;
};

export type MarketPluginStats = {
  installs?: number;
};

export type MarketDesktopWidgetsMeta = {
  defaultSize?: "s" | "m" | "l" | "w" | "xl";
  resizable?: boolean;
  supportsFrameless?: boolean;
  lockChrome?: boolean;
};

export type MarketCatalogPlugin = {
  name: string;
  official: boolean;
  kind?: MarketPluginKind;
  slots?: string[];
  desktopWidgets?: MarketDesktopWidgetsMeta | null;
  curation?: MarketPluginCuration | null;
  stats?: MarketPluginStats | null;
  beta?: { subscribed: boolean; available: string | null };
  publisher: { github: string; official: boolean };
  displayName: MarketLocalizedText;
  description: MarketLocalizedText;
  categories: string[];
  keywords?: string[];
  icon?: string | null;
  screenshots?: MarketPluginScreenshot[];
  firstPublishedAt?: string | null;
  installedVersion: string | null;
  enabled: boolean;
  source: "market" | "manual" | null;
  revoked: boolean;
  revocation?: MarketRevocation | null;
  blocked?: { reason: "engines" | "platform"; range?: string } | null;
  install: MarketVersionCandidate | null;
  manual: MarketVersionCandidate | null;
  autoUpdate: MarketVersionCandidate | null;
  autoUpdateHeld?: MarketAutoUpdateHeld | null;
};

export type InstalledPluginReach = {
  slots: string[];
  services: string[];
  config: boolean;
};

export type MarketPackageSignatureStatus = "verified-market" | "verified-author" | "missing" | "mismatch";

export type MarketPackageSignature = {
  status: MarketPackageSignatureStatus;
  role: "market" | "author" | null;
  keyId: string | null;
  officialScope: boolean;
  blocked: boolean;
  problems: string[];
};

export type InstalledPluginSignature = {
  status: "verified-market" | "verified-author" | "unverified";
  role?: "market" | "author" | null;
  keyId?: string | null;
  reason?: "missing" | "mismatch" | null;
};

export type InstalledMarketPlugin = {
  id: string;
  version: string;
  source: "market" | "manual";
  enabled: boolean;
  revocation?: MarketRevocation | null;
  displayName?: MarketLocalizedText | string;
  description?: MarketLocalizedText | string;
  icon?: string;
  reach?: InstalledPluginReach;
  signature?: InstalledPluginSignature | null;
};

export type MarketRevocationWarning = "network" | "bad-signature" | "bad-trust" | "invalid" | "older-serial" | "expired" | "behind";

export type MarketDownloadSource = {
  name: string;
  at: number;
};

export type MarketAutoUpdatedPlugin = {
  name: string;
  displayName?: Record<string, string>;
  from: string;
  to: string;
};

export type MarketAutoUpdated = {
  at: number;
  plugins: MarketAutoUpdatedPlugin[];
};

export type MarketBundleMember = {
  name: string;
  state: "installed" | "disabled" | "available" | "unavailable";
  reason?: "missing" | "revoked" | "engines" | "platform" | "warned" | "other";
};

export type MarketCatalogBundle = {
  id: string;
  displayName: MarketLocalizedText;
  description: MarketLocalizedText;
  onboarding: boolean;
  members: MarketBundleMember[];
};

export type MarketBundleInstallResult = {
  id: string;
  installed: { name: string; version: string }[];
  failed: { name: string; code: string; message: string }[];
};

export type MarketActionRisk = "none" | "low" | "medium" | "high";

export type MarketCatalogAction = {
  id: string;
  official: boolean;
  publisher: { github: string; official: boolean };
  title: MarketLocalizedText;
  description: MarketLocalizedText;
  icon: string | null;
  keywords: string[];
  platforms: ("windows" | "macos")[] | null;
  risk: MarketActionRisk;
  firstPublishedAt: string | null;
  latestVersion: string;
  /** `market` when the file on this computer is one of the listed versions byte for byte, `other` for an action with the same id from elsewhere (imported, or changed). */
  installed: "market" | "other" | null;
  installedVersion: string | null;
  enabled: boolean;
  /** The version to install, or to update to when one is installed; `null` when there is none for this computer. */
  candidate: { version: string; risk: MarketActionRisk; publishedAt: string; fresh: boolean; warned: boolean; urgent: boolean } | null;
  blocked: { reason: "engines" | "platform"; range?: string } | null;
  revoked: MarketRevocation | null;
};

export type MarketActionDetails = MarketCatalogAction & {
  /** The version whose file is shown: the candidate, else the installed one, else the newest. */
  version: string;
  doc: Record<string, unknown>;
  summary: ActionSummaryInfo;
  warnings: { path: string; message: string }[];
  versions: { version: string; publishedAt: string; risk: MarketActionRisk; urgent: boolean }[];
};

export type MarketCatalogSnapshot = {
  plugins: MarketCatalogPlugin[];
  bundles?: MarketCatalogBundle[];
  /** Actions listed in the market (E84.6); missing from older hosts. */
  actions?: MarketCatalogAction[];
  /** `false` while the actions built-in is off: installed states are then unknown and installing fails. */
  actionsAvailable?: boolean;
  installed: InstalledMarketPlugin[];
  marketSince?: string | null;
  updatedAt: number | null;
  manualAllowed: boolean;
  error: string | null;
  revocationWarning?: MarketRevocationWarning | null;
  lastSource?: MarketDownloadSource | null;
  autoUpdated?: MarketAutoUpdated | null;
};

export type MarketInspectedPackage = {
  id: string;
  version: string;
  sha256: string;
  signature?: MarketPackageSignature;
  confirmation: PluginInstallConfirmation;
};

export type MarketInstallResult = {
  id: string;
  version: string;
  source: "market" | "manual";
  sha256: string;
  signature?: MarketPackageSignature;
  confirmation: PluginInstallConfirmation;
};

export type MarketPluginScreenshot = {
  url: string;
  caption?: Record<string, string>;
};

export type MarketPluginCommand = {
  id: string;
  title: Record<string, string>;
  keybinding?: string;
};

export type MarketPluginVersionSummary = {
  version: string;
  publishedAt?: string | null;
  size?: number | null;
  reviewed?: boolean;
  urgent?: boolean;
  prerelease?: boolean;
  enginesFuyu?: string | null;
};

export type MarketPluginDetails = {
  name: string;
  displayName?: Record<string, string>;
  description?: Record<string, string>;
  official: boolean;
  publisherName?: string;
  author?: string | null;
  license?: string | null;
  homepage?: string | null;
  repository?: string | null;
  bugs?: string | null;
  funding?: string | null;
  keywords: string[];
  categories: string[];
  platforms: string[];
  preview: boolean;
  likes: number | null;
  installedVersion: string | null;
  latestVersion: string | null;
  readme: string | null;
  changelog: string | null;
  screenshots: MarketPluginScreenshot[];
  try: boolean;
  commands: MarketPluginCommand[];
  slots: string[];
  provides: string[];
  replaces: string[];
  network: string[];
  nodeApis: string[];
  inject?: { required: string[]; optional: string[] };
  permissions?: string[];
  requires: Record<string, string>;
  versions: MarketPluginVersionSummary[];
};

export type MarketTryPackage = {
  id: string;
  version: string;
};

export type MarketMedia = {
  url: string;
  data: string | null;
};

export type MarketErrorReports = {
  enabled: boolean;
  endpoint: string;
  count: number;
  lastAt: string | null;
};

export type MarketMethods = {
  catalog(): MarketCatalogSnapshot;
  refresh(): MarketCatalogSnapshot;
  details(params: { name: string; locale?: string }): MarketPluginDetails;
  media(params: { url: string }): MarketMedia;
  inspectPackage(params: { base64: string }): MarketInspectedPackage;
  installMarket(params: { name: string; version?: string }): MarketInstallResult;
  installBundle(params: { id: string }): MarketBundleInstallResult;
  installFile(params: { base64: string; expectedSha256?: string }): MarketInstallResult;
  setManualAllowed(params: { allowed: boolean }): { manualAllowed: boolean };
  setEnabled(params: { id: string; enabled: boolean }): { id: string; enabled: boolean };
  uninstall(params: { id: string; removeData?: boolean }): { id: string; removed: true };
  dismissAutoUpdated(params: { at: number }): { dismissed: true };
  setBeta(params: { name: string; enabled: boolean }): { name: string; enabled: boolean };
  errorReports(): MarketErrorReports;
  setErrorReports(params: { enabled?: boolean; endpoint?: string }): MarketErrorReports;
  exportErrorReports(): { text: string; count: number };
  clearErrorReports(): MarketErrorReports;
  actionDetails(params: { id: string; version?: string }): MarketActionDetails;
  installAction(params: { id: string; version?: string }): { id: string; version: string; summary: ActionSummaryInfo };
  uninstallAction(params: { id: string }): { id: string; removed: boolean };
  tryPackage(params: { name: string; version?: string }): MarketTryPackage | null;
};

export type MarketInstallPhase = "download" | "install" | "start";

export type MarketInstallProgress = {
  name: string;
  plugin: string;
  version: string;
  step: number;
  steps: number;
  phase: MarketInstallPhase;
  received: number;
  total: number | null;
};

export type MarketEvents = {
  changed: {};
  /** @since 0.3.16 */
  installProgress: MarketInstallProgress;
};

/** @since 0.3.11 */
export const marketV1: ServiceDefinition<MarketMethods, MarketEvents, {}>;
