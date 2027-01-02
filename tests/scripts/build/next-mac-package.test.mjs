import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { contentProblems, expected, found } from "../../../src/fuyu/app/packaging/mac/contents.mjs";
import { finishProblem, finishSteps } from "../../../src/fuyu/app/packaging/mac/finish.mjs";
import { entitlements, IDENTITIES, infoPlist, places, texts, toPlist, toStrings } from "../../../src/fuyu/app/packaging/mac/identity.mjs";
import { IDENTITIES as ON_WINDOWS } from "../../../src/fuyu/app/packaging/windows/identity.mjs";

const BUNDLED = JSON.parse(readFileSync(new URL("../../../src/fuyu/app/packaging/bundled.json", import.meta.url), "utf8")).plugins;
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const { dev, next, release } = IDENTITIES;
const onMac = process.platform === "darwin" && process.arch === "arm64";
const KEY = { APPLE_API_KEY_PATH: "/keys/AuthKey_ABC.p8", APPLE_API_KEY: "ABC", APPLE_API_ISSUER: "69a6de70-03db-47e3-e053-5b8c7c11a4d1" };

const REASONS = [
  "NSAppleEventsUsageDescription",
  "NSDesktopFolderUsageDescription",
  "NSDocumentsFolderUsageDescription",
  "NSDownloadsFolderUsageDescription",
  "NSLocalNetworkUsageDescription",
  "NSMicrophoneUsageDescription",
];

const COMMON = [
  "CFBundleDevelopmentRegion",
  "CFBundleDisplayName",
  "CFBundleDocumentTypes",
  "CFBundleExecutable",
  "CFBundleIconFile",
  "CFBundleIdentifier",
  "CFBundleInfoDictionaryVersion",
  "CFBundleLocalizations",
  "CFBundleName",
  "CFBundlePackageType",
  "CFBundleShortVersionString",
  "CFBundleVersion",
  "LSHasLocalizedDisplayName",
  "LSMinimumSystemVersion",
  "LSUIElement",
  "NSHighResolutionCapable",
  ...REASONS,
];

