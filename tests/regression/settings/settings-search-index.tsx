import { act } from "react";
import searchIndex from "../../../src/desktop/ui/windows/settings/searchIndex.json";
import whatsNewIndex from "../../../src/desktop/ui/windows/settings/whatsNewIndex.json";
import type { SettingsRowText, SettingsSearchEntry } from "../../../src/desktop/ui/windows/settings/settingsSearch";
import { settingsCategories } from "../../../src/desktop/ui/windows/settings/categories";
import { check, closeSettings, openPage, pagesInUse, query, rowsOnPage, runSearchPage, settled, text, visitPages } from "./settingsSearchPage";

const LONG_FOOTNOTE = 100;
const ROWS_NEED_A_SETTING_ON = new Set(["musicLyricsStyle", "agentRemote"]);

async function collectRows() {
  const rows: ({ page: string } & SettingsRowText)[] = [];
  await visitPages(async (category) => {
    rows.push(...rowsOnPage().map((row) => ({ page: category, ...row })));
    for (const tab of [...document.querySelectorAll<HTMLElement>(".editor-panel [data-search-tab][aria-selected='false']")]) {
      await act(async () => { tab.click(); });
      if (!await settled()) throw new Error(`${category}: the ${text(tab)} tab kept changing`);
      rows.push(...rowsOnPage(".editor-panel [role='tabpanel']").map((row) => ({ page: category, ...row })));
    }
  });
  document.documentElement.dataset.index = JSON.stringify(rows);
  return `PASS collected ${rows.length} rows\nALL PASS`;
}

async function checkIndex() {
  const entries = searchIndex.entries as SettingsSearchEntry[];
  check(entries.length > 50, "The index lists the settings of every page (run pnpm settings:index if it is empty)");
  const missing: string[] = [];
  const rowsByPage = new Map<string, ReturnType<typeof rowsOnPage>>();
  const flatHints: string[] = [];
  check(pagesInUse().length === settingsCategories().length, "No settings page is left out (open this page with ?features=all)");
  await visitPages((category) => {
    check(true, `${category} opens`);
    const rows = rowsOnPage();
    rowsByPage.set(category, rows);
    const known = new Set(entries.filter((entry) => entry.page === category).map((entry) => entry["zh-CN"].title));
    for (const row of rows) if (!known.has(row.title)) missing.push(`${category} › ${row.title}`);
    for (const element of document.querySelectorAll<HTMLElement>(".editor-panel [class*='__hint'], .editor-panel [class*='__intro'], .editor-panel .settings-footnote")) {
      const value = text(element);
      const loose = element.matches(".settings-footnote") ? value.length > LONG_FOOTNOTE : [...element.classList].some((name) => /__(hint|intro)$/.test(name)) && value.length > 0;
      if (loose && element.checkVisibility()) flatHints.push(`${category} › ${value.slice(0, 24)}`);
    }
  });
  localStorage.setItem("fuyu-agent-push", JSON.stringify({ enabled: true, channel: "ccConnect" }));
  await openPage("general");
  await openPage("agentPush");
  const pushTitles = new Set(entries.filter((entry) => entry.page === "agentPush").map((entry) => entry["zh-CN"].title));
  for (const row of rowsOnPage()) if (!pushTitles.has(row.title)) missing.push(`agentPush (cc-connect) › ${row.title}`);
  check(rowsOnPage().some((row) => row.title === "只推标题"), "The cc-connect channel shows its titles-only row");
  localStorage.removeItem("fuyu-agent-push");
  check(missing.length === 0, `Every row the pages show is in searchIndex.json${missing.length ? ` (missing: ${missing.join("; ")}; run pnpm settings:index)` : ""}`);
  check(flatHints.length === 0, `Static explanations sit behind an info icon, not as visible hint/intro text or a footnote over ${LONG_FOOTNOTE} characters (docs/design/settings-row-hints.md)${flatHints.length ? `: ${flatHints.join("; ")}` : ""}`);

  const bare = [...rowsByPage].filter(([page, rows]) => rows.length === 0 && !ROWS_NEED_A_SETTING_ON.has(page) && entries.some((entry) => entry.page === page && entry.os !== "mac")).map(([page]) => page);
  check(bare.length === 0, `Every page with settings in the index showed rows${bare.length ? ` (none on: ${bare.join(", ")})` : ""}`);

  const whatsNewEntries = whatsNewIndex.entries as { page: string; since: string; "zh-CN": { title: string } }[];
  const expectedWhatsNew = entries.filter((entry) => entry.since).map((entry) => `${entry.page}:${entry.since}:${entry["zh-CN"].title}`);
  const actualWhatsNew = whatsNewEntries.map((entry) => `${entry.page}:${entry.since}:${entry["zh-CN"].title}`);
  check(expectedWhatsNew.join("\n") === actualWhatsNew.join("\n"), "whatsNewIndex.json stays in sync with since entries in searchIndex.json");
  check(
    whatsNewEntries.some((entry) => rowsByPage.get(entry.page)?.some((row) => row.title === entry["zh-CN"].title && !row.since)),
    "Auto-detected new settings appear in whatsNewIndex.json without manual since props",
  );
  await closeSettings();
}

await runSearchPage(query.has("collect") ? collectRows : checkIndex);
