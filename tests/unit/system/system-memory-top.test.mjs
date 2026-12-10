import assert from "node:assert/strict";
import test from "node:test";
import { formatMemoryBytes } from "../../../src/desktop/ui/features/system-widgets/memoryFormat.ts";

const MB = 1024 * 1024;
const GB = 1024 * MB;

test("formatMemoryBytes formats MB and GB cleanly and guards invalid numbers", () => {
  assert.equal(formatMemoryBytes(0), "0 MB");
  assert.equal(formatMemoryBytes(-10), "0 MB");
  assert.equal(formatMemoryBytes(Number.NaN), "0 MB");
  assert.equal(formatMemoryBytes(512 * 1024), "1 MB");
  assert.equal(formatMemoryBytes(420 * MB), "420 MB");
  assert.equal(formatMemoryBytes(1.75 * GB), "1.75 GB");
  assert.equal(formatMemoryBytes(12.34 * GB), "12.3 GB");
});
