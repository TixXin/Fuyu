import assert from "node:assert/strict";
import { test } from "node:test";
import { manifestSchema, parseRepository, validateManifest } from "@fuyu/plugin-manifest";
import { samplePackage, withApp } from "./fixtures.mjs";

const codes = (result) => result.errors.map((issue) => `${issue.path}:${issue.code}`);
const warningCodes = (result) => result.warnings.map((issue) => `${issue.path}:${issue.code}`);
const fails = (pkg, expected, options) => {
  const result = validateManifest(pkg, options);
  assert.equal(result.ok, false, `expected ${expected} to fail`);
  assert.ok(codes(result).includes(expected), `${expected} not in ${codes(result).join(", ")}`);
  assert.equal(result.manifest, null);
};

test("the full example from the design passes without warnings", () => {
  const result = validateManifest(samplePackage());
  assert.deepEqual(codes(result), []);
  assert.deepEqual(warningCodes(result), []);
});

test("npm fields: required, type module, semver version, license and repository", () => {
  for (const key of ["name", "version", "license", "repository"]) {
    const pkg = samplePackage();
    delete pkg[key];
    fails(pkg, `${key}:required`);
  }
  fails({ ...samplePackage(), type: "commonjs" }, "type:module");
  fails({ ...samplePackage(), version: "1.2" }, "version:semver");
  fails({ ...samplePackage(), version: "v1.2.0" }, "version:semver");
  fails({ ...samplePackage(), license: "UNLICENSED" }, "license:license");
  fails({ ...samplePackage(), repository: "not a repo" }, "repository:repository");
  assert.equal(validateManifest({ ...samplePackage(), version: "1.2.0-beta.1" }).ok, true);
});

test("engines.fuyu is required, must be a range and can be checked against the app version", () => {
  fails({ ...samplePackage(), engines: {} }, "engines.fuyu:required");
  fails({ ...samplePackage(), engines: { fuyu: "soon" } }, "engines.fuyu:range");
  fails(samplePackage(), "engines.fuyu:engine", { appVersion: "0.3.9" });
  assert.equal(validateManifest(samplePackage(), { appVersion: "0.5.0" }).ok, true);
});

test("a beta app build is compared by its ordering, so a newer beta fits an older range", () => {
  const needs0310 = { ...samplePackage(), engines: { fuyu: ">=0.3.10" } };
  assert.equal(validateManifest(needs0310, { appVersion: "0.3.11-beta.4" }).ok, true);
  fails(needs0310, "engines.fuyu:engine", { appVersion: "0.3.10-beta.1" });
  fails({ ...samplePackage(), engines: { fuyu: ">=0.3.11" } }, "engines.fuyu:engine", { appVersion: "0.3.11-beta.4" });
});

test("third-party names are @<repository owner>/<name>, compared without case", () => {
  fails({ ...samplePackage(), name: "fuyu-weather" }, "name:name-unscoped");
  fails({ ...samplePackage(), name: "@other/weather" }, "name:name-owner");
  fails({ ...samplePackage(), name: "@Someone/weather" }, "name:name");
  assert.equal(validateManifest({ ...samplePackage(), repository: "https://github.com/SomeOne/fuyu-weather.git" }).ok, true);
  assert.equal(validateManifest({ ...samplePackage(), repository: { type: "git", url: "git+https://github.com/someone/x.git" } }).ok, true);
  assert.equal(validateManifest({ ...samplePackage(), name: "@someone/weather" }).ok, true);
});

test("@fuyu/* is reserved for official plugins; the scope is configurable", () => {
  const official = { ...samplePackage(), name: "@fuyu/weather", repository: "github:TixXin/fuyu" };
  fails(official, "name:name-reserved");
  fails({ ...official, name: "@FUYU/weather" }, "name:name");
  assert.equal(validateManifest(official, { official: true }).ok, true);
  assert.equal(validateManifest({ ...official, name: "@atoll/weather" }, { official: true, officialScope: "atoll" }).ok, true);
  fails({ ...official, name: "@atoll/weather" }, "name:name-reserved", { officialScope: "atoll" });
});

