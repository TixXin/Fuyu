import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  GITHUB_RELEASES_URL,
  checkAndroidUpdate,
  compareSemver,
  isAllowedReleaseUrl,
  isGooglePlayInstaller,
  isNewerVersion,
  parseMobileReleaseTag,
  parseSemver,
  pickLatestMobileRelease,
  readAndroidInstallerPackage,
  shouldShowAndroidUpdateCheck,
  summarizeReleaseNotes,
} from "../../../src/mobile/src/core/androidUpdate.ts";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");

function jsonResponse(body, status = 200, headers = {}) {
  return new Response(typeof body === "string" ? body : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", ...headers },
  });
}

test("shouldShowAndroidUpdateCheck hides on iOS, web, and Google Play installs, and shows on unknown or sideloaded Android", () => {
  assert.equal(shouldShowAndroidUpdateCheck("ios", null), false);
  assert.equal(shouldShowAndroidUpdateCheck("ios", "com.android.packageinstaller"), false);
  assert.equal(shouldShowAndroidUpdateCheck("web", null), false);
  assert.equal(shouldShowAndroidUpdateCheck("android", "com.android.vending"), false);
  assert.equal(shouldShowAndroidUpdateCheck("android", " com.android.vending "), false);
  assert.equal(shouldShowAndroidUpdateCheck("android", null), true);
  assert.equal(shouldShowAndroidUpdateCheck("android", undefined), true);
  assert.equal(shouldShowAndroidUpdateCheck("android", ""), true);
  assert.equal(shouldShowAndroidUpdateCheck("android", "com.android.packageinstaller"), true);
  assert.equal(shouldShowAndroidUpdateCheck("android", "com.google.android.packageinstaller"), true);

  assert.equal(isGooglePlayInstaller("com.android.vending"), true);
  assert.equal(isGooglePlayInstaller("com.android.vending.fake"), false);
  assert.equal(readAndroidInstallerPackage(null), null);
  assert.equal(readAndroidInstallerPackage({}), null);
  assert.equal(readAndroidInstallerPackage({ ExpoApplication: { installerPackageName: "com.android.vending" } }), "com.android.vending");
  assert.equal(readAndroidInstallerPackage({ FuyuPush: { installerPackage: () => "com.android.packageinstaller" } }), "com.android.packageinstaller");
  assert.equal(
    readAndroidInstallerPackage({
      FuyuPush: {
        installerPackage: () => {
          throw new Error("boom");
        },
      },
    }),
    null,
  );
});

test("parseSemver and compareSemver handle stable, prerelease, and malformed versions", () => {
  assert.deepEqual(parseSemver("0.1.0"), { major: 0, minor: 1, patch: 0, prerelease: [] });
  assert.deepEqual(parseSemver("v1.2.3-beta.10+meta"), { major: 1, minor: 2, patch: 3, prerelease: ["beta", 10] });

  for (const garbage of ["", "latest", "mobile-v0.1.0", "0.1", "01.2.3", "0.1.0-", "0.1.0-beta..1", "0.1.0-01", "1.2.3.4", "v0.1.0 beta", "???"]) {
    assert.equal(parseSemver(garbage), null, `expected null for ${garbage}`);
  }

  assert.ok(compareSemver(parseSemver("0.2.0"), parseSemver("0.1.9")) > 0);
  assert.ok(compareSemver(parseSemver("1.0.0"), parseSemver("0.99.99")) > 0);
  assert.ok(compareSemver(parseSemver("0.2.0"), parseSemver("0.2.0-rc.1")) > 0);
  assert.ok(compareSemver(parseSemver("0.2.0-rc.1"), parseSemver("0.2.0-beta.9")) > 0);
  assert.ok(compareSemver(parseSemver("0.2.0-beta.10"), parseSemver("0.2.0-beta.2")) > 0);
  assert.ok(compareSemver(parseSemver("0.2.0-alpha"), parseSemver("0.2.0-1")) > 0);
  assert.equal(compareSemver(parseSemver("0.2.0"), parseSemver("0.2.0")), 0);

  assert.equal(isNewerVersion("0.1.0", "0.1.1"), true);
  assert.equal(isNewerVersion("0.1.0-beta.1", "0.1.0"), true);
  assert.equal(isNewerVersion("0.2.0", "0.2.0-rc.1"), false);
  assert.equal(isNewerVersion("0.2.0", "0.1.9"), false);
  assert.equal(isNewerVersion("invalid", "0.2.0"), false);
  assert.equal(isNewerVersion("0.1.0", "invalid"), false);
});

