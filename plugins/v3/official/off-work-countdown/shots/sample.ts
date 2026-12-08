import { DEFAULT_SETTINGS, type OffWorkSnapshot } from "../src/model.ts";

const NOW = Date.parse("2026-11-19T15:24:18");

const state: OffWorkSnapshot = {
  settings: {
    ...DEFAULT_SETTINGS,
    paydayEnabled: true,
    paydayDay: 25,
    showEarnings: true,
    monthlySalary: 15000,
    barStyle: "label",
    showSeconds: true,
  },
  holidays: {},
  holidaySync: { status: "ready", years: [2026], source: "jsdelivr", updatedAt: NOW, error: null },
  at: NOW,
};

export default {
  now: NOW,
  host: {
    calls: {
      "off-work:get": state,
    },
  },
  shots: [
    { slot: "island.page/v1", file: "page.png" },
    { slot: "island.collapsed/v1", file: "bar.png" },
  ],
};
