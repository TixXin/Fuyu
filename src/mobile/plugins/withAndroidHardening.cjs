const fs = require("node:fs");
const path = require("node:path");

const BACKUP_RULES_XML = `<?xml version="1.0" encoding="utf-8"?>
<full-backup-content>
  <exclude domain="root" path="." />
</full-backup-content>
`;

const DATA_EXTRACTION_RULES_XML = `<?xml version="1.0" encoding="utf-8"?>
<data-extraction-rules>
  <cloud-backup>
    <exclude domain="root" path="." />
  </cloud-backup>
  <device-transfer>
    <exclude domain="root" path="." />
  </device-transfer>
</data-extraction-rules>
`;

const NETWORK_SECURITY_CONFIG_XML = `<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
  <base-config cleartextTrafficPermitted="true" />
</network-security-config>
`;

function applyAndroidHardeningManifest(androidManifest) {
  const apps = androidManifest?.manifest?.application;
  if (!Array.isArray(apps) || !apps[0]) return androidManifest;
  const app = apps[0];
  app.$ = app.$ ?? {};
  app.$["android:allowBackup"] = "false";
  app.$["android:fullBackupContent"] = "@xml/fuyu_backup_rules";
  app.$["android:dataExtractionRules"] = "@xml/fuyu_data_extraction_rules";
  app.$["android:networkSecurityConfig"] = "@xml/fuyu_network_security_config";
  app.$["android:usesCleartextTraffic"] = "false";
  return androidManifest;
}

function writeAndroidHardeningXmlFiles(androidProjectRoot) {
  const xmlDir = path.join(androidProjectRoot, "app", "src", "main", "res", "xml");
  fs.mkdirSync(xmlDir, { recursive: true });
  fs.writeFileSync(path.join(xmlDir, "fuyu_backup_rules.xml"), BACKUP_RULES_XML, "utf8");
  fs.writeFileSync(path.join(xmlDir, "fuyu_data_extraction_rules.xml"), DATA_EXTRACTION_RULES_XML, "utf8");
  fs.writeFileSync(path.join(xmlDir, "fuyu_network_security_config.xml"), NETWORK_SECURITY_CONFIG_XML, "utf8");
}

function withAndroidHardening(config) {
  const { withAndroidManifest, withDangerousMod } = require("expo/config-plugins");
  const withManifest = withAndroidManifest(config, (cfg) => {
    cfg.modResults = applyAndroidHardeningManifest(cfg.modResults);
    return cfg;
  });
  return withDangerousMod(withManifest, [
    "android",
    (cfg) => {
      writeAndroidHardeningXmlFiles(cfg.modRequest.platformProjectRoot);
      return cfg;
    },
  ]);
}

module.exports = withAndroidHardening;
module.exports.BACKUP_RULES_XML = BACKUP_RULES_XML;
module.exports.DATA_EXTRACTION_RULES_XML = DATA_EXTRACTION_RULES_XML;
module.exports.NETWORK_SECURITY_CONFIG_XML = NETWORK_SECURITY_CONFIG_XML;
module.exports.applyAndroidHardeningManifest = applyAndroidHardeningManifest;
module.exports.writeAndroidHardeningXmlFiles = writeAndroidHardeningXmlFiles;
