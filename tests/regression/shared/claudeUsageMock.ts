type ErrorKind = "noCredentials" | "network";

const live = () => ({
  updatedAt: Date.now(),
  plan: null,
  fiveHour: { name: "", used: 42, resetsAt: Date.now() + 2 * 3_600_000 + 1_800_000 },
  sevenDay: { name: "", used: 16, resetsAt: Date.now() + 5 * 86_400_000 + 1_800_000 },
  models: [{ name: "Opus", used: 63, resetsAt: Date.now() + 5 * 86_400_000 + 1_800_000 }],
});

export const claudeUsageState: { hooks: "notInstalled" | "current"; error: ErrorKind | null } = { hooks: "notInstalled", error: null };

export function claudeUsageMock() {
  const { error } = claudeUsageState;
  return error ? { updatedAt: null, plan: null, fiveHour: null, sevenDay: null, models: [], source: "hud", error: { kind: error, message: "" } } : live();
}