test("the app section: required fields and locales", () => {
  for (const key of ["displayName", "description", "icon", "categories"]) fails(withApp((app) => delete app[key]), `fuyu.${key}:required`);
  fails(withApp((app) => (app.manifest = 2)), "fuyu.manifest:manifest");
  fails(withApp((app) => (app.displayName = { en: "Weather" })), "fuyu.displayName.zh-CN:required");
  fails(withApp((app) => (app.displayName = "Weather")), "fuyu.displayName:localized");
  fails(withApp((app) => (app.icon = "assets/icon.gif")), "fuyu.icon:path");
  fails(withApp((app) => (app.categories = ["games"])), "fuyu.categories[0]:type");
  fails(withApp((app) => (app.categories = [])), "fuyu.categories:required");
  assert.equal(validateManifest(withApp((app) => (app.categories = ["games"])), { categories: ["games"] }).ok, true);
});

test("the app section: entries are relative paths inside the package", () => {
  for (const bad of ["../host.js", "/abs/host.js", "dist\\host.js", "C:/host.js", "dist//host.js", "./dist/host.js"]) {
    fails(withApp((app) => (app.host = bad)), "fuyu.host:path");
  }
  fails(withApp((app) => (app.client = { island: "../x.js" })), "fuyu.client.island:path");
  fails(withApp((app) => (app.config = "dist/config.yaml")), "fuyu.config:path");
});

test("the app section: lists, requires, commands, screenshots, network, platforms", () => {
  fails(withApp((app) => (app.slots = "island.page/v1")), "fuyu.slots:type");
  fails(withApp((app) => (app.requires = { weather: "^1" })), "requires.weather:name");
  fails(withApp((app) => (app.requires = { "@fuyu/location": "latest" })), "requires.@fuyu/location:range");
  fails(withApp((app, pkg) => (app.requires = { [pkg.name]: "^1.0.0" })), "requires.@someone/fuyu-weather:self-dependency");
  assert.equal(validateManifest(withApp((app) => (app.enhances = { "@fuyu/base-desktop-widgets": "^1.0.0" }))).ok, true);
  fails(withApp((app) => (app.enhances = ["@fuyu/base-desktop-widgets"])), "enhances:type");
  fails(withApp((app) => (app.enhances = { widgets: "^1" })), "enhances.widgets:name");
  fails(withApp((app) => (app.enhances = { "@fuyu/base-desktop-widgets": "latest" })), "enhances.@fuyu/base-desktop-widgets:range");
  fails(withApp((app, pkg) => (app.enhances = { [pkg.name]: "^1.0.0" })), "enhances.@someone/fuyu-weather:self-dependency");
  const overlap = validateManifest(withApp((app) => {
    app.requires = { "@fuyu/location": "^1.0.0" };
    app.enhances = { "@fuyu/location": "^1.0.0" };
  }));
  assert.equal(overlap.ok, true);
  assert.deepEqual(warningCodes(overlap), ["enhances.@fuyu/location:duplicate-dependency"]);
  assert.equal(manifestSchema().properties.fuyu.properties.enhances.type, "object");
  fails(withApp((app) => app.commands.push({ ...app.commands[0] })), "fuyu.commands[1].id:duplicate");
  fails(withApp((app) => (app.commands = [{ id: "x" }])), "fuyu.commands[0].title:required");
  fails(withApp((app) => (app.screenshots = Array.from({ length: 7 }, () => ({ path: "a.png" })))), "fuyu.screenshots:too-many");
  fails(withApp((app) => (app.network = ["https://api.example.com"])), "fuyu.network[0]:type");
  fails(withApp((app) => (app.platforms = ["android"])), "fuyu.platforms[0]:type");
  fails(withApp((app) => (app.preview = "yes")), "fuyu.preview:type");
  assert.equal(validateManifest(withApp((app) => (app.network = ["*.example.com", "localhost"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.isolation = "worker"))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.isolation = "process"))).ok, true);
  fails(withApp((app) => (app.isolation = "vm")), "fuyu.isolation:type");
  fails(withApp((app) => { delete app.host; app.isolation = "process"; }), "fuyu.isolation:isolation-requires-host");
  assert.deepEqual(manifestSchema().properties.fuyu.properties.isolation.enum, ["worker", "process"]);
});