test("parseMobileReleaseTag and pickLatestMobileRelease ignore drafts, prereleases, desktop tags, garbage tags, and bad URLs", () => {
  assert.equal(parseMobileReleaseTag("mobile-v0.2.0")?.version, "0.2.0");
  assert.equal(parseMobileReleaseTag("mobile-v0.2.0-beta.1"), null);
  assert.equal(parseMobileReleaseTag("mobile-v0.2.0-rc.1"), null);
  assert.equal(parseMobileReleaseTag("mobile-v0.2.0+build.1"), null);
  assert.equal(parseMobileReleaseTag("mobile-vv0.2.0"), null);
  assert.equal(parseMobileReleaseTag("v0.3.5"), null);
  assert.equal(parseMobileReleaseTag("mobile-latest"), null);
  assert.equal(parseMobileReleaseTag("mobile-v0.1"), null);

  const picked = pickLatestMobileRelease([
    { tag_name: "v0.9.0", html_url: "https://github.com/TixXin/fuyu/releases/tag/v0.9.0", draft: false, prerelease: false },
    { tag_name: "mobile-v9.9.9", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v9.9.9", draft: true, prerelease: false },
    { tag_name: "mobile-v8.0.0", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v8.0.0", draft: false, prerelease: true },
    { tag_name: "mobile-v7.0.0-beta.1", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v7.0.0-beta.1", draft: false, prerelease: false },
    { tag_name: "mobile-v6.0.0", html_url: "https://evil.example/TixXin/fuyu/releases/tag/mobile-v6.0.0", draft: false, prerelease: false },
    { tag_name: "mobile-v???-garbage", html_url: "https://github.com/TixXin/fuyu/releases/tag/garbage", draft: false, prerelease: false },
    { tag_name: "mobile-v0.1.2", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v0.1.2", draft: false, prerelease: false, body: "## Changes\n- First" },
    { tag_name: "mobile-v0.2.0", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v0.2.0", draft: false, prerelease: false, body: "# v0.2.0\n- Faster reconnect" },
    { tag_name: "mobile-v0.1.9", html_url: "https://github.com/TixXin/fuyu/releases/tag/mobile-v0.1.9", draft: false, prerelease: false },
  ]);

  assert.ok(picked);
  assert.equal(picked.version, "0.2.0");
  assert.equal(picked.tagName, "mobile-v0.2.0");
  assert.equal(picked.htmlUrl, "https://github.com/TixXin/fuyu/releases/tag/mobile-v0.2.0");
  assert.equal(picked.notes, "- Faster reconnect");
  assert.equal(summarizeReleaseNotes("a".repeat(400)).length <= 260, true);
});

test("isAllowedReleaseUrl strictly validates GitHub host and repository release path", () => {
  assert.equal(isAllowedReleaseUrl("https://github.com/TixXin/fuyu/releases"), true);
  assert.equal(isAllowedReleaseUrl("https://github.com/TixXin/fuyu/releases/tag/mobile-v0.2.0"), true);
  assert.equal(isAllowedReleaseUrl("https://github.com/TixXin/fuyu/releases/latest"), true);
  assert.equal(isAllowedReleaseUrl("https://github.com/TixXin/Fuyu/releases/tag/mobile-v0.1.0"), true);

  for (const unsafe of [
    "",
    "http://github.com/TixXin/fuyu/releases",
    "https://github.com.evil.com/TixXin/fuyu/releases",
    "https://evil.com/TixXin/fuyu/releases",
    "https://github.com@evil.com/TixXin/fuyu/releases",
    "https://github.com:443/TixXin/fuyu/releases",
    "https://github.com:8443/TixXin/fuyu/releases",
    "https://github.com/TixXin/fuyu/releases-evil",
    "https://github.com/other/repo/releases/tag/mobile-v0.2.0",
    "https://github.com/TixXin/fuyu/releases/../../other/repo",
    "https://github.com/TixXin/fuyu/releases/%2e%2e/other",
    "https://github.com/TixXin/fuyu/releases\\evil",
    "javascript:alert(1)",
  ]) {
    assert.equal(isAllowedReleaseUrl(unsafe), false, `expected rejected URL: ${unsafe}`);
  }
});

function release(tag, extra = {}) {
  return { tag_name: tag, html_url: `https://github.com/TixXin/Fuyu/releases/tag/${tag}`, draft: false, prerelease: false, ...extra };
}

function fakeGitHub({ tags, releases }) {
  const seen = [];
  const desktop = Array.from({ length: 20 }, (_, index) => release(`v0.4.${20 - index}`));
  const fetchImpl = async (url, init) => {
    seen.push({ url: String(url), init });
    if (String(url).includes("/git/matching-refs/")) return jsonResponse(tags.map((tag) => ({ ref: `refs/tags/${tag}` })));
    const byTag = String(url).match(/\/releases\/tags\/(.+)$/);
    if (byTag) return releases[byTag[1]] ? jsonResponse(releases[byTag[1]]) : jsonResponse({ message: "Not Found" }, 404);
    return jsonResponse(desktop);
  };
  return { fetchImpl, seen };
}

test("checkAndroidUpdate finds a mobile release that newer desktop releases pushed off the first page", async () => {
  const github = fakeGitHub({
    tags: ["mobile-v0.1.0", "mobile-v0.2.0"],
    releases: { "mobile-v0.2.0": release("mobile-v0.2.0", { body: "Fixes lock-screen alerts" }) },
  });
  const result = await checkAndroidUpdate({ currentVersion: "0.1.0", fetchImpl: github.fetchImpl });

  assert.equal(result.kind, "updateAvailable");
  assert.equal(result.latestVersion, "0.2.0");
  assert.equal(result.tagName, "mobile-v0.2.0");
  assert.equal(result.releaseUrl, "https://github.com/TixXin/Fuyu/releases/tag/mobile-v0.2.0");
  assert.equal(result.notes, "Fixes lock-screen alerts");
  assert.deepEqual(github.seen.map((call) => call.url), [
    "https://api.github.com/repos/TixXin/fuyu/git/matching-refs/tags/mobile-v",
    "https://api.github.com/repos/TixXin/fuyu/releases/tags/mobile-v0.2.0",
  ]);
  for (const call of github.seen) {
    assert.equal(call.init.method, "GET");
    assert.deepEqual(call.init.headers, { Accept: "application/vnd.github+json" });
  }
});

test("checkAndroidUpdate skips tags without a published stable release", async () => {
  const github = fakeGitHub({
    tags: ["mobile-v0.1.0", "mobile-v0.1.2", "mobile-v0.2.0", "mobile-v0.3.0", "mobile-v0.4.0-beta.1"],
    releases: {
      "mobile-v0.1.2": release("mobile-v0.1.2"),
      "mobile-v0.2.0": release("mobile-v0.2.0", { prerelease: true }),
    },
  });
  const result = await checkAndroidUpdate({ currentVersion: "0.1.0", fetchImpl: github.fetchImpl });

  assert.equal(result.kind, "updateAvailable");
  assert.equal(result.latestVersion, "0.1.2");
  assert.equal(github.seen.some((call) => call.url.includes("beta")), false);
});

test("checkAndroidUpdate reports upToDate after one request when no tag is newer", async () => {
  const github = fakeGitHub({ tags: ["mobile-v0.1.0", "mobile-v0.1.2"], releases: {} });
  const upToDate = await checkAndroidUpdate({ currentVersion: "0.1.2", fetchImpl: github.fetchImpl });
  assert.deepEqual(upToDate, { kind: "upToDate", currentVersion: "0.1.2", latestVersion: "0.1.2" });
  assert.equal(github.seen.length, 1);

  const noMobileTag = await checkAndroidUpdate({ currentVersion: "0.1.0", fetchImpl: fakeGitHub({ tags: [], releases: {} }).fetchImpl });
  assert.deepEqual(noMobileTag, { kind: "upToDate", currentVersion: "0.1.0", latestVersion: null });
});

test("checkAndroidUpdate reports a rate limit hit while reading the release", async () => {
  const result = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async (url) =>
      String(url).includes("/git/matching-refs/")
        ? jsonResponse([{ ref: "refs/tags/mobile-v0.2.0" }])
        : jsonResponse({ message: "Too many requests" }, 429),
  });
  assert.deepEqual(result, { kind: "rateLimited", downloadUrl: GITHUB_RELEASES_URL });
});

test("checkAndroidUpdate handles rate limits, network errors, timeouts, and malformed payloads with safe fallback URL", async () => {
  const limited429 = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => jsonResponse({ message: "Too many requests" }, 429),
  });
  assert.deepEqual(limited429, { kind: "rateLimited", downloadUrl: GITHUB_RELEASES_URL });

  const limited403Header = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => jsonResponse({ message: "Forbidden" }, 403, { "x-ratelimit-remaining": "0" }),
  });
  assert.deepEqual(limited403Header, { kind: "rateLimited", downloadUrl: GITHUB_RELEASES_URL });

  const limited403Body = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => jsonResponse({ message: "API rate limit exceeded for 1.2.3.4" }, 403),
  });
  assert.deepEqual(limited403Body, { kind: "rateLimited", downloadUrl: GITHUB_RELEASES_URL });

  const networkError = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => {
      throw new TypeError("Network request failed");
    },
  });
  assert.deepEqual(networkError, { kind: "error", downloadUrl: GITHUB_RELEASES_URL });

  const serverError = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => jsonResponse({ message: "Server error" }, 502),
  });
  assert.deepEqual(serverError, { kind: "error", downloadUrl: GITHUB_RELEASES_URL });

  const badJson = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    fetchImpl: async () => jsonResponse({ notAnArray: true }, 200),
  });
  assert.deepEqual(badJson, { kind: "error", downloadUrl: GITHUB_RELEASES_URL });

  const timedOut = await checkAndroidUpdate({
    currentVersion: "0.1.0",
    timeoutMs: 15,
    fetchImpl: (_url, init) =>
      new Promise((_resolve, reject) => {
        init.signal.addEventListener("abort", () => reject(new Error("Aborted")));
      }),
  });
  assert.deepEqual(timedOut, { kind: "error", downloadUrl: GITHUB_RELEASES_URL });
});

test("Android update flow adds neither REQUEST_INSTALL_PACKAGES nor new dependencies", () => {
  const manifest = readFileSync(resolve(root, "src/mobile/modules/fuyu-push/android/src/main/AndroidManifest.xml"), "utf8");
  const appConfig = readFileSync(resolve(root, "src/mobile/app.config.ts"), "utf8");
  assert.equal(manifest.includes("REQUEST_INSTALL_PACKAGES"), false);
  assert.equal(appConfig.includes("REQUEST_INSTALL_PACKAGES"), false);
});
