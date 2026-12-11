import { createErrorReports } from "./errorReports.mjs";
import { marketError, readInstalledPackages } from "./marketStore.mjs";

export function createErrorReportMethods({ dataDir, pluginsDir, appVersion, platform, fetchImpl, now }) {
  const reports = createErrorReports({
    dataDir,
    hostVersion: appVersion,
    platform,
    fetchImpl,
    now,
    versionOf: (id) => readInstalledPackages(pluginsDir).find((item) => item.id === id)?.version ?? null,
  });
  return {
    recordFault: (plugin, error) => {
      try {
        return reports.record(plugin, error);
      } catch {
        return false;
      }
    },
    methods: {
      errorReports: async () => reports.status(),
      setErrorReports: async (params) => {
        try {
          return reports.configure(params);
        } catch (error) {
          throw marketError("bad-params", error.message);
        }
      },
      exportErrorReports: async () => reports.export(),
      clearErrorReports: async () => reports.clear(),
    },
  };
}
