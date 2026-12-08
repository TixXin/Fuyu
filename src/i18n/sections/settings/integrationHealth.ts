import type { IntegrationHealthStatus } from "../../../lib/integration-health/health.ts";

export type SettingsIntegrationHealthText = {
  status: Record<IntegrationHealthStatus, string>;
  retry: string;
  retrying: string;
  openSettings: string;
  lastSuccess: (time: string) => string;
  neverSynced: string;
  noticeTitle: (name: string) => string;
  noticeBody: (statusLabel: string, failures: number) => string;
};

export const zhCN: SettingsIntegrationHealthText = {
  status: {
    ok: "正常",
    authFailed: "认证失败",
    networkFailed: "网络失败",
    rateLimited: "被限流",
    configError: "配置错误",
  },
  retry: "重试",
  retrying: "重试中…",
  openSettings: "前往设置",
  lastSuccess: (time) => `上次成功 ${time}`,
  neverSynced: "尚未成功同步",
  noticeTitle: (name) => `${name} 同步持续异常`,
  noticeBody: (statusLabel, failures) => `${statusLabel}（已连续失败 ${failures} 次），可在设置页重试或检查配置。`,
};

export const en: SettingsIntegrationHealthText = {
  status: {
    ok: "Healthy",
    authFailed: "Auth failed",
    networkFailed: "Network error",
    rateLimited: "Rate limited",
    configError: "Config error",
  },
  retry: "Retry",
  retrying: "Retrying…",
  openSettings: "Open settings",
  lastSuccess: (time) => `Last succeeded ${time}`,
  neverSynced: "Never synced yet",
  noticeTitle: (name) => `${name} keeps failing`,
  noticeBody: (statusLabel, failures) => `${statusLabel} (${failures} consecutive failures). Retry or check its configuration in Settings.`,
};
