import { defineService } from "../define.mjs";

export const marketV1 = defineService("market/v1", {
  methods: {
    catalog: true,
    refresh: true,
    details: true,
    media: true,
    inspectPackage: true,
    installMarket: true,
    installBundle: true,
    installFile: true,
    setManualAllowed: true,
    setEnabled: true,
    uninstall: true,
    dismissAutoUpdated: true,
    setBeta: true,
    errorReports: true,
    setErrorReports: true,
    exportErrorReports: true,
    clearErrorReports: true,
    actionDetails: { timeoutMs: 60_000 },
    installAction: { timeoutMs: 60_000 },
    uninstallAction: true,
    tryPackage: { timeoutMs: 120_000 },
  },
  events: { changed: true, installProgress: true },
});
