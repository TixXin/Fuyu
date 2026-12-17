import assert from "node:assert/strict";
import { test } from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { linkNoticeEn } from "../../../src/mobile/src/i18n/linkNoticeEn.ts";
import { linkNoticeZh } from "../../../src/mobile/src/i18n/linkNoticeZh.ts";
import { inspectLink, toPunycode } from "../../../src/mobile/src/core/linkTarget.ts";

test("a normal web link shows its real host", () => {
  assert.deepEqual(inspectLink("https://Docs.Example.com/a/b?q=1#x"), { kind: "web", scheme: "https", host: "docs.example.com", unicode: false, url: "https://Docs.Example.com/a/b?q=1#x" });
  assert.equal(inspectLink("http://192.168.1.5:8080/x").host, "192.168.1.5:8080");
  assert.equal(inspectLink("https://[::1]:3000/").host, "[::1]:3000");
  assert.equal(inspectLink("  https://a.com  ").url, "https://a.com");
});

test("international hosts show their punycode form and are flagged", () => {
  const link = inspectLink("https://münchen.de/x");
  assert.equal(link.kind, "web");
  assert.equal(link.host, "xn--mnchen-3ya.de");
  assert.equal(link.unicode, true);
  assert.equal(inspectLink("https://аpple.com").host, "xn--pple-43d.com");
  assert.equal(toPunycode("日本語"), "wgv71a119e");
  assert.equal(inspectLink("https://xn--mnchen-3ya.de").unicode, false);
});

test("links with a username or password are refused", () => {
  assert.deepEqual(inspectLink("https://apple.com@evil.example/x"), { kind: "blocked", reason: "credentials" });
  assert.deepEqual(inspectLink("https://user:pw@evil.example/"), { kind: "blocked", reason: "credentials" });
  assert.deepEqual(inspectLink("https://evil.example/path@apple.com"), { kind: "web", scheme: "https", host: "evil.example", unicode: false, url: "https://evil.example/path@apple.com" });
});

test("other schemes and malformed addresses are refused", () => {
  for (const url of ["javascript:alert(1)", "file:///etc/passwd", "intent://x#Intent;end", "ftp://a.com", "tel:123", "//a.com", "a.com"]) {
    assert.deepEqual(inspectLink(url), { kind: "blocked", reason: "scheme" }, url);
  }
  for (const url of ["https://", "https:///x", "https://a b.com", "https://a.com\\@b.com", "https://a%2ecom/", "https://exa\u0000mple.com", "https://a.com:99999/", "https://:80/", `https://${"a".repeat(300)}.com`, `https://a.com/${"x".repeat(3000)}`, 5, null]) {
    assert.deepEqual(inspectLink(url), { kind: "blocked", reason: "invalid" }, String(url).slice(0, 30));
  }
});

test("a mail link shows the address it will write to", () => {
  assert.deepEqual(inspectLink("mailto:Bob@Example.com?subject=hi"), { kind: "mail", address: "Bob@Example.com" });
  assert.deepEqual(inspectLink("mailto:"), { kind: "blocked", reason: "invalid" });
});

test("link notice copy exists in both languages and shows the host", () => {
  assert.deepEqual(Object.keys(linkNoticeEn).sort(), Object.keys(linkNoticeZh).sort());
  for (const [table, slice] of [[zh, linkNoticeZh], [en, linkNoticeEn]]) for (const key of Object.keys(slice)) assert.equal(table[key], slice[key]);
  assert.match(zh.linkConfirmBody, /\{host\}/);
  assert.match(en.linkConfirmBody, /\{host\}/);
});

test("full-width and ideographic dots split the host the way the browser does", () => {
  for (const raw of ["https://google.com。evil.com/x", "https://google.com．evil.com", "https://google.com｡evil.com", "https://ｇｏｏｇｌｅ.com/"]) {
    const check = inspectLink(raw);
    assert.equal(check.kind, "web", raw);
    assert.equal(check.host, new URL(raw).hostname, raw);
  }
  assert.equal(inspectLink("https://google.com。evil.com").host, "google.com.evil.com");
});

test("a trailing ideographic full stop is just a trailing dot", () => {
  const check = inspectLink("https://example.com。");
  assert.equal(check.kind, "web");
  assert.equal(check.host, new URL("https://example.com。").hostname.replace(/\.$/, ""));
});

test("direction controls and zero width characters are refused anywhere in the address", () => {
  for (const raw of ["https://evil.com/‮moc.elgoog", "https://exa­mple.com", "https://exa​mple.com", "mailto:‮moc.x@a.com", "https://a.com/⁦x"]) {
    assert.deepEqual(inspectLink(raw), { kind: "blocked", reason: "invalid" }, JSON.stringify(raw));
  }
});

test("the full address shows the same host as the real destination, in punycode", () => {
  const check = inspectLink("https://аpple.com/path?q=1#x");
  assert.equal(check.kind, "web");
  assert.equal(check.host, "xn--pple-43d.com");
  assert.equal(check.shown, "https://xn--pple-43d.com/path?q=1#x");
  assert.equal(check.url, "https://аpple.com/path?q=1#x");
  assert.equal(new URL(check.url).hostname, "xn--pple-43d.com");
  assert.equal(inspectLink("http://bücher.de:8080").shown, "http://xn--bcher-kva.de:8080");
});

test("plain ascii links carry no separate display address", () => {
  assert.equal(inspectLink("https://apple.com/x").shown, undefined);
});
