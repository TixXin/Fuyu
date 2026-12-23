import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import {
  communityUrl,
  groupsFor,
  isExpired,
  loadCommunityList,
  parseCommunityList,
} from "../../../src/desktop/ui/features/updater/community/communityGroups.ts";

const wechat = { id: "wechat", platform: "wechat", name: { "zh-CN": "用户群", en: "Users" }, qr: "wechat-group.png", expiresAt: "2026-11-25" };

test("the community list in the repo parses and every QR image it names exists", () => {
  const dir = new URL("../../../docs/assets/community/", import.meta.url);
  const groups = parseCommunityList(JSON.parse(readFileSync(new URL("community.json", dir), "utf8")));
  assert.ok(groups && groups.length > 0);
  for (const group of groups) if (group.qr) assert.ok(existsSync(new URL(group.qr, dir)), group.qr);
});

test("a QR code stays valid through its expiry day and is expired the next morning", () => {
  const [group] = parseCommunityList({ version: 1, groups: [wechat] });
  assert.equal(isExpired(group, new Date(2026, 10, 25, 23, 59)), false);
  assert.equal(isExpired(group, new Date(2026, 10, 26, 0, 0)), true);
});

test("entries that cannot be shown safely are dropped instead of breaking the list", () => {
  const groups = parseCommunityList({
    version: 1,
    groups: [
      wechat,
      { ...wechat, id: "escape", qr: "../../secret.png" },
      { ...wechat, id: "http", qr: undefined, link: "http://example.com/join" },
      { ...wechat, id: "script", qr: undefined, link: "javascript:alert(1)" },
      { id: "nameless", platform: "qq", number: "123456" },
      "junk",
    ],
  });
  assert.deepEqual(groups.map((group) => group.id), ["wechat"]);
  assert.equal(parseCommunityList({ version: 2, groups: [wechat] }), null);
});

test("a platform the app does not know yet still shows as other", () => {
  const [group] = parseCommunityList({ version: 1, groups: [{ ...wechat, platform: "line" }] });
  assert.equal(group.platform, "other");
});

test("groups limited to one language only show in that language", () => {
  const groups = parseCommunityList({ version: 1, groups: [wechat, { ...wechat, id: "discord", platform: "discord", locales: ["en"], qr: undefined, link: "https://discord.gg/x" }] });
  assert.deepEqual(groupsFor(groups, "zh-CN").map((group) => group.id), ["wechat"]);
  assert.deepEqual(groupsFor(groups, "en").map((group) => group.id), ["wechat", "discord"]);
});

const LIST = { version: 1, groups: [{ ...wechat, expiresAt: "2099-12-31" }, { ...wechat, id: "old", qr: "old-group.png", expiresAt: "2000-01-01" }] };
const hosts = (urls) => urls.map((url) => new URL(url).hostname);
const github = (url) => ["raw.githubusercontent.com", "api.github.com"].includes(new URL(url).hostname);

test("the list comes from the repository itself, and its images are left to the page", async () => {
  const asked = [];
  const list = await loadCommunityList(async (url) => {
    asked.push(url);
    return Response.json(LIST);
  });
  assert.deepEqual([list.source, list.groups.length, list.images], ["raw", 2, {}]);
  assert.deepEqual(asked, ["https://raw.githubusercontent.com/TixXin/fuyu/main/docs/assets/community/community.json"]);
});

test("when that address cannot be reached, the list and its QR codes come from GitHub's API and never from a mirror", async () => {
  const asked = [];
  const list = await loadCommunityList(async (url, init) => {
    asked.push(url);
    if (!url.startsWith("https://api.github.com/")) throw new Error("offline");
    assert.equal(new Headers(init.headers).get("accept"), "application/vnd.github.raw+json");
    return url.includes("community.json") ? Response.json(LIST) : new Response("png bytes", { headers: { "content-type": "application/vnd.github.raw+json" } });
  });
  assert.equal(list.source, "api");
  assert.deepEqual(Object.keys(list.images), ["wechat-group.png"], "an expired code is not fetched");
  assert.equal(list.images["wechat-group.png"].type, "image/png");
  assert.equal(await list.images["wechat-group.png"].text(), "png bytes");
  assert.equal(asked.length, 3);
  assert.ok(asked.every(github), asked.join("\n"));
});

test("when neither GitHub address answers, the list comes from our website and its QR codes stay with it", async () => {
  const asked = [];
  const list = await loadCommunityList(async (url) => {
    asked.push(url);
    if (github(url)) return new Response("rate limited", { status: 403 });
    return Response.json({ version: 1, groups: [{ ...wechat, qr: "wechat-group-c2f82e08eb76c9e9.png", expiresAt: "2099-12-31" }] });
  });
  assert.deepEqual([list.source, list.images], ["site", {}]);
  assert.deepEqual(hosts(asked), ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"]);
  assert.equal(asked[2], "https://fuyu.tix.xin/lists/community/community.json");
  assert.equal(communityUrl(list.source, list.groups[0].qr), "https://fuyu.tix.xin/lists/community/wechat-group-c2f82e08eb76c9e9.png");
});

test("an address that never answers is left for the next one, one at a time", async () => {
  const asked = [];
  let open = 0;
  const list = await loadCommunityList(async (url, init) => {
    assert.equal(open, 0, "two addresses are never asked at once");
    open += 1;
    asked.push(new URL(url).hostname);
    try {
      if (!github(url)) return Response.json({ version: 1, groups: [{ ...wechat, expiresAt: "2000-01-01" }] });
      return await new Promise((_resolve, reject) => init.signal.addEventListener("abort", () => reject(init.signal.reason)));
    } finally {
      open -= 1;
    }
  }, 20);
  assert.equal(list.source, "site");
  assert.deepEqual(asked, ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"]);
});

test("a QR code that does not arrive leaves the rest of the list usable", async () => {
  const list = await loadCommunityList(async (url) => {
    if (url.startsWith("https://api.github.com/") && url.includes("community.json")) return Response.json(LIST);
    return new Response("rate limited", { status: 403 });
  });
  assert.deepEqual([list.source, list.groups.length, list.images], ["api", 2, {}]);
});

test("when every source fails the list is null", async () => {
  const asked = [];
  const list = await loadCommunityList(async (url) => {
    asked.push(url);
    return new Response("no", { status: github(url) ? 503 : 404 });
  });
  assert.equal(list, null);
  assert.deepEqual(hosts(asked), ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"]);
});
