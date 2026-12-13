import assert from "node:assert/strict";
import test from "node:test";
import { systemHolidayRegion } from "../../../src/desktop/ui/features/calendar/holidayRegions.ts";

test("the holiday list starts on the region of the system language", () => {
  assert.equal(systemHolidayRegion(["zh-CN", "en-US"]), "cn");
  assert.equal(systemHolidayRegion(["zh-Hans-HK"]), "hk");
  assert.equal(systemHolidayRegion(["zh"]), "cn");
  assert.equal(systemHolidayRegion(["zh-Hant"]), "tw");
  assert.equal(systemHolidayRegion(["en-GB"]), "gb");
  assert.equal(systemHolidayRegion(["pt-BR", "ja-JP"]), "jp");
  assert.equal(systemHolidayRegion([]), "us");
});
