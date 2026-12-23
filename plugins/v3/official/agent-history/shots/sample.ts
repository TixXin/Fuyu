import { DEFAULT_SETTINGS, type HistoryRecord, type HistoryState } from "../src/model.ts";

const NOW = Date.parse("2026-12-17T16:30:00");
const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;

type Row = [provider: string, title: string, cwd: string, ago: number, remote: string | null];

const rows: Row[] = [
  ["claudeCode", "修复登录页验证码输入框", "work/web-app", 1 * HOUR, null],
  ["codex", "Refactor the export pipeline", "work/data-tools", 3 * HOUR, null],
  ["claudeCode", "给设置页加暗色模式", "work/design-system", 5 * HOUR, "build-box"],
  ["antigravity", "Write migration notes", "work/web-app", DAY + 2 * HOUR, null],
  ["codex", "排查 CI 偶发超时", "work/cli", DAY + 6 * HOUR, null],
  ["claudeCode", "Add retry to the upload client", "work/cli", 2 * DAY + 3 * HOUR, null],
];

const MODELS: Record<string, string> = { claudeCode: "Opus 5", codex: "GPT-6" };

const records: HistoryRecord[] = rows.map(([provider, title, cwd, ago, remoteHost], index) => {
  const updatedAt = NOW - ago;
  const date = new Date(updatedAt);
  const day = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  return { day, key: `${provider}:${index}`, provider, sessionId: `s${index}`, title, cwd, phase: "done", model: MODELS[provider] ?? null, remoteHost, firstSeen: updatedAt, updatedAt };
});

const state: HistoryState = { settings: DEFAULT_SETTINGS, settingsLost: false, records, at: NOW };

export default {
  now: NOW,
  host: {
    calls: {
      getState: state,
    },
  },
  shots: [{ slot: "island.page/v1", file: "page.png" }],
};
