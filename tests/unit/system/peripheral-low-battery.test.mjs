import assert from "node:assert/strict";
import test from "node:test";
import { lowestBattery } from "../../../src/desktop/ui/features/peripheral-battery/batteryLook.ts";
import {
  DEFAULT_PERIPHERAL_BATTERY_SETTINGS,
  DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  normalizePeripheralBatterySettings,
  normalizePeripheralLowBatteryThreshold,
} from "../../../src/desktop/ui/lib/settings/peripheralBatterySettings.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import {
  PeripheralLowBatteryMonitor,
  rearmBatteryThreshold,
} from "../../../src/desktop/ui/features/peripheral-battery/lowBatteryMonitor.ts";

test("peripheral battery settings normalize threshold to 5-50% in 5% steps with 20% default", () => {
  assert.equal(normalizePeripheralLowBatteryThreshold(undefined), DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD);
  assert.equal(normalizePeripheralLowBatteryThreshold(Number.NaN), 20);
  assert.equal(normalizePeripheralLowBatteryThreshold(0), MIN_PERIPHERAL_LOW_BATTERY_THRESHOLD);
  assert.equal(normalizePeripheralLowBatteryThreshold(3), 5);
  assert.equal(normalizePeripheralLowBatteryThreshold(22), 20);
  assert.equal(normalizePeripheralLowBatteryThreshold(23), 25);
  assert.equal(normalizePeripheralLowBatteryThreshold(80), MAX_PERIPHERAL_LOW_BATTERY_THRESHOLD);

  assert.deepEqual(normalizePeripheralBatterySettings(undefined), DEFAULT_PERIPHERAL_BATTERY_SETTINGS);
  assert.deepEqual(
    normalizePeripheralBatterySettings({ peripheralLowBatteryAlert: false, peripheralLowBatteryThreshold: 37 }),
    { peripheralLowBatteryAlert: false, peripheralLowBatteryThreshold: 35 },
  );

  const normalized = normalizeSettings({ peripheralLowBatteryAlert: false, peripheralLowBatteryThreshold: 45 });
  assert.equal(normalized.peripheralLowBatteryAlert, false);
  assert.equal(normalized.peripheralLowBatteryThreshold, 45);
});

test("low battery monitor triggers once per discharge cycle and suppresses charging devices", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 });

  assert.deepEqual(monitor.ingest([{ id: "mouse", name: "MX Master", battery: 25, charging: false }]), []);
  assert.deepEqual(monitor.ingest([{ id: "mouse", name: "MX Master", battery: 20, charging: false }]), [
    { id: "mouse", name: "MX Master", battery: 20 },
  ]);
  assert.deepEqual(monitor.ingest([{ id: "mouse", name: "MX Master", battery: 19, charging: false }]), []);
  assert.deepEqual(monitor.ingest([{ id: "mouse", name: "MX Master", battery: 10, charging: false }]), []);

  assert.deepEqual(monitor.ingest([{ id: "kbd", name: "MX Keys", battery: 15, charging: true }]), []);
  assert.deepEqual(monitor.ingest([{ id: "kbd", name: "MX Keys", battery: 15, charging: false }]), [
    { id: "kbd", name: "MX Keys", battery: 15 },
  ]);
});

test("hysteresis prevents repeated alerts near threshold and rearms after +10% recovery or charging", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 });
  assert.equal(rearmBatteryThreshold(20), 30);

  assert.equal(monitor.ingest([{ id: "buds", name: "AirPods", battery: 20 }]).length, 1);
  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 25 }]), []);
  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 29 }]), []);
  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 19 }]), []);

  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 30 }]), []);
  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 20 }]), [
    { id: "buds", name: "AirPods", battery: 20 },
  ]);

  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 18, charging: true }]), []);
  assert.deepEqual(monitor.ingest([{ id: "buds", name: "AirPods", battery: 18, charging: false }]), [
    { id: "buds", name: "AirPods", battery: 18 },
  ]);
});

test("a device that runs low while the alert cannot be shown is reported once it can be", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 });

  assert.deepEqual(monitor.setShown(false), []);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 18 }, { id: "k", name: "Keyboard", battery: 15 }]), []);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 17 }, { id: "k", name: "Keyboard", battery: 15, charging: true }]), []);
  assert.deepEqual(monitor.setShown(true), [{ id: "m", name: "Mouse", battery: 17 }]);
  assert.deepEqual(monitor.setShown(false), []);
  assert.deepEqual(monitor.setShown(true), []);
});

test("a device charged while the alert cannot be shown is reported again after the next discharge", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 });

  assert.equal(monitor.ingest([{ id: "m", name: "Mouse", battery: 18 }]).length, 1);
  monitor.setShown(false);
  monitor.ingest([{ id: "m", name: "Mouse", battery: 90 }]);
  monitor.ingest([{ id: "m", name: "Mouse", battery: 12 }]);
  assert.deepEqual(monitor.setShown(true), [{ id: "m", name: "Mouse", battery: 12 }]);
});

test("changing threshold takes effect immediately for both triggering and rearming", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 });

  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 28 }]), []);
  assert.deepEqual(monitor.setPolicy({ enabled: true, threshold: 30 }), [
    { id: "m", name: "Mouse", battery: 28 },
  ]);

  assert.deepEqual(monitor.setPolicy({ enabled: true, threshold: 15 }), []);
  assert.equal(monitor.warnedIds.has("m"), false);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 15 }]), [
    { id: "m", name: "Mouse", battery: 15 },
  ]);
});

test("re-enabling low battery alert ignores stale snapshots until a fresh reading arrives", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 }, 0);

  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 15 }], 1), [
    { id: "m", name: "Mouse", battery: 15 },
  ]);

  assert.deepEqual(monitor.setPolicy({ enabled: false, threshold: 20 }, 1), []);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 12 }], 2), []);

  assert.deepEqual(monitor.setPolicy({ enabled: true, threshold: 20 }, 2), []);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 15 }], 2), []);
  assert.deepEqual(monitor.setPolicy({ enabled: true, threshold: 50 }), []);

  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 80 }], 3), []);
  assert.deepEqual(monitor.ingest([{ id: "m", name: "Mouse", battery: 45 }], 4), [
    { id: "m", name: "Mouse", battery: 45 },
  ]);
});

test("a device whose alert was still waiting when the island hid is announced once it shows again", () => {
  const monitor = new PeripheralLowBatteryMonitor({ enabled: true, threshold: 20 }, 0);
  const mouse = { id: "m", name: "Mouse", battery: 15 };
  const keyboard = { id: "k", name: "Keyboard", battery: 12 };
  assert.deepEqual(monitor.ingest([mouse, keyboard], 1), [mouse, keyboard]);
  assert.deepEqual(monitor.setShown(false, ["k"]), []);
  assert.deepEqual(monitor.setShown(true), [keyboard]);
  assert.deepEqual(monitor.setShown(false, []), []);
  assert.deepEqual(monitor.setShown(true), []);
});

test("the collapsed island leaves out a device that has not answered for an hour", () => {
  const off = { id: "slot-1", name: "MX Master 3S", kind: "mouse", battery: 8, lastSeenMinutes: 60 };
  const dozing = { id: "slot-2", name: "MX Keys", kind: "keyboard", battery: 40, lastSeenMinutes: 55 };
  const awake = { id: "bt", name: "WH-1000XM5", kind: "headphones", battery: 72 };
  assert.equal(lowestBattery([off, dozing, awake]), dozing);
  assert.equal(lowestBattery([off, awake]), awake);
  assert.equal(lowestBattery([off]), null);
});
