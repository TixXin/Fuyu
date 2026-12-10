import test from "node:test";
import assert from "node:assert/strict";
import {
  defaultAudioOutput,
  markDefaultAudioOutput,
  normalizeAudioOutputs,
  orderAudioOutputs,
  shortOutputName,
} from "../../../src/desktop/ui/lib/audio-outputs/model.ts";

test("normalizeAudioOutputs filters invalid entries, deduplicates ids, and sorts default first", () => {
  assert.deepEqual(normalizeAudioOutputs(null), []);
  assert.deepEqual(normalizeAudioOutputs("bad"), []);
  const devices = normalizeAudioOutputs([
    { id: "spk", name: "Speakers", kind: "speaker", isDefault: false },
    { id: "  ", name: "Blank", kind: "speaker", isDefault: false },
    { id: "bt", name: "AirPods Pro", kind: "bluetooth", isDefault: true },
    { id: "bt", name: "Duplicate", kind: "speaker", isDefault: false },
    { id: "dac", name: "", kind: "unknown-kind", isDefault: false },
  ]);
  assert.deepEqual(devices, [
    { id: "bt", name: "AirPods Pro", kind: "bluetooth", isDefault: true },
    { id: "dac", name: "dac", kind: "other", isDefault: false },
    { id: "spk", name: "Speakers", kind: "speaker", isDefault: false },
  ]);
});

test("defaultAudioOutput and markDefaultAudioOutput track active output cleanly", () => {
  const ordered = orderAudioOutputs([
    { id: "2", name: "USB DAC", kind: "usb", isDefault: false },
    { id: "1", name: "Studio Headphones", kind: "headphones", isDefault: true },
  ]);
  assert.equal(defaultAudioOutput(ordered)?.id, "1");
  assert.equal(defaultAudioOutput([]), null);

  const switched = markDefaultAudioOutput(ordered, "2");
  assert.equal(defaultAudioOutput(switched)?.id, "2");
  assert.equal(switched.find((d) => d.id === "1")?.isDefault, false);

  const unchanged = markDefaultAudioOutput(ordered, "missing");
  assert.deepEqual(unchanged, ordered);
});

test("shortOutputName trims and truncates long device names", () => {
  assert.equal(shortOutputName("  AirPods Pro  ", 20), "AirPods Pro");
  assert.equal(shortOutputName("Realtek High Definition Audio Speakers", 16), "Realtek High De…");
});
