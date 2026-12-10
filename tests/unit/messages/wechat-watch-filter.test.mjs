import assert from "node:assert/strict";
import test from "node:test";
import {
  formatWatchContacts,
  normalizeWatchContacts,
  parseWatchContacts,
} from "../../../src/desktop/ui/features/messages/wechat/watchFilter.ts";

test("parseWatchContacts splits newlines and English/Chinese commas, trims, and deduplicates case-insensitively", () => {
  assert.deepEqual(
    parseWatchContacts(" 老板 ,\n产品研发群，Alice、alice\r\n\n  产品研发群 , Bob "),
    ["老板", "产品研发群", "Alice", "Bob"],
  );
  assert.deepEqual(parseWatchContacts("  , ， 、 \r\n "), []);
});

test("formatWatchContacts joins entries one per line", () => {
  assert.equal(formatWatchContacts(["老板", "产品研发群"]), "老板\n产品研发群");
  assert.equal(formatWatchContacts([]), "");
});

test("normalizeWatchContacts tolerates invalid storage shapes and splits legacy comma strings", () => {
  assert.deepEqual(normalizeWatchContacts(null), []);
  assert.deepEqual(normalizeWatchContacts(42), []);
  assert.deepEqual(normalizeWatchContacts("Alice, 研发群"), ["Alice", "研发群"]);
  assert.deepEqual(
    normalizeWatchContacts(["  Alice ", 123, "bob，ALICE", "", "研发群"]),
    ["Alice", "bob", "研发群"],
  );
});