test("fuyu.permissions validates known high-risk scopes and requires read scopes alongside write scopes", () => {
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["approvals:read"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["approvals:read", "approvals:decide"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["system:read", "system:audio", "system:display", "system:power", "system:apps"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["pointer:region", "pointer:global"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["biometrics:authenticate"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["desktop:layout", "desktop:media", "settings:desktop-widgets"]))).ok, true);
  assert.equal(validateManifest(withApp((app) => (app.permissions = ["agents:transcript"]))).ok, true);
  fails(withApp((app) => (app.permissions = "approvals:read")), "fuyu.permissions:type");
  fails(withApp((app) => (app.permissions = ["approvals:admin"])), "fuyu.permissions[0]:type");
  fails(withApp((app) => (app.permissions = ["approvals:decide"])), "fuyu.permissions:permission-requires");
  fails(withApp((app) => (app.permissions = ["system:audio"])), "fuyu.permissions:permission-requires");
  fails(withApp((app) => (app.permissions = ["system:power"])), "fuyu.permissions:permission-requires");
  const duplicate = validateManifest(withApp((app) => (app.permissions = ["approvals:read", "approvals:read"])));
  assert.equal(duplicate.ok, true);
  assert.deepEqual(warningCodes(duplicate), ["fuyu.permissions:duplicate"]);
  const schema = manifestSchema();
  assert.deepEqual(schema.properties.fuyu.properties.permissions.items.enum, [
    "approvals:read",
    "approvals:decide",
    "approvals:submit",
    "system:read",
    "system:audio",
    "system:display",
    "system:power",
    "system:apps",
    "system:radio",
    "pointer:region",
    "pointer:global",
    "computer:read",
    "computer:control",
    "input:simulate",
    "mcp:client",
    "selection:read",
    "windows:read",
    "windows:write",
    "windows:above-fullscreen",
    "notifications:show",
    "desktop:bounds",
    "desktop:layout",
    "desktop:media",
    "settings:desktop-widgets",
    "clipboard:rich",
    "clipboard:read",
    "capture:screen",
    "ocr:read",
    "drag:files",
    "biometrics:authenticate",
    "agents:transcript",
    "island:surface-elevated",
    "island:surface-force-reveal",
    "island:surface-urgent-page",
    "island:surface-status",
  ]);
});

test("experimental interfaces are refused when the caller says so", () => {
  const pkg = withApp((app) => (app.experimental = ["island.page/v2"]));
  assert.equal(validateManifest(pkg).ok, true);
  fails(pkg, "fuyu.experimental:experimental", { allowExperimental: false });
});

test("nodeApis and builtWith written by hand in the source give warnings", () => {
  const source = validateManifest(samplePackage(), { stage: "source" });
  assert.equal(source.ok, true);
  assert.deepEqual(warningCodes(source), ["fuyu.nodeApis:generated", "fuyu.builtWith:generated"]);
  fails(withApp((app) => (app.builtWith = "latest")), "fuyu.builtWith:semver");
});

test("unknown fields give warnings, not errors", () => {
  const pkg = withApp((app, root) => {
    app.theme = "dark";
    app.commands[0].shortcutHint = "always";
    root.island = true;
    root.scripts = { build: "x" };
  });
  const result = validateManifest(pkg);
  assert.equal(result.ok, true);
  assert.deepEqual(warningCodes(result), ["island:unknown", "fuyu.commands[0].shortcutHint:unknown", "fuyu.theme:unknown"]);
});

test("a configured app key moves both the section and engines", () => {
  assert.equal(validateManifest(samplePackage("atoll"), { appKey: "atoll" }).ok, true);
  fails(samplePackage("atoll"), "fuyu:required");
});

test("parseRepository reads the usual repository spellings", () => {
  const owner = (value) => parseRepository(value)?.owner ?? null;
  assert.equal(owner("someone/repo"), "someone");
  assert.equal(owner("github:someone/repo"), "someone");
  assert.equal(owner("gitlab:group/repo"), "group");
  assert.equal(owner("git@github.com:someone/repo.git"), "someone");
  assert.equal(owner("https://github.com/someone/repo"), "someone");
  assert.equal(owner({ url: "git+ssh://git@github.com/someone/repo.git" }), "someone");
  assert.equal(owner("file:///tmp/repo"), null);
  assert.equal(owner(""), null);
});

test("the JSON Schema lists the required fields under the configured key", () => {
  const schema = manifestSchema({ appKey: "atoll" });
  assert.ok(schema.required.includes("atoll"));
  assert.deepEqual(schema.properties.engines.required, ["atoll"]);
  assert.deepEqual(schema.properties.atoll.required, ["manifest", "displayName", "description", "icon", "categories"]);
  assert.doesNotThrow(() => JSON.parse(JSON.stringify(manifestSchema())));
  const pathPattern = new RegExp(schema.properties.atoll.properties.host.pattern);
  assert.equal(pathPattern.test("dist/host.js"), true);
  for (const bad of ["../x.js", "/x.js", "a/./b.js", "a\\b.js"]) assert.equal(pathPattern.test(bad), false, bad);
});

test("a plugin provides services only under its own scope, unless it replaces a built-in one", () => {
  const ok = validateManifest(withApp((app) => {
    app.provides = ["someone.weather/v1", "someone.weather.alerts/v2", "lyrics/v1"];
    app.replaces = ["lyrics/v1"];
  }));
  assert.deepEqual(codes(ok), []);
  fails(withApp((app) => {
    app.provides = ["weather/v1"];
  }), "fuyu.provides[0]:service-scope");
  fails(withApp((app) => {
    app.provides = ["someoneelse.weather/v1"];
  }), "fuyu.provides[0]:service-scope");
  const unscoped = withApp((app, pkg) => {
    pkg.name = "fuyu-weather";
    app.provides = ["fuyu-weather.now/v1"];
  });
  assert.ok(codes(validateManifest(unscoped)).includes("fuyu.provides[0]:service-scope"));
  assert.match(validateManifest(withApp((app) => (app.provides = ["weather/v1"]))).errors.find((issue) => issue.code === "service-scope").message, /someone\.<name>\/v1/);
});

test("a command may ask to be listed in the island's right-click menu and the tray card", () => {
  const ok = validateManifest(withApp((app) => {
    app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, menus: ["island", "tray"] }];
  }));
  assert.deepEqual(codes(ok), []);
  fails(withApp((app) => {
    app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, menus: ["taskbar"] }];
  }), "fuyu.commands[0].menus[0]:type");
  fails(withApp((app) => {
    app.commands = [{ id: "weather.refresh", title: { "zh-CN": "刷新", en: "Refresh" }, menus: "island" }];
  }), "fuyu.commands[0].menus:type");
});

