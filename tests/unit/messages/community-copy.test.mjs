import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { parseCommunityList } from "../../../src/desktop/ui/features/updater/community/communityGroups.ts";
import {
  COMMUNITY_COPY_KEY,
  MAX_COPY_IMAGE_CHARS,
  copiedCommunityImage,
  keepCommunityCopy,
  keepCommunityImage,
  keepCommunityList,
  readCommunityCopy,
} from "../../../src/desktop/ui/features/updater/community/communityCopy.ts";

const PNG = "data:image/png;base64,iVBORw0KGgo=";
const list = (expiresAt, extra = []) => ({ version: 1, groups: [{ id: "wechat", platform: "wechat", name: "Users", qr: "wechat-group.png", expiresAt }, ...extra] });
const first = (raw) => parseCommunityList(raw)[0];

beforeEach(() => {
  const items = new Map();
  globalThis.window = { localStorage: { getItem: (key) => items.get(key) ?? null, setItem: (key, value) => items.set(key, String(value)), removeItem: (key) => items.delete(key) } };
});

test("the last list and its QR image come back with the time they were read", () => {
  assert.equal(readCommunityCopy(), null);
  const raw = list("2026-12-30");
  keepCommunityList(raw, 1000);
  keepCommunityImage(first(raw), PNG, 1500);
  assert.deepEqual(readCommunityCopy(), { savedAt: 1000, groups: parseCommunityList(raw) });
  assert.deepEqual(copiedCommunityImage(first(raw)), { data: PNG, savedAt: 1500 });
});

test("an old QR code is never shown under a newer expiry date", () => {
  const old = list("2026-12-24");
  const next = list("2026-12-30");
  keepCommunityList(old, 1000);
  keepCommunityImage(first(old), PNG, 1000);
  assert.equal(copiedCommunityImage(first(next)), null);
  keepCommunityList(next, 2000);
  assert.equal(copiedCommunityImage(first(next)), null);
  keepCommunityImage(first(old), PNG, 2000);
  assert.equal(copiedCommunityImage(first(next)), null);
});

test("a refreshed list keeps the images it still names and drops the others", () => {
  const qq = { id: "qq", platform: "qq", name: "QQ", qr: "qq-group.png" };
  const both = list("2026-12-30", [qq]);
  keepCommunityList(both, 1000);
  for (const group of parseCommunityList(both)) keepCommunityImage(group, PNG, 1000);
  keepCommunityList(list("2026-12-30"), 2000);
  assert.deepEqual(Object.keys(JSON.parse(window.localStorage.getItem(COMMUNITY_COPY_KEY)).images), ["wechat-group.png"]);
});

test("a damaged copy, a page instead of an image and an oversized image are left out", () => {
  const raw = list("2026-12-30");
  keepCommunityList({ version: 2, groups: [] }, 1000);
  assert.equal(readCommunityCopy(), null);
  keepCommunityList(raw, 1000);
  keepCommunityImage(first(raw), "data:text/html;base64,PGh0bWw+", 1000);
  keepCommunityImage(first(raw), `${PNG.slice(0, 22)}${"A".repeat(MAX_COPY_IMAGE_CHARS)}`, 1000);
  assert.equal(copiedCommunityImage(first(raw)), null);
  window.localStorage.setItem(COMMUNITY_COPY_KEY, "{ broken");
  assert.equal(readCommunityCopy(), null);
});

const PNG_BYTES = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const official = (url) => ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"].includes(new URL(url).hostname);

test("a list that was read is kept with its QR images, from the same official address", async () => {
  const old = { id: "old", platform: "wechat", name: "Old", qr: "old-group.png", expiresAt: "2000-01-01" };
  for (const source of ["raw", "site"]) {
    const asked = [];
    const groups = parseCommunityList(list("2099-12-31", [old]));
    await keepCommunityCopy(async (url) => {
      asked.push(url);
      return new Response(PNG_BYTES);
    }, { groups, source, images: {} });
    assert.deepEqual(readCommunityCopy().groups, groups);
    assert.equal(copiedCommunityImage(groups[0]).data, PNG);
    assert.equal(asked.length, 1, "an expired code is not fetched");
    assert.ok(official(asked[0]) && asked[0].endsWith("/community/wechat-group.png"), asked[0]);
  }
});

test("images that came with the list are not asked for again, and a page in place of one keeps the last good image", async () => {
  const groups = parseCommunityList(list("2099-12-31"));
  const never = async (url) => assert.fail(url);
  await keepCommunityCopy(never, { groups, source: "api", images: { "wechat-group.png": new Blob([PNG_BYTES], { type: "image/png" }) } });
  assert.equal(copiedCommunityImage(groups[0]).data, PNG);
  await keepCommunityCopy(async () => new Response("<html>sign in</html>"), { groups, source: "raw", images: {} });
  assert.equal(copiedCommunityImage(groups[0]).data, PNG);
});
