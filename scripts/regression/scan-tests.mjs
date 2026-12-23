import path from "node:path";

export const SCAN_TESTS = [
  { test: "tests/unit/mobile/mobile-layout-a11y.test.mjs", dirs: ["src/mobile/app", "src/mobile/src/ui"], exts: [".tsx"] },
  { test: "tests/unit/mobile/mobile-screen-reader.test.mjs", dirs: ["src/mobile/app", "src/mobile/src/ui"], exts: [".tsx"] },
  { test: "tests/unit/mobile/mobile-platform-imports.test.mjs", dirs: ["src/mobile/app", "src/mobile/src", "src/mobile/modules"], exts: [".ts", ".tsx"] },
  { test: "tests/unit/mobile/mobile-biometric-approval.test.mjs", dirs: ["src/mobile/app", "src/mobile/src"], exts: [".ts", ".tsx"] },

  { test: "tests/unit/island/island-core-copy.test.mjs", dirs: ["src/desktop/ui/features", "src/desktop/ui/windows"], exts: [".ts", ".tsx"] },
  { test: "tests/unit/island/island-entry.test.mjs", dirs: ["src/desktop/ui", "src/desktop/tauri/src", "src/desktop/tauri/crates"], exts: [".ts", ".tsx", ".rs"] },
  { test: "tests/unit/island/island-runner-allowlist.test.mjs", dirs: ["src/desktop/ui"], exts: [".ts", ".tsx"] },
  {
    test: "tests/unit/island/panel-no-scrollbar.test.mjs",
    dirs: [
      "src/desktop/ui/windows/island",
      "src/desktop/ui/windows/side-dock",
      "src/desktop/ui/components/list",
      "src/desktop/ui/components/audio-outputs",
      "src/desktop/ui/features",
    ],
    exts: [".css"],
  },
  { test: "tests/unit/island/reduced-motion.test.mjs", dirs: ["src/desktop/ui"], exts: [".css"] },
  { test: "tests/unit/plugin/plugin-extension-points.test.mjs", dirs: ["src/desktop/ui/features"], exts: [".mjs", ".js", ".ts"] },
  { test: "tests/unit/settings/feature-boundaries.test.mjs", dirs: ["src/desktop/ui", "src/desktop/tauri/crates"], exts: [".ts", ".tsx", ".toml"] },
  { test: "tests/unit/settings/feature-domains.test.mjs", dirs: ["src/desktop/ui"], names: ["api.ts"] },
  { test: "tests/unit/settings/kernel-settings.test.mjs", dirs: ["src/desktop/tauri/src/kernel"], exts: [".rs"] },
  { test: "tests/scripts/check-shell-imports.test.mjs", dirs: ["src/desktop/ui"], exts: [".ts", ".tsx"] },
  { test: "tests/scripts/check/check-window-commands.test.mjs", dirs: ["src/desktop/tauri/src", "src/desktop/tauri/crates"], exts: [".rs"] },
  { test: "tests/scripts/check/check-secret-fields.test.mjs", dirs: ["src/desktop/tauri/crates"], exts: [".rs", ".toml"] },
  {
    test: "tests/scripts/release/release-installer-paths.test.mjs",
    dirs: ["src/desktop/ui", "src/desktop/tauri/src", "src/desktop/tauri/crates", "scripts/vite"],
    exts: [".ts", ".tsx", ".mjs", ".js", ".rs", ".css"],
  },

  { test: "tests/unit/market/market-cover.test.mjs", dirs: ["plugins/v3/official"], names: ["icon.svg"] },
  { test: "tests/unit/plugin/official-plugin-icons.test.mjs", dirs: ["plugins/v3/official"], names: ["package.json", "icon.svg"] },
  { test: "tests/unit/plugin/official-plugins-client-ctx.test.mjs", dirs: ["plugins/v3/official"], exts: [".ts", ".tsx", ".js", ".mjs", ".json"] },
  { test: "tests/unit/plugin/official-plugins-v3.test.mjs", dirs: ["plugins/v3/official"] },
  { test: "tests/unit/plugin/plugin-cli-lint.test.mjs", dirs: ["plugins/v3/official"] },
  { test: "tests/unit/plugin/plugin-cli-seam-inject.test.mjs", dirs: ["plugins/v3/official"], exts: [".ts", ".tsx", ".js", ".mjs", ".json"] },
  {
    test: "tests/scripts/check/check-plugins.test.mjs",
    dirs: ["plugins/v3/official", "packages/create-plugin", "packages/plugin-base"],
    exts: [".ts", ".tsx", ".js", ".mjs", ".css", ".json"],
  },
  { test: "tests/scripts/plugin/plugin-market-v2.test.mjs", dirs: ["plugins/packages"] },

  { test: "packages/create-plugin/test/boundary.test.mjs", dirs: ["packages/create-plugin/src"], exts: [".mjs", ".mts", ".js", ".ts"] },
  { test: "packages/plugin-base/test/boundary.test.mjs", dirs: ["packages/plugin-base/src"], exts: [".mjs", ".mts", ".js"] },
  { test: "packages/plugin-base/test/minimal-app.test.mjs", dirs: ["packages/plugin-base/examples/minimal-app"], exts: [".mjs", ".js", ".ts", ".tsx"] },
  { test: "packages/plugin-base/test/protocol.test.mjs", dirs: ["packages/plugin-base/src"], exts: [".mjs", ".js"] },
  { test: "packages/plugin-base/test/proxy.test.mjs", dirs: ["packages/plugin-base/test/fixtures"], names: ["proxy-bypass.json"] },
  { test: "packages/plugin-base/test/switch-recovery.test.mjs", dirs: ["packages/plugin-base/test/fixtures"], names: ["switch-recovery.json"] },
  { test: "packages/plugin-cli/test/boundary.test.mjs", dirs: ["packages/plugin-cli/src"], exts: [".mjs", ".mts", ".js"] },
  { test: "packages/plugin-manifest/test/boundary.test.mjs", dirs: ["packages/plugin-manifest/src"], exts: [".mjs", ".mts"] },
  { test: "packages/plugin-market/test/boundary.test.mjs", dirs: ["packages/plugin-market/src"], exts: [".mjs", ".mts"] },
  { test: "packages/plugin-review/test/boundary.test.mjs", dirs: ["packages/plugin-review/src"], exts: [".mjs", ".mts"] },
  { test: "tests/unit/plugin/plugin-interfaces.test.mjs", dirs: ["packages/plugin-services/src/services"], exts: [".d.mts"] },

  { test: "tests/scripts/mq/ci-scope.test.mjs", dirs: ["src/desktop/tauri/src", "src/desktop/tauri/crates"], exts: [".rs"] },
  { test: "tests/scripts/mq/ci-timeouts.test.mjs", dirs: [".github/workflows"], exts: [".yml", ".yaml"] },
];

const normalize = (file) => file.replaceAll("\\", "/").replace(/\/+$/, "");

export function matchesScanRule(rawFile, rule) {
  const file = normalize(rawFile);
  if (!rule.dirs.some((dir) => file.startsWith(`${normalize(dir)}/`))) return false;
  if (rule.names && !rule.names.includes(path.posix.basename(file))) return false;
  if (rule.exts && !rule.exts.some((ext) => file.endsWith(ext))) return false;
  return true;
}

export function scanTestsFor(changed, rules = SCAN_TESTS) {
  const picked = new Set();
  for (const rule of rules) {
    if (changed.some((file) => matchesScanRule(file, rule))) picked.add(rule.test);
  }
  return [...picked];
}