function inFolder(work) {
  const folder = mkdtempSync(path.join(tmpdir(), "next-mac-"));
  try {
    return work(folder);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

test("both systems call the two identities the same", () => {
  assert.deepEqual(Object.keys(IDENTITIES), Object.keys(ON_WINDOWS));
  for (const [name, identity] of Object.entries(IDENTITIES)) {
    for (const key of ["productName", "displayName", "identifier", "binary", "released", "replacesOld"]) assert.equal(identity[key], ON_WINDOWS[name][key], `${name} ${key}`);
  }
  assert.deepEqual([dev.identifier, dev.binary, dev.productName], ["com.tixxin.fuyu-next.dev", "fuyu-dev", "Fuyu Dev"]);
  assert.deepEqual([release.identifier, release.binary, release.productName], ["com.tixxin.fuyu", "fuyu", "Fuyu"]);
});

test("the development app takes nothing away from the installed Fuyu", () => {
  const plist = infoPlist(dev, "0.1.0");
  assert.deepEqual(Object.keys(plist).sort(), [...COMMON].sort());
  assert.deepEqual(plist.CFBundleDocumentTypes.map((kind) => [kind.CFBundleTypeExtensions, kind.LSHandlerRank]), [[["fuyu"], "Alternate"]]);
  assert.ok(!toPlist(plist).includes("<string>com.tixxin.fuyu</string>"));
});

test("the released app answers to the links and files of the old Fuyu", () => {
  const plist = infoPlist(release, "1.2.3");
  assert.deepEqual(Object.keys(plist).sort(), [...COMMON, "CFBundleURLTypes", "UTExportedTypeDeclarations"].sort());
  assert.deepEqual(plist.CFBundleURLTypes, [{ CFBundleURLName: "com.tixxin.fuyu", CFBundleURLSchemes: ["fuyu"] }]);
  assert.deepEqual(plist.CFBundleDocumentTypes, [
    { CFBundleTypeExtensions: ["fuyu"], CFBundleTypeName: "Fuyu Plugin Package", CFBundleTypeRole: "Viewer", LSHandlerRank: "Default" },
    { CFBundleTypeExtensions: ["fuyuaction"], CFBundleTypeName: "Fuyu Action", CFBundleTypeRole: "Viewer", LSHandlerRank: "Owner", LSItemContentTypes: ["com.tixxin.fuyu.action"] },
  ]);
  const [action] = plist.UTExportedTypeDeclarations;
  assert.equal(action.UTTypeIdentifier, "com.tixxin.fuyu.action");
  assert.deepEqual(action.UTTypeTagSpecification, { "public.filename-extension": ["fuyuaction"], "public.mime-type": "application/vnd.fuyu.action+json" });
});

test("both apps stay out of the Dock, ask for macOS 15 and carry their version", () => {
  for (const identity of [dev, release]) {
    const plist = infoPlist(identity, "1.2.3");
    assert.equal(plist.LSUIElement, true);
    assert.equal(plist.LSMinimumSystemVersion, "15.0");
    assert.deepEqual([plist.CFBundleShortVersionString, plist.CFBundleVersion], ["1.2.3", "1.2.3"]);
    assert.equal(places(identity).program, `Contents/MacOS/${plist.CFBundleExecutable}`);
    assert.equal(places(identity).icon, `Contents/Resources/${plist.CFBundleIconFile}`);
  }
});

test("signing asks for nothing but talking to other apps and the microphone", () => {
  assert.deepEqual(entitlements(), { "com.apple.security.automation.apple-events": true, "com.apple.security.device.audio-input": true });
});

test("every name and every reason is there in English and in Chinese", () => {
  for (const identity of [dev, next, release]) {
    const plist = infoPlist(identity, "0.1.0");
    const both = texts(identity);
    assert.deepEqual(Object.keys(both), plist.CFBundleLocalizations);
    assert.deepEqual(Object.keys(both.en), Object.keys(both["zh-Hans"]));
    for (const key of ["CFBundleDisplayName", "CFBundleName", ...REASONS]) assert.equal(both.en[key], plist[key], key);
    for (const kind of plist.CFBundleDocumentTypes) assert.equal(both.en[kind.CFBundleTypeName], kind.CFBundleTypeName);
    for (const [key, text] of Object.entries(both.en)) assert.doesNotMatch(text, /\p{Script=Han}/u, key);
    for (const [key, text] of Object.entries(both["zh-Hans"])) assert.match(text, /\p{Script=Han}/u, key);
    for (const key of REASONS) assert.ok(both.en[key].startsWith(identity.productName) && both["zh-Hans"][key].includes(identity.chineseName), key);
  }
  assert.equal(texts(dev)["zh-Hans"].CFBundleDisplayName, "浮屿 Dev");
  assert.deepEqual([next.identifier, next.binary, next.productName], ["com.tixxin.fuyu-next", "fuyu-next", "Fuyu Next"]);
  assert.deepEqual([infoPlist(next, "0.1.0").CFBundleDisplayName, texts(next)["zh-Hans"].CFBundleDisplayName], ["Fuyu", "浮屿"]);
  assert.equal(texts(release)["zh-Hans"].CFBundleDisplayName, "浮屿");
});

test("texts with marks in them are written so that they can be read back", () => {
  assert.equal(toStrings({ 'a"b': 'c\\d "e"' }), '"a\\"b" = "c\\\\d \\"e\\"";\n');
  assert.match(toPlist({ "a&b": ["<c>", true], d: {} }), /<key>a&amp;b<\/key>\n {2}<array>\n {4}<string>&lt;c&gt;<\/string>\n {4}<true\/>\n {2}<\/array>/);
});

test("both identities keep the command and framework in place and ship no plugins", () => {
  assert.deepEqual(BUNDLED, []);
  for (const identity of [dev, release]) {
    const at = places(identity);
    assert.equal(at.command, "Contents/MacOS/fuyu-cli");
    assert.equal(path.posix.dirname(at.adapter), "Contents/Frameworks");
    assert.ok(!expected(identity).needed.some((file) => file.includes("/bundled/") || file.endsWith(".wasm")));
  }
});

test("a wrong, missing or misplaced file stops the packing", () => {
  const { programs, needed } = expected(dev);
  const good = needed.map((file) => ({ path: file, code: programs.includes(file) || file.endsWith("Versions/A/MediaRemoteAdapter"), runs: programs.includes(file) }));
  assert.deepEqual(contentProblems(dev, good), []);
  const signature = { path: `${places(dev).adapter}/Versions/A/_CodeSignature/CodeResources`, code: false, runs: false };
  assert.deepEqual(contentProblems(dev, [...good, signature]), []);
  assert.deepEqual(contentProblems(dev, good.filter((file) => !file.path.endsWith("fuyu-cli"))), ["Contents/MacOS/fuyu-cli is missing"]);
  assert.deepEqual(contentProblems(dev, good.filter((file) => !file.path.endsWith("icon.icns"))), ["Contents/Resources/icon.icns is missing"]);
  assert.deepEqual(contentProblems(dev, good.filter((file) => !file.path.includes("zh-Hans"))), ["Contents/Resources/zh-Hans.lproj/InfoPlist.strings is missing"]);
  for (const change of [{ runs: false }, { code: false }]) {
    const changed = good.map((file) => (file.path === "Contents/MacOS/fuyu-dev" ? { ...file, ...change } : file));
    assert.deepEqual(contentProblems(dev, changed), ["Contents/MacOS/fuyu-dev is not a program that can be started"]);
  }
  for (const extra of [
    { path: "Contents/MacOS/bundled/todos/plugin.wasm", code: false, runs: false },
    { path: "Contents/Resources/bundled/todos/plugin.wasm", code: false, runs: false },
    { path: "Contents/Resources/bundled/todos/plugin.toml", code: false, runs: false },
    { path: "Contents/Resources/bundled/todos/assets/icon.svg", code: false, runs: false },
    { path: "Contents/MacOS/other", code: true, runs: true },
    { path: "Contents/Resources/notes.txt", code: false, runs: false },
    { path: "Contents/Resources/bundled/todos/helper", code: true, runs: true },
  ]) {
    assert.equal(contentProblems(dev, [...good, extra]).length, 1, extra.path);
  }
});

const PACKED = { identity: release, app: "/w/Fuyu.app", entitlements: "/w/Entitlements.plist", work: "/w", image: "/o/Fuyu.dmg" };
const NOTHING = { sign: undefined, notarize: false, dmg: false };

test("nothing is signed, sent to Apple or put on a disk image unless asked", () => {
  assert.equal(finishProblem(NOTHING, {}), null);
  assert.deepEqual(finishSteps(PACKED, NOTHING, {}), []);
  assert.match(finishProblem({ ...NOTHING, notarize: true }, KEY), /needs --sign/);
  assert.match(finishProblem({ ...NOTHING, sign: "X", notarize: true }, {}), /APPLE_API_KEY/);
  assert.equal(finishProblem({ ...NOTHING, sign: "X", notarize: true }, KEY), null);
  for (const sign of ["", " "]) assert.match(finishProblem({ ...NOTHING, sign }, {}), /--sign is empty/);
});

test("signing without a certificate asks Apple for nothing", () => {
  assert.match(finishProblem({ ...NOTHING, sign: "-", notarize: true }, KEY), /needs --sign/);
  const steps = finishSteps(PACKED, { ...NOTHING, sign: "-" }, {});
  assert.deepEqual(steps.map(({ command }) => command), ["codesign", "codesign", "codesign", "codesign"]);
  assert.ok(steps.every(({ args }) => !args.includes("--timestamp")));
});

test("the inside is signed before the app, and the app before Apple and the disk image", () => {
  const steps = finishSteps(PACKED, { sign: "Developer ID Application: X", notarize: true, dmg: true }, KEY);
  const lines = steps.map(({ command, args }) => [command, ...args].join(" ").replaceAll("\\", "/"));
  const order = [
    "--timestamp /w/Fuyu.app/Contents/Frameworks/MediaRemoteAdapter.framework",
    "/w/Fuyu.app/Contents/MacOS/fuyu-cli",
    "--entitlements /w/Entitlements.plist /w/Fuyu.app",
    "--verify",
    "submit /w/notarize.zip",
    "staple /w/Fuyu.app",
    "hdiutil create",
    "submit /o/Fuyu.dmg",
    "staple /o/Fuyu.dmg",
  ].map((part) => lines.findIndex((line) => line.includes(part)));
  assert.ok(order.every((at, index) => at >= 0 && (index === 0 || at > order[index - 1])), lines.join("\n"));
  for (const line of lines.filter((line) => line.includes("Contents/MacOS/fuyu-cli") || line.includes("--entitlements"))) assert.match(line, /--options runtime/);
  assert.ok(steps.every(({ said }) => !said.some((word) => Object.values(KEY).includes(word))), "the key is not printed");
});

function programFor(file, words) {
  writeFileSync(file, Buffer.concat([readFileSync("/usr/bin/true"), Buffer.from(words)]));
  chmodSync(file, 0o644);
}

function standIns(folder, identity = dev, ofCommand = identity) {
  const framework = path.join(folder, "MediaRemoteAdapter.framework");
  const version = path.join(framework, "Versions", "A");
  mkdirSync(path.join(version, "Resources"), { recursive: true });
  for (const file of ["Info.plist", "mediaremote-adapter.pl", "LICENSE"]) writeFileSync(path.join(version, "Resources", file), file);
  copyFileSync("/usr/bin/true", path.join(version, "MediaRemoteAdapter"));
  symlinkSync("A", path.join(framework, "Versions", "Current"));
  symlinkSync("Versions/Current/MediaRemoteAdapter", path.join(framework, "MediaRemoteAdapter"));
  symlinkSync("Versions/Current/Resources", path.join(framework, "Resources"));
  const [program, command] = [path.join(folder, "program"), path.join(folder, "command")];
  programFor(program, `com.tixxin.fuyu.pac ${identity.identifier}`);
  programFor(command, ofCommand.identifier);
  return ["--app", program, "--cli", command, "--adapter", framework];
}

function giveUnlisted(folder) {
  const plugin = path.join(folder, "MediaRemoteAdapter.framework", "bundled", "not-on-the-list");
  mkdirSync(plugin, { recursive: true });
  writeFileSync(path.join(plugin, "plugin.wasm"), "plugin.wasm");
}

function pack(folder, ...args) {
  return packWith({}, folder, ...args);
}

function packWith(more, folder, ...args) {
  const script = path.join(root, "src/fuyu/app/packaging/mac/build.mjs");
  const env = { ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_"))), ...more };
  return spawnSync(process.execPath, [script, "--target-dir", path.join(folder, "target"), ...args], { encoding: "utf8", env });
}

const read = (file) => JSON.parse(spawnSync("plutil", ["-convert", "json", "-o", "-", file], { encoding: "utf8" }).stdout);

test("programs that are built already become an app of either identity", { skip: !onMac }, () => {
  for (const [name, identity] of Object.entries(IDENTITIES)) {
    inFolder((folder) => {
      const done = pack(folder, "--identity", name, ...standIns(folder, identity));
      assert.equal(done.status, 0, done.stderr);
      assert.doesNotMatch(done.stdout, /cargo|codesign|hdiutil|notarytool/);
      const dist = path.join(folder, "target", "dist");
      const [made, ...more] = readdirSync(dist);
      assert.deepEqual(more, []);
      assert.match(made, new RegExp(`^${identity.productName.replace(" ", "-")}_\\d+\\.\\d+\\.\\d+_\\d{8}-[0-9a-f]{9,}_aarch64-handmade$`));
      const app = path.join(dist, made, `${identity.productName}.app`);
      assert.deepEqual(contentProblems(identity, found(app)), []);
      assert.ok(!existsSync(path.join(app, "Contents/Resources/bundled")));
      const version = /_([\d.]+)_/.exec(made)[1];
      assert.deepEqual(read(path.join(app, places(identity).description)), infoPlist(identity, version));
      for (const [language, file] of Object.entries(places(identity).texts)) assert.deepEqual(read(path.join(app, file)), texts(identity)[language]);
      assert.equal(statSync(path.join(app, places(identity).program)).mode & 0o777, 0o755);
      assert.ok(existsSync(path.join(app, places(identity).adapter, "Resources", "mediaremote-adapter.pl")));
    });
  }
});

test("only this app and the one before it are kept", { skip: !onMac }, () => {
  inFolder((folder) => {
    const dist = path.join(folder, "target", "dist");
    const inputs = standIns(folder);
    for (const day of ["20260101", "20260102"]) mkdirSync(path.join(dist, `Fuyu-Next_0.1.0_${day}-aaaaaaaaa_aarch64-handmade`), { recursive: true });
    mkdirSync(path.join(dist, "Fuyu_0.1.0_20260101-aaaaaaaaa_aarch64-handmade"));
    assert.equal(pack(folder, ...inputs).status, 0);
    const left = readdirSync(dist);
    assert.equal(left.filter((name) => name.startsWith("Fuyu-Next_")).length, 2);
    assert.ok(left.includes("Fuyu_0.1.0_20260101-aaaaaaaaa_aarch64-handmade"));
  });
});

test("an app out of given programs does not pass for the build of the commit, nor push it out", { skip: !onMac }, () => {
  inFolder((folder) => {
    const dist = path.join(folder, "target", "dist");
    const inputs = standIns(folder);
    assert.equal(pack(folder, ...inputs).status, 0);
    const [made] = readdirSync(dist);
    const built = [made.replace(/-handmade$/, ""), "Fuyu-Next_0.1.0_20260101-aaaaaaaaa_aarch64"];
    assert.ok(!built.includes(made), made);
    for (const name of built) mkdirSync(path.join(dist, name));
    assert.equal(pack(folder, ...inputs).status, 0);
    assert.deepEqual(readdirSync(dist).sort(), [made, ...built].sort());
  });
});

test("a program or a command made for the other identity is refused", { skip: !onMac }, () => {
  for (const [name, own, other] of [["dev", dev, release], ["release", release, dev]]) {
    for (const [wrong, ...made] of [["program", other, own], ["command", own, other]]) {
      inFolder((folder) => {
        const inputs = standIns(folder, ...made);
        const refused = pack(folder, "--identity", name, ...inputs);
        assert.notEqual(refused.status, 0);
        assert.ok(refused.stderr.includes(`${wrong} is made for ${other.identifier}, not for ${own.identifier}`), refused.stderr);
        programFor(path.join(folder, wrong), "something else");
        assert.match(pack(folder, "--identity", name, ...inputs).stderr, new RegExp(`${wrong} is not Fuyu`));
        assert.ok(!existsSync(path.join(folder, "target", "dist")));
      });
    }
  }
});

test("a plugin slipped into the supplied framework stops the packing", { skip: !onMac }, () => {
  inFolder((folder) => {
    const inputs = standIns(folder);
    giveUnlisted(folder);
    const done = pack(folder, ...inputs);
    assert.notEqual(done.status, 0);
    assert.ok(done.stderr.includes(`${places(dev).adapter}/bundled/not-on-the-list/plugin.wasm is not in the list of what goes in`), done.stderr);
  });
});

test("no second app is left behind, whether the packing worked or not", { skip: !onMac }, () => {
  inFolder((folder) => {
    const inputs = standIns(folder);
    const target = path.join(folder, "target");
    const apps = () => readdirSync(target, { recursive: true }).filter((name) => name.endsWith(".app"));
    assert.equal(pack(folder, ...inputs).status, 0);
    assert.equal(apps().length, 1, apps().join("\n"));
    giveUnlisted(folder);
    assert.notEqual(pack(folder, ...inputs).status, 0);
    assert.equal(apps().length, 1, apps().join("\n"));
    assert.ok(apps()[0].startsWith("dist/"));
  });
});

test("what is given or asked for may not lie where the packing cleans up", { skip: !onMac }, () => {
  inFolder((folder) => {
    const inputs = standIns(folder);
    for (const cleaned of ["stage", "source"]) {
      const inside = path.join(folder, "target", cleaned, "Fuyu Dev.app", "bundled");
      mkdirSync(inside, { recursive: true });
      writeFileSync(path.join(inside, "mine"), "mine");
      symlinkSync(inside, path.join(folder, `to-${cleaned}`));
      for (const way of [inside, path.join(folder, `to-${cleaned}`)]) {
        assert.match(pack(folder, ...inputs, "--adapter", way).stderr, /--adapter: .* is cleaned up/);
        assert.match(pack(folder, ...inputs, "--out", path.join(way, "new")).stderr, /--out: .* is cleaned up/);
      }
      assert.equal(readFileSync(path.join(inside, "mine"), "utf8"), "mine");
    }
  });
});

test("an app that cannot be made leaves the one before it alone", { skip: !onMac }, () => {
  inFolder((folder) => {
    const inputs = standIns(folder);
    assert.equal(pack(folder, ...inputs).status, 0);
    const dist = path.join(folder, "target", "dist");
    const [made] = readdirSync(dist);
    const program = path.join(dist, made, "Fuyu Dev.app", places(dev).program);
    const before = readFileSync(program);
    writeFileSync(path.join(folder, "program"), `not a program ${dev.identifier}`);
    const done = pack(folder, ...inputs);
    assert.notEqual(done.status, 0);
    assert.match(done.stderr, /Contents\/MacOS\/fuyu-dev is not a program/);
    assert.deepEqual(readdirSync(dist), [made]);
    assert.ok(readFileSync(program).equals(before));
    assert.deepEqual(contentProblems(dev, found(path.join(dist, made, "Fuyu Dev.app"))), []);
    assert.match(pack(folder, "--app", path.join(folder, "nowhere")).stderr, /--app: there is no/);
    assert.match(pack(folder, "--notarize").stderr, /needs --sign/);
  });
});

function pretendTools(folder) {
  const tools = path.join(folder, "tools");
  mkdirSync(tools);
  const scripts = {
    codesign: "exit 0",
    hdiutil: 'for last; do :; done; cat "$PRETEND_IMAGE" > "$last"',
    xcrun: 'case "$1 $3" in "stapler "*.dmg) exit "$PRETEND_STAPLER";; esac',
  };
  for (const [name, does] of Object.entries(scripts)) writeFileSync(path.join(tools, name), `#!/bin/sh\n${does}\n`, { mode: 0o755 });
  return `${tools}:${process.env.PATH}`;
}

test("a disk image that Apple refuses does not replace the good one or lie among the finished ones", { skip: !onMac }, () => {
  inFolder((folder) => {
    const inputs = [...standIns(folder), "--sign", "Nobody", "--notarize", "--dmg"];
    const [PATH, image] = [pretendTools(folder), path.join(folder, "image")];
    const dist = path.join(folder, "target", "dist");
    const attempt = (words, stapler) => {
      writeFileSync(image, words);
      return packWith({ ...KEY, PATH, PRETEND_IMAGE: image, PRETEND_STAPLER: stapler }, folder, ...inputs);
    };
    assert.match(attempt("refused", "65").stderr, /xcrun failed with 65/);
    assert.deepEqual(readdirSync(dist), []);
    const good = attempt("good", "0");
    assert.equal(good.status, 0, good.stderr);
    const made = readdirSync(dist).sort();
    assert.equal(made.length, 2);
    assert.match(attempt("refused", "65").stderr, /xcrun failed with 65/);
    assert.deepEqual(readdirSync(dist).sort(), made);
    assert.equal(readFileSync(path.join(dist, made.find((name) => name.includes(".dmg"))), "utf8"), "good");
  });
});
