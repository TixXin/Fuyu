import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const LEGACY_V2_PLUGINS_JSON = {
  plugins: {
    "focusd.timer": {
      enabled: false,
      settings: { sound: false },
    },
    "dev.focusd.weather": {
      enabled: true,
      settings: { city: "Shanghai", units: "celsius" },
    },
  },
};

const LEGACY_THIRD_PARTY_MANIFEST = {
  id: "com.example.legacy-demo",
  name: { "zh-CN": "旧版示例", en: "Legacy Demo" },
};

function readJson(filePath) {
  if (!existsSync(filePath)) return null;
  try {
    return JSON.parse(readFileSync(filePath, "utf8"));
  } catch {
    return null;
  }
}

export function seedLegacyV2Home(homeDir) {
  mkdirSync(homeDir, { recursive: true });
  writeFileSync(join(homeDir, "plugins.json"), `${JSON.stringify(LEGACY_V2_PLUGINS_JSON, null, 2)}\n`, "utf8");
  const legacyDir = join(homeDir, "plugins", "legacy-demo");
  mkdirSync(legacyDir, { recursive: true });
  writeFileSync(
    join(legacyDir, "focusd-plugin.json"),
    `${JSON.stringify(LEGACY_THIRD_PARTY_MANIFEST, null, 2)}\n`,
    "utf8",
  );
}

export function verifyLegacyV2Upgrade(homeDir) {
  const problems = [];
  const v3Dir = join(homeDir, "plugins-v3");

  const builtinMarkerPath = join(v3Dir, "v2-migrated.json");
  const builtinMarker = readJson(builtinMarkerPath);
  if (!builtinMarker || builtinMarker.format !== 1 || !Array.isArray(builtinMarker.migrated) || !builtinMarker.migrated.includes("focusd.timer")) {
    problems.push(`missing or invalid ${builtinMarkerPath} (expected format=1 with focusd.timer migrated)`);
  }

  const ymlPath = join(v3Dir, "plugins.yml");
  if (!existsSync(ymlPath)) {
    problems.push(`missing ${ymlPath}`);
  } else {
    const yml = readFileSync(ymlPath, "utf8").replace(/\r\n/g, "\n");
    if (!/(?:^|\n)-\s+id:\s*["']?timer["']?\n(?:  [^\n]+\n)*?  disabled:\s*true\b/.test(yml)) {
      problems.push(`${ymlPath} did not preserve focusd.timer disabled state`);
    }
    if (!/\bsound:\s*false\b/.test(yml)) {
      problems.push(`${ymlPath} did not carry focusd.timer sound=false setting`);
    }
  }

  const migrationRecordPath = join(v3Dir, "v2-plugins-migration.json");
  const migrationRecord = readJson(migrationRecordPath);
  if (
    !migrationRecord
    || migrationRecord.format !== 1
    || !Array.isArray(migrationRecord.configChecked)
    || !migrationRecord.configChecked.includes("dev.focusd.weather")
    || !Array.isArray(migrationRecord.configWritten)
    || !migrationRecord.configWritten.includes("dev.focusd.weather")
  ) {
    problems.push(`missing or invalid ${migrationRecordPath} (expected dev.focusd.weather in configChecked & configWritten)`);
  }

  const weatherConfigPath = join(v3Dir, "data", "@fuyu", "weather", "config.json");
  const weatherConfig = readJson(weatherConfigPath);
  if (!weatherConfig || weatherConfig.city !== "Shanghai" || weatherConfig.units !== "celsius") {
    problems.push(`missing or invalid ${weatherConfigPath} (expected city="Shanghai", units="celsius")`);
  }

  const legacyManifestPath = join(homeDir, "plugins", "legacy-demo", "focusd-plugin.json");
  if (!existsSync(legacyManifestPath)) {
    problems.push(`legacy manifest was unexpectedly deleted: ${legacyManifestPath}`);
  }

  return problems;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [flag, homeDir] = process.argv.slice(2);
  if (!homeDir || (flag !== "--seed" && flag !== "--verify")) {
    console.error("usage: node scripts/release/v2-upgrade-smoke.mjs --seed|--verify <homeDir>");
    process.exit(1);
  }
  if (flag === "--seed") {
    seedLegacyV2Home(homeDir);
    console.log(`Seeded legacy v2 plugin home at ${homeDir}`);
  } else {
    const problems = verifyLegacyV2Upgrade(homeDir);
    if (problems.length > 0) {
      for (const problem of problems) console.error(`::error::v2 upgrade smoke: ${problem}`);
      process.exit(1);
    }
    console.log(`Legacy v2 plugin upgrade verified in ${homeDir}`);
  }
}
