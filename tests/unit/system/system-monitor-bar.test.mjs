import assert from "node:assert/strict";
import { test } from "node:test";
import { DEFAULT_CONFIG, featuresFor } from "../../../plugins/v3/official/system-monitor/src/protocol.ts";
import { formatBarRate } from "../../../plugins/v3/official/system-monitor/src/text.ts";
import { barCells } from "../../../plugins/v3/official/system-monitor/src/ui/barCells.ts";

const KB = 1024;
const MB = 1024 * 1024;

const GB = 1024 * MB;

function gpuReading(used, total, shared = false) {
  const value = { name: "RTX", percent: 2, temperatureC: 35, memoryUsedBytes: used, memoryTotalBytes: total, memoryShared: shared, powerW: 85, engines: [] };
  return { status: "ok", value };
}

function state(config = {}, network = { status: "ok", value: { downBytesPerSec: 1.2 * MB, upBytesPerSec: 35 * KB } }, gpu = { status: "pending" }) {
  return {
    config: { ...DEFAULT_CONFIG, ...config },
    platform: "windows",
    features: featuresFor("windows"),
    sample: {
      takenAt: 0,
      platform: "windows",
      cpuPercent: 12,
      cores: [],
      cpuModel: "",
      memoryUsedBytes: 8 * 1024 * MB,
      memoryTotalBytes: 16 * 1024 * MB,
      memoryPercent: 50,
      uptimeSec: 0,
      hostname: "",
      arch: "x64",
      cpuTemperatureC: { status: "pending" },
      gpu,
      network,
      battery: { status: "pending" },
      programs: { status: "pending" },
    },
    sampling: true,
    updatedAt: 0,
  };
}

const networkCell = (cells) => cells.find((cell) => cell.key === "network");

test("the network cell is off by default and appears after the setting is ticked", () => {
  assert.equal(DEFAULT_CONFIG.barNetwork, false);
  assert.equal(networkCell(barCells(state(), "zh-CN")), undefined);
  const cells = barCells(state({ barNetwork: true }), "zh-CN");
  assert.deepEqual(
    cells.map((cell) => cell.key),
    ["cpu", "memory", "network"],
  );
  const cell = networkCell(cells);
  assert.equal(cell.value, "↓1.2M ↑35K");
  assert.deepEqual(cell.rates, { down: "1.2M", up: "35K" });
  assert.equal(cell.level, "normal");
});

test("the network cell stays hidden until a rate has been read, and when the bar is off", () => {
  for (const network of [{ status: "pending" }, { status: "error", message: "x" }, { status: "unsupported" }]) {
    assert.equal(networkCell(barCells(state({ barNetwork: true }, network), "en")), undefined, network.status);
  }
  assert.deepEqual(barCells(state({ barNetwork: true, showOnBar: false }), "en"), []);
  const unsupported = { ...state({ barNetwork: true }), features: featuresFor("other") };
  assert.equal(networkCell(barCells(unsupported, "en")), undefined);
});

test("the network cell can be the only cell on the bar", () => {
  const cells = barCells(state({ barCpu: false, barMemory: false, barNetwork: true }), "en");
  assert.deepEqual(
    cells.map((cell) => cell.key),
    ["network"],
  );
});

test("hovering the bar shows the full rates in the interface language", () => {
  assert.equal(networkCell(barCells(state({ barNetwork: true }), "zh-CN")).title, "下载 1.2 MB/s · 上传 35.0 KB/s");
  assert.equal(networkCell(barCells(state({ barNetwork: true }), "en")).title, "Download 1.2 MB/s · Upload 35.0 KB/s");
});

test("bar rates switch unit with the speed", () => {
  assert.equal(formatBarRate(0), "0B");
  assert.equal(formatBarRate(Number.NaN), "0B");
  assert.equal(formatBarRate(512), "512B");
  assert.equal(formatBarRate(999), "999B");
  assert.equal(formatBarRate(1000), "1.0K");
  assert.equal(formatBarRate(35 * KB), "35K");
  assert.equal(formatBarRate(999 * KB), "999K");
  assert.equal(formatBarRate(1000 * KB), "1.0M");
  assert.equal(formatBarRate(9.9 * MB), "9.9M");
  assert.equal(formatBarRate(9.96 * MB), "10M");
  assert.equal(formatBarRate(120 * MB), "120M");
  assert.equal(formatBarRate(2.5 * 1024 * MB), "2.5G");
});

test("bar rates never grow past four characters, so the narrow bar does not overflow", () => {
  for (let bytes = 1; bytes < 999 * 1024 ** 4; bytes = Math.ceil(bytes * 1.013)) {
    const text = formatBarRate(bytes);
    assert.ok(text.length <= 4, `${bytes} B/s -> ${text}`);
  }
});

const vramCell = (cells) => cells.find((cell) => cell.key === "vram");

test("the VRAM cell is off by default and shows the used amount with the total on hover", () => {
  assert.equal(DEFAULT_CONFIG.barVram, false);
  assert.equal(vramCell(barCells(state({}, undefined, gpuReading(4.8 * GB, 32 * GB)), "zh-CN")), undefined);
  const zh = vramCell(barCells(state({ barVram: true }, undefined, gpuReading(4.8 * GB, 32 * GB)), "zh-CN"));
  assert.deepEqual([zh.value, zh.label, zh.title, zh.level], ["4.8G", "显存", "显存 4.8 GB / 32.0 GB", "normal"]);
  const full = vramCell(barCells(state({ barVram: true }, undefined, gpuReading(30 * GB, 32 * GB)), "en"));
  assert.deepEqual([full.label, full.level], ["VRAM", "hot"]);
  const noTotal = vramCell(barCells(state({ barVram: true }, undefined, gpuReading(2 * GB, null)), "en"));
  assert.deepEqual([noTotal.title, noTotal.level], ["VRAM 2.0 GB", "normal"]);
  const shared = vramCell(barCells(state({ barVram: true }, undefined, gpuReading(3 * GB, 16 * GB, true)), "zh-CN"));
  assert.deepEqual([shared.label, shared.title], ["GPU", "共享 3.0 GB / 16.0 GB"]);
});

test("the VRAM cell stays hidden until the GPU has been read", () => {
  for (const gpu of [{ status: "pending" }, { status: "absent" }, gpuReading(null, null)]) {
    assert.equal(vramCell(barCells(state({ barVram: true }, undefined, gpu), "en")), undefined);
  }
});