test("a command can open a view, be a fallback and carry keywords; at most two fallback commands", () => {
  const title = { "zh-CN": "搜书签", en: "Search bookmarks" };
  const ok = validateManifest(withApp((app) => {
    app.commands = [
      { id: "bookmarks.search", title, mode: "view", fallback: true, keywords: ["bookmark", "书签"] },
      { id: "bookmarks.add", title, mode: "run" },
    ];
  }));
  assert.deepEqual(codes(ok), []);
  assert.deepEqual(warningCodes(ok), []);
  fails(withApp((app) => {
    app.commands = [{ id: "bookmarks.search", title, mode: "page" }];
  }), "fuyu.commands[0].mode:type");
  fails(withApp((app) => {
    app.commands = [{ id: "bookmarks.search", title, fallback: "yes" }];
  }), "fuyu.commands[0].fallback:type");
  fails(withApp((app) => {
    app.commands = [{ id: "bookmarks.search", title, keywords: [""] }];
  }), "fuyu.commands[0].keywords[0]:type");
  fails(withApp((app) => {
    app.commands = [{ id: "bookmarks.search", title, keywords: Array.from({ length: 17 }, (_, index) => `k${index}`) }];
  }), "fuyu.commands[0].keywords:too-many");
  fails(withApp((app) => {
    app.commands = ["a", "b", "c"].map((id) => ({ id, title, mode: "view", fallback: true }));
  }), "fuyu.commands:too-many");
  const schema = manifestSchema().properties.fuyu.properties.commands.items.properties;
  assert.deepEqual(schema.mode.enum, ["run", "view"]);
  assert.equal(schema.fallback.type, "boolean");
});

