import assert from "node:assert/strict";
import { test } from "node:test";
import { addressMoves, isSafeStep, planConfig } from "../../../src/desktop/ui/utils/pluginConfigMerge.mjs";

const withKey = (values) => ({ values: { ...values, token: "x" }, hasSecrets: false });

const WEAKER = [
  ["tls", true, false], ["useTLS", true, false], ["use_ssl", "on", "off"], ["usessl", 1, 0], ["https", true, false], ["secure", true, false],
  ["verifyCertificate", true, false], ["rejectUnauthorized", true, false], ["strictSSL", true, false], ["sslVerify", "yes", "no"], ["checkHostname", true, false], ["verify", true, false], ["verifyPeer", true, false], ["verifyDisabled", false, true], ["verify_host", true, false], ["sslverifypeer", true, false], ["validateCertificates", true, false], ["secureConnection", true, false], ["requireSecure", true, false], ["encryption", "starttls", "none"],
  ["insecure", false, true], ["skipVerify", false, true], ["trustServerCertificate", false, true], ["skipTlsVerify", false, true], ["insecureSkipVerify", false, true], ["ignoreCertErrors", false, true], ["disableTls", false, true], ["allowSelfSigned", false, true], ["allowHttp", false, true], ["plainText", false, true], ["unsafeSsl", false, true],
  ...["rejectInsecure", "rejectInvalidCerts", "rejectSelfSigned", "blockInsecure", "disallowInsecure", "noInsecure", "rejectPlaintext", "verifySelfSigned", "disableInsecure", "denyUnverifiedCerts", "smtpSecure", "imapSecure", "mqttSecure", "proxySecure", "apiSecure", "mailSecure", "webSocketSecure", "secureSmtp", "checkServerIdentity"].map((key) => [key, true, false]),
  ...["useHttp", "forceHttp", "allowPlain", "allowUnencrypted", "unencrypted", "trustAll", "trustAllCerts", "trustAllHosts", "allowInsecure", "acceptInvalidCerts", "ignoreSelfSigned", "skipVerifySelfSigned", "disableRejectInsecure", "noVerify", "noTls"].map((key) => [key, false, true]),
  ["sslmode", "verify-full", "require"], ["sslmode", "require", "disable"], ["protocol", "https", "http"], ["scheme", "wss", "ws"], ["mode", "https", "http"], ["protocol", "https:", "http:"], ["scheme", "wss:", "ws"], ["mode", "https:", "http:"],
  ["tls", { enabled: true }, { enabled: false }], ["tls", { verify: true }, { verify: false }], ["tls", true, { enabled: false }], ["tls", { minVersion: "1.3" }, { minVersion: "1.0" }],
];

test("beside a key, turning encryption or its checks off waits, and turning them on does not", () => {
  for (const [key, on, off] of WEAKER) {
    const name = `${key} ${JSON.stringify(on)} -> ${JSON.stringify(off)}`;
    for (const here of [withKey({ [key]: on, city: "Paris" }), { values: { [key]: on, city: "Paris" }, hasSecrets: true }]) {
      assert.deepEqual(planConfig({ [key]: off, city: "Rome" }, here), { values: { city: "Rome" }, held: [key], kept: [] }, name);
    }
    assert.deepEqual(planConfig({ [key]: off }, withKey({ [key]: on }), true), { values: { [key]: off }, held: [], kept: [] }, `${name}, agreed`);
    assert.equal(isSafeStep({ [key]: off }, withKey({ [key]: on })), false, name);
    assert.deepEqual(planConfig({ [key]: off }, { values: { [key]: on }, hasSecrets: false }).held, [], `${name}, no key stored`);
    if (key !== "sslmode" && !("minVersion" in Object(on))) assert.deepEqual(planConfig({ [key]: on }, withKey({ [key]: off })).held, [], `${name}, the other way`);
  }
});

test("encryption that was never set here waits when the other device has it off", () => {
  assert.deepEqual(planConfig({ tls: false }, withKey({ tls: "" })).held, ["tls"]);
  assert.deepEqual(planConfig({ mail: {} }, withKey({ mail: { tls: true, box: "in" } })).held, ["mail"], "leaving it out may turn it off");
  assert.deepEqual(planConfig({ tls: true }, withKey({ tls: "" })).held, []);
});

test("encryption is compared entry by entry, not by position", () => {
  const one = { name: "one", box: "in", tls: true };
  const two = { name: "two", box: "in", tls: false };
  const here = withKey({ accounts: [one, two] });
  assert.deepEqual(planConfig({ accounts: [two, one] }, here).held, []);
  assert.deepEqual(planConfig({ accounts: [one] }, here).held, []);
  assert.deepEqual(planConfig({ accounts: [one, { ...two, tls: true }] }, here).held, []);
  assert.deepEqual(planConfig({ accounts: [{ ...one, tls: false }, two] }, here).held, ["accounts"]);
  assert.deepEqual(planConfig({ accounts: [{ ...one, tls: false }, { ...two, tls: true }] }, here).held, ["accounts"]);
  assert.deepEqual(planConfig({ accounts: [{ ...one, name: "new", tls: false }, two] }, here).held, ["accounts"]);
  assert.deepEqual(planConfig({ accounts: [{ tls: false }, { tls: false }] }, withKey({ accounts: [{ tls: true }, { tls: false }] })).held, ["accounts"]);
});

test("ordinary switches and words are not taken for encryption", () => {
  const plain = { enabled: true, notify: true, crossline: true, subtitles: true, concert: true, mode: "dark", httpTimeout: 30, concise: true, secureless: true, protocol: "openai", verifyEmail: true, secureInput: true, autoVerify: true, certificateName: "a", certificate: "a", certName: "a", securityQuestion: "a", verifyMail: true, apiEnabled: true, useHttp2: true, useProxy: true, rejectInvalid: true, blockAds: true, allowAll: true, trustLevel: 1, protocol2: "openai:" };
  const other = { enabled: false, notify: false, crossline: false, subtitles: false, concert: false, mode: "light", httpTimeout: 60, concise: false, secureless: false, protocol: "anthropic", verifyEmail: false, secureInput: false, autoVerify: false, certificateName: "b", certificate: "b", certName: "b", securityQuestion: "b", verifyMail: false, apiEnabled: false, useHttp2: false, useProxy: false, rejectInvalid: false, blockAds: false, allowAll: false, trustLevel: 2, protocol2: "anthropic:" };
  assert.deepEqual(planConfig(other, withKey(plain)), { values: other, held: [], kept: [] });
});

test("the rows shown before encryption is turned off name the setting", () => {
  assert.deepEqual(addressMoves({ tls: true }, { tls: false }, true), [{ key: "tls", value: "false", current: "true", weaker: true }]);
  assert.deepEqual(addressMoves({ mail: { tls: { enabled: true } } }, { mail: { tls: { enabled: false } } }, true), [{ key: "mail.tls", value: "false", current: "true", weaker: true }]);
  assert.deepEqual(addressMoves({ tls: false }, { tls: true }, true), []);
  assert.deepEqual(addressMoves({ sslmode: "require" }, { sslmode: "disable" }, true), [{ key: "sslmode", value: "disable", current: "require", weaker: true }]);
});
