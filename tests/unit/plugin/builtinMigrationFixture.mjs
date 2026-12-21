import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { defineService } from "../../../packages/plugin-base/src/services.mjs";

export const TARGET = "@fuyu/base-desktop-widgets";
export const TRUSTED_TARGET_ENTRY = `- id: "${TARGET}"\n  source: market\n  official: true\n`;

export function specOf(stage) {
  return { "desktop-widgets": { target: TARGET, stage, requiredServices: ["fuyu.desktop-widgets/v1"] } };
}

export const widgetsSvc = defineService("fuyu.desktop-widgets/v1", {
  methods: { ping: true },
  events: {},
});

export function createControlledClock(initialNow = 1_766_200_000_000) {
  let current = initialNow;
  let nextId = 1;
  const timers = new Map();
  return {
    now: () => current,
    pendingCount: () => timers.size,
    PendingTimers: () => [...timers.values()].map((item) => ({ id: item.id, ms: item.ms, due: item.due })),
    setTimeout(fn, ms) {
      const id = nextId++;
      const handle = { id, unref() { return handle; } };
      timers.set(id, { id, fn, ms, due: current + ms });
      return handle;
    },
    clearTimeout(handle) {
      const id = typeof handle === "object" && handle !== null ? handle.id : handle;
      timers.delete(id);
    },
    async advance(deltaMs) {
      current += deltaMs;
      while (true) {
        const ready = [...timers.values()]
          .filter((item) => item.due <= current)
          .sort((a, b) => a.due - b.due || a.id - b.id);
        if (ready.length === 0) break;
        const first = ready[0];
        timers.delete(first.id);
        await first.fn();
      }
    },
  };
}

export function makeFixture(scratch, name, {
  builtinDisabled = false,
  builtinConfig = { theme: "glass" },
  installMarket = true,
  marketVersion = "1.0.0",
  marketHostCode = null,
  legacyDataFiles = { "display-id-salt": "a".repeat(64) + "\n", "nested/preset.json": '{"items":[1]}\n' },
  keybindings = { "desktop-widgets": { toggleLock: "Ctrl+Shift+L" } },
  targetEntry = TRUSTED_TARGET_ENTRY,
} = {}) {
  const root = join(scratch, name);
  const builtinsDir = join(root, "builtins");
  const pluginsDir = join(root, "plugins-v3");
  mkdirSync(join(builtinsDir, "desktop-widgets", "host"), { recursive: true });
  mkdirSync(pluginsDir, { recursive: true });

  writeFileSync(
    join(builtinsDir, "builtins.json"),
    JSON.stringify({
      format: 1,
      plugins: [
        {
          id: "desktop-widgets",
          kind: "builtin",
          layer: "foundation",
          root: "desktop-widgets",
          host: "host/index.mjs",
          provides: ["fuyu.desktop-widgets/v1"],
        },
      ],
    }),
  );

  writeFileSync(
    join(builtinsDir, "desktop-widgets", "host", "index.mjs"),
    `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.desktop-widgets/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { ping: async () => ({ owner: "builtin:desktop-widgets" }) });
}
`,
  );

  const configLines = Object.entries(builtinConfig).map(([k, v]) => `    ${k}: ${JSON.stringify(v)}`);
  const ymlLines = [
    "- id: desktop-widgets",
    ...(builtinDisabled ? ["  disabled: true"] : []),
    ...(configLines.length > 0 ? ["  config:", ...configLines] : []),
  ];
  writeFileSync(join(pluginsDir, "plugins.yml"), `${ymlLines.join("\n")}\n${installMarket && targetEntry ? targetEntry : ""}`);

  if (legacyDataFiles) {
    for (const [rel, content] of Object.entries(legacyDataFiles)) {
      const target = join(pluginsDir, "data", "desktop-widgets", ...rel.split("/"));
      mkdirSync(join(target, ".."), { recursive: true });
      writeFileSync(target, content);
    }
  }

  if (keybindings) {
    writeFileSync(join(pluginsDir, "keybindings.json"), `${JSON.stringify(keybindings, null, 2)}\n`);
  }

  if (installMarket) {
    writeMarketPackage(pluginsDir, { version: marketVersion, hostCode: marketHostCode });
  }

  return { root, builtinsDir, pluginsDir };
}

export function writeMarketPackage(pluginsDir, { version = "1.0.0", hostCode = null } = {}) {
  const pkgDir = join(pluginsDir, "packages", "@fuyu", "base-desktop-widgets");
  mkdirSync(join(pkgDir, "dist"), { recursive: true });
  mkdirSync(join(pkgDir, "assets"), { recursive: true });
  writeFileSync(join(pkgDir, "assets", "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="20" height="20" x="2" y="2" rx="4"/></svg>\n');
  writeFileSync(
    join(pkgDir, "package.json"),
    JSON.stringify({
      name: "@fuyu/base-desktop-widgets",
      version,
      type: "module",
      license: "MIT",
      repository: "https://github.com/TixXin/fuyu",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "桌面组件基座", en: "Desktop Widgets Base" },
        description: { "zh-CN": "管理桌面组件画布。", en: "Manage desktop widgets canvas." },
        icon: "assets/icon.svg",
        categories: ["utilities"],
        platforms: ["windows", "macos"],
        host: "dist/host.js",
        provides: ["fuyu.desktop-widgets/v1"],
      },
    }),
  );
  const code =
    hostCode ??
    `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.desktop-widgets/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { ping: async () => ({ owner: "market:@fuyu/base-desktop-widgets", version: ${JSON.stringify(version)} }) });
}
`;
  writeFileSync(join(pkgDir, "dist", "host.js"), code);
}