test("fuyu.kind and fuyu.desktopWidgets validate allowed values", () => {
  const ok = validateManifest(withApp((app) => {
    app.kind = "desktop-widget";
    app.desktopWidgets = { defaultSize: "m", resizable: true, supportsFrameless: true, lockChrome: true, widgets: ["card-a", "card_b:1"] };
  }));
  assert.equal(ok.ok, true);
  assert.deepEqual(ok.warnings, []);
  fails(withApp((app) => {
    app.kind = "sidebar";
  }), "fuyu.kind:type");
  fails(withApp((app) => {
    app.desktopWidgets = { defaultSize: "xxl", resizable: "yes", lockChrome: "always", widgets: ["bad id!"] };
  }), "fuyu.desktopWidgets.defaultSize:type", "fuyu.desktopWidgets.resizable:type", "fuyu.desktopWidgets.lockChrome:type", "fuyu.desktopWidgets.widgets[0]:type");
});

test("selection, window and notification permissions are known, and windows:write needs windows:read", () => {
  const ok = validateManifest(
    withApp((app) => (app.permissions = ["selection:read", "windows:read", "windows:write", "windows:above-fullscreen", "notifications:show", "clipboard:rich", "capture:screen", "ocr:read", "drag:files"])),
  );
  assert.deepEqual(codes(ok), []);
  assert.deepEqual(codes(validateManifest(withApp((app) => (app.permissions = ["windows:above-fullscreen"])))), []);
  assert.deepEqual(codes(validateManifest(withApp((app) => (app.permissions = ["windows:write"])))), ["fuyu.permissions:permission-requires"]);
  assert.deepEqual(codes(validateManifest(withApp((app) => (app.permissions = ["windows:all"])))).length, 1);
  assert.ok(manifestSchema().properties.fuyu.properties.permissions.items.enum.includes("selection:read"));
  assert.ok(manifestSchema().properties.fuyu.properties.permissions.items.enum.includes("windows:above-fullscreen"));
  for (const perm of ["clipboard:rich", "capture:screen", "ocr:read", "drag:files"]) {
    assert.ok(manifestSchema().properties.fuyu.properties.permissions.items.enum.includes(perm), perm);
  }
});

test("commands validate focusIsland, captureSelection permission gate, and when.app filters", () => {
  const valid = validateManifest(
    withApp((app) => {
      app.permissions = ["selection:read"];
      app.commands[0].focusIsland = true;
      app.commands[0].captureSelection = true;
      app.commands[0].when = { app: ["Code", "Safari"] };
    }),
  );
  assert.deepEqual(codes(valid), []);

  fails(
    withApp((app) => {
      app.commands[0].captureSelection = true;
    }),
    "fuyu.commands[0].captureSelection:command-selection-permission",
  );

  const builtinAllowed = validateManifest(
    withApp((app) => {
      app.commands[0].captureSelection = true;
    }),
    { builtin: true },
  );
  assert.deepEqual(codes(builtinAllowed), []);

  fails(withApp((app) => (app.commands[0].focusIsland = "yes")), "fuyu.commands[0].focusIsland:type");
  fails(withApp((app) => (app.commands[0].captureSelection = 1)), "fuyu.commands[0].captureSelection:type");
  fails(withApp((app) => (app.commands[0].when = "always")), "fuyu.commands[0].when:type");
  fails(withApp((app) => (app.commands[0].when = { app: [] })), "fuyu.commands[0].when.app:type");
  fails(withApp((app) => (app.commands[0].when = { app: [""] })), "fuyu.commands[0].when.app[0]:type");

  const cmdSchema = manifestSchema().properties.fuyu.properties.commands.items.properties;
  assert.equal(cmdSchema.focusIsland.type, "boolean");
  assert.equal(cmdSchema.captureSelection.type, "boolean");
  assert.equal(cmdSchema.when.properties.app.type, "array");
});

