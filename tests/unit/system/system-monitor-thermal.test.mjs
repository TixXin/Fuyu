import assert from "node:assert/strict";
import { test } from "node:test";
import { parseCpuSensor, parseThermal } from "../../../plugins/v3/official/system-monitor/src/host/win/parse.ts";
import { createWindowsSource } from "../../../plugins/v3/official/system-monitor/src/host/win/source.ts";
import {
  FIXED_ZONE_LOAD_SPREAD,
  FIXED_ZONE_MS,
  ThermalZoneGuard,
} from "../../../plugins/v3/official/system-monitor/src/host/win/thermalZone.ts";
import { HELPER_SCRIPT } from "../../../plugins/v3/official/system-monitor/src/host/win/helperScript.ts";

const FAKE_ZONE = { values: [3012], sensor: null };

function windowsSource(replies, store) {
  const clock = { now: 1_000_000 };
  const queue = [...replies];
  const helper = { request: async () => (queue.length > 1 ? queue.shift() : queue[0]) };
  const exec = { run: async () => "", spawn: () => null };
  const source = createWindowsSource({ exec, helper, now: () => clock.now, cores: () => 8, zoneStore: store });
  return { source, clock };
}

function memoryStore(initial = null) {
  const store = { value: initial, saves: [], load: () => store.value, save: (value) => { store.value = value; store.saves.push(value); } };
  return store;
}

test("helper reads a LibreHardwareMonitor / OpenHardwareMonitor CPU sensor before the ACPI zone", () => {
  assert.match(HELPER_SCRIPT, /root\/LibreHardwareMonitor/);
  assert.match(HELPER_SCRIPT, /root\/OpenHardwareMonitor/);
  assert.match(HELPER_SCRIPT, /\$script:SensorRetryAt = \(Get-Date\)\.AddMinutes\(5\)/);
  assert.equal(parseCpuSensor({ values: [], sensor: 61.375 }), 61.4);
  assert.equal(parseCpuSensor({ values: [3012], sensor: null }), null);
  assert.equal(parseCpuSensor({ sensor: 0 }), null);
  assert.equal(parseCpuSensor({ sensor: 250 }), null);
  assert.equal(parseThermal(FAKE_ZONE), 28.1);
});

test("a sensor reading wins over the zone and is never hidden", async () => {
  const { source, clock } = windowsSource([{ values: [3012], sensor: 47.5 }], memoryStore());
  for (let i = 0; i < 400; i += 1) {
    clock.now += 2000;
    assert.deepEqual(await source.cpuTemperature(i % 2 ? 5 : 90), { status: "ok", value: 47.5 });
  }
});

test("a zone stuck at one value while the CPU load swings is hidden as a motherboard placeholder", async () => {
  const store = memoryStore();
  const { source, clock } = windowsSource([FAKE_ZONE], store);
  assert.deepEqual(await source.cpuTemperature(5), { status: "ok", value: 28.1 });
  clock.now += FIXED_ZONE_MS - 1;
  assert.deepEqual(await source.cpuTemperature(5 + FIXED_ZONE_LOAD_SPREAD), { status: "ok", value: 28.1 });
  clock.now += 1;
  assert.deepEqual(await source.cpuTemperature(10), { status: "absent" });
  assert.deepEqual(store.saves, [28.1]);
});

test("a zone that stays put only because the load is flat keeps showing", () => {
  const guard = new ThermalZoneGuard();
  assert.equal(guard.live(41.2, 3, 0), true);
  assert.equal(guard.live(41.2, 3 + FIXED_ZONE_LOAD_SPREAD - 1, FIXED_ZONE_MS * 3), true);
});

test("a remembered placeholder is hidden from the first read after a restart, and forgotten once the zone moves", () => {
  const store = memoryStore(28);
  const guard = new ThermalZoneGuard(store);
  assert.equal(guard.live(28, 5, 0), false);
  assert.equal(guard.live(28, 80, 1000), false);
  assert.equal(guard.live(29.5, 80, 2000), true);
  assert.equal(store.value, null);
  assert.equal(guard.live(28, 80, 3000), true);
});
