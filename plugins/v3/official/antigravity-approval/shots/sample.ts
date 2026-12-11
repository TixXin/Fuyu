import { DEFAULT_CONFIG, type ApprovalState } from "../src/model.ts";

const NOW = Date.parse("2026-12-10T10:24:00");

const state: ApprovalState = {
  config: { ...DEFAULT_CONFIG, mode: "triage", allowPrefixes: ["pnpm test", "make check"], allowCloudAi: true },
  ai: { ready: true, local: false },
  installed: true,
  problem: null,
  recent: [
    { at: NOW - 40_000, command: "pnpm install --frozen-lockfile", verdict: "allow" },
    { at: NOW - 70_000, command: "pnpm build", verdict: "low" },
    { at: NOW - 95_000, command: "git status --short", verdict: "skipped" },
    { at: NOW - 180_000, command: "rm -rf dist build", verdict: "deny" },
    { at: NOW - 420_000, command: "npx prisma migrate reset", verdict: "ask" },
  ],
  updatedAt: NOW,
};

export default {
  now: NOW,
  host: {
    calls: {
      state,
    },
  },
  shots: [{ slot: "settings.section/v1", file: "settings.png" }],
};
