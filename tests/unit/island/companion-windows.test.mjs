import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { normalizeDesktopWidgetsSettings, requestedMonitorKeys } from "../../../src/desktop/ui/features/desktop-widgets/layout.ts";
import { readSideDocks, sideDockEnabledSides } from "../../../src/desktop/ui/lib/settings/sideDocks.ts";
import { sideDockWindowSize } from "../../../src/desktop/ui/windows/side-dock/dockGeometry.ts";

const cases = JSON.parse(readFileSync(new URL("../../../src/desktop/tauri/src/companion_windows/cases.json", import.meta.url), "utf8"));

const stored = (raw) => (raw === null ? null : JSON.stringify(raw));

test("the page reads the side dock settings the way the kernel opens the docks", () => {
  for (const { name, raw, islandSide, expect } of cases.sideDocks) {
    const settings = readSideDocks(stored(raw));
    const enabled = sideDockEnabledSides(settings, islandSide);
    const dock = (edge) => ({
      enabled: enabled[edge],
      ...sideDockWindowSize(settings, settings[edge].pinned ? "drawer" : "handle"),
      along: settings[edge].along,
    });
    assert.deepEqual({ left: dock("left"), right: dock("right"), hideInFullscreen: settings.hideInFullscreen }, expect, name);
  }
});

test("the page reads the desktop widget settings the way the kernel opens the canvas", () => {
  for (const { name, raw, expect } of cases.desktopWidgets) {
    const settings = normalizeDesktopWidgetsSettings(raw);
    const open = settings.enabled && settings.widgets.length > 0;
    assert.deepEqual({ open, monitorKey: settings.monitorKey, monitorKeys: requestedMonitorKeys(settings) }, expect, name);
  }
});