test("fuyu.mobile lists at most eight surfaces, each with a level and the methods the phone may call", () => {
  const ok = validateManifest(withApp((app) => {
    app.mobile = { surfaces: [{ id: "quotes", level: "read", methods: ["getQuotes"], events: ["quotesChanged"] }, { id: "player", level: "control", methods: ["play", "pause"] }] };
  }));
  assert.deepEqual(codes(ok), []);
  assert.deepEqual(ok.manifest.fuyu.mobile.surfaces[1].level, "control");
  fails(withApp((app) => (app.mobile = { surfaces: [] })), "fuyu.mobile.surfaces:type");
  fails(withApp((app) => (app.mobile = { surfaces: Array.from({ length: 9 }, (_, index) => ({ id: `s${index}`, level: "read", methods: ["get"] })) })), "fuyu.mobile.surfaces:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "Quotes", level: "read", methods: ["get"] }] })), "fuyu.mobile.surfaces[0].id:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "read", methods: ["get"] }, { id: "a", level: "read", methods: ["get"] }] })), "fuyu.mobile.surfaces[1].id:duplicate");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "admin", methods: ["get"] }] })), "fuyu.mobile.surfaces[0].level:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "read", methods: [] }] })), "fuyu.mobile.surfaces[0].methods:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "read", methods: ["get", "get"] }] })), "fuyu.mobile.surfaces[0].methods:duplicate");
  const viewCommands = (app) => (app.commands = [{ id: "quotes.list", title: { "zh-CN": "行情", en: "Quotes" }, mode: "view" }, { id: "quotes.run", title: { "zh-CN": "跑", en: "Run" } }]);
  const viewOk = validateManifest(withApp((app) => {
    viewCommands(app);
    app.mobile = { surfaces: [{ id: "quotes", level: "write", view: "quotes.list", staleAfterMs: 60000 }] };
  }));
  assert.deepEqual(codes(viewOk), []);
  fails(withApp((app) => {
    viewCommands(app);
    app.mobile = { surfaces: [{ id: "quotes", level: "read", view: "quotes.missing" }] };
  }), "fuyu.mobile.surfaces[0].view:unknown-command");
  fails(withApp((app) => {
    viewCommands(app);
    app.mobile = { surfaces: [{ id: "quotes", level: "read", view: "quotes.run" }] };
  }), "fuyu.mobile.surfaces[0].view:not-view");
  fails(withApp((app) => {
    viewCommands(app);
    app.mobile = { surfaces: [{ id: "quotes", level: "read", view: "quotes.list", methods: ["get"] }] };
  }), "fuyu.mobile.surfaces[0].methods:view-methods");
  fails(withApp((app) => {
    viewCommands(app);
    app.mobile = { surfaces: [{ id: "quotes", level: "read", view: "quotes.list", staleAfterMs: 5 }] };
  }), "fuyu.mobile.surfaces[0].staleAfterMs:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "read", methods: ["get"], staleAfterMs: 60000 }] })), "fuyu.mobile.surfaces[0].staleAfterMs:type");
  fails(withApp((app) => (app.mobile = { surfaces: [{ id: "a", level: "read", methods: ["do-it"] }] })), "fuyu.mobile.surfaces[0].methods[0]:type");
  const schema = manifestSchema().properties.fuyu.properties.mobile.properties.surfaces;
  assert.equal(schema.maxItems, 8);
  assert.deepEqual(schema.items.properties.level.enum, ["read", "write", "control"]);
});
