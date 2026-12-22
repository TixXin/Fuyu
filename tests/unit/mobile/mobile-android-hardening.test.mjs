import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { isLocalCleartextHost } from "../../../src/mobile/src/core/localCleartext.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

const require = createRequire(import.meta.url);
const hardening = require("../../../src/mobile/plugins/withAndroidHardening.cjs");

test("local cleartext policy allows LAN, loopback, link-local, Tailscale, and .local while blocking public hosts", () => {
  for (const allowed of [
    "localhost",
    "LOCALHOST.",
    "desk.local",
    "127.0.0.1",
    "10.0.2.2",
    "10.255.0.1",
    "172.16.0.1",
    "172.31.255.254",
    "192.168.1.50",
    "169.254.10.20",
    "100.64.0.2",
    "100.127.255.1",
    "::1",
    "[::1]",
    "fd12:3456::1",
    "fe80::1%en0",
    "::ffff:192.168.1.5",
    "::ffff:c0a8:0105",
  ]) {
    assert.equal(isLocalCleartextHost(allowed), true, `should allow ${allowed}`);
  }

  for (const blocked of [
    "",
    "relay.example.com",
    "local",
    "notlocal.example",
    "8.8.8.8",
    "203.0.113.10",
    "172.15.255.255",
    "172.32.0.1",
    "100.63.255.255",
    "100.128.0.1",
    "2001:db8::1",
    "::ffff:8.8.8.8",
    "::ffff:0808:0808",
  ]) {
    assert.equal(isLocalCleartextHost(blocked), false, `should reject ${blocked}`);
  }
});

test("Android hardening config plugin disables backups and writes backup/network XML rules", (t) => {
  const manifest = { manifest: { application: [{ $: { "android:name": ".MainApplication" } }] } };
  hardening.applyAndroidHardeningManifest(manifest);
  const attrs = manifest.manifest.application[0].$;
  assert.equal(attrs["android:allowBackup"], "false");
  assert.equal(attrs["android:usesCleartextTraffic"], undefined);
  assert.equal(attrs["android:fullBackupContent"], "@xml/fuyu_backup_rules");
  assert.equal(attrs["android:dataExtractionRules"], "@xml/fuyu_data_extraction_rules");
  assert.equal(attrs["android:networkSecurityConfig"], "@xml/fuyu_network_security_config");

  const tempRoot = mkdtempSync(path.join(tmpdir(), "fuyu-android-hardening-"));
  t.after(() => rmSync(tempRoot, { recursive: true, force: true }));
  hardening.writeAndroidHardeningXmlFiles(tempRoot);

  const xmlDir = path.join(tempRoot, "app", "src", "main", "res", "xml");
  const backupXml = readFileSync(path.join(xmlDir, "fuyu_backup_rules.xml"), "utf8");
  const extractionXml = readFileSync(path.join(xmlDir, "fuyu_data_extraction_rules.xml"), "utf8");
  const netXml = readFileSync(path.join(xmlDir, "fuyu_network_security_config.xml"), "utf8");

  assert.match(backupXml, /<exclude domain="root" path="\." \/>/);
  assert.match(extractionXml, /<cloud-backup>[\s\S]*<exclude domain="root" path="\." \/>/);
  assert.match(extractionXml, /<device-transfer>[\s\S]*<exclude domain="root" path="\." \/>/);
  assert.match(netXml, /<network-security-config>/);
});

test("the system network config keeps cleartext open on purpose because the host policy is enforced natively", () => {
  const base = /<base-config\s+cleartextTrafficPermitted="(true|false)"\s*\/>/.exec(hardening.NETWORK_SECURITY_CONFIG_XML);
  assert.equal(base?.[1], "true");
  assert.doesNotMatch(hardening.NETWORK_SECURITY_CONFIG_XML, /<domain-config/);
  assert.equal(isLocalCleartextHost("8.8.8.8"), false);
  assert.equal(isLocalCleartextHost("192.168.1.50"), true);
});

test("the system network config keeps cleartext open on purpose because the host policy is enforced natively", () => {
  const base = /<base-config\s+cleartextTrafficPermitted="(true|false)"\s*\/>/.exec(hardening.NETWORK_SECURITY_CONFIG_XML);
  assert.equal(base?.[1], "true");
  assert.doesNotMatch(hardening.NETWORK_SECURITY_CONFIG_XML, /<domain-config/);
  assert.equal(isLocalCleartextHost("8.8.8.8"), false);
  assert.equal(isLocalCleartextHost("192.168.1.50"), true);
});

test("Android push notices use VISIBILITY_PRIVATE with localized public lock-screen fallback and iOS explains preview setting", () => {
  const androidRes = path.resolve("src/mobile/modules/fuyu-push/android/src/main/res");
  const enStrings = readFileSync(path.join(androidRes, "values", "strings.xml"), "utf8");
  const zhStrings = readFileSync(path.join(androidRes, "values-zh", "strings.xml"), "utf8");
  assert.match(enStrings, /<string name="fuyu_push_locked_body">[^<]+<\/string>/);
  assert.match(zhStrings, /<string name="fuyu_push_locked_body">[^<]+<\/string>/);

  const noticesKt = readFileSync(
    path.resolve("src/mobile/modules/fuyu-push/android/src/main/java/expo/modules/fuyupush/Notices.kt"),
    "utf8",
  );
  assert.match(noticesKt, /setVisibility\(\s*NotificationCompat\.VISIBILITY_PRIVATE\s*\)/);
  assert.match(noticesKt, /setPublicVersion\(/);
  assert.match(noticesKt, /R\.string\.fuyu_push_locked_body/);

  assert.ok(zh.pushLockPreviewIos);
  assert.ok(en.pushLockPreviewIos);
});
