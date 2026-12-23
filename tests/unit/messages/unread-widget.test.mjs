import assert from "node:assert/strict";
import test from "node:test";
import { unreadRows } from "../../../src/desktop/ui/features/messages/plugin/unreadRows.ts";

test("the big number adds mail to the chats", () => {
  const { rows, total } = unreadRows({ qq: 1, wechat: 2 }, 10);
  assert.equal(total, 13);
  assert.deepEqual(rows.map((row) => [row.key, row.count]), [["qq", 1], ["wechat", 2], ["mail", 10]]);
});

test("the other chat apps share one row that opens the first of them", () => {
  const { rows, total } = unreadRows({ telegram: 3, line: 1 }, 0);
  assert.equal(total, 4);
  assert.deepEqual(rows, [{ source: "telegram", key: "other", count: 4 }]);
  assert.deepEqual(unreadRows({}, 0), { rows: [], total: 0 });
});
