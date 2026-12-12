import assert from "node:assert/strict";
import test from "node:test";
import { appNotarizedProblem, developerIdentity, notarizeDmg, notaryProblem } from "../../../scripts/release/mac-notarize.mjs";

const ok = (stdout = "", stderr = "") => ({ status: 0, stdout, stderr });
const ISSUER = "69a6de70-03db-47e3-e053-5b8c7c11a4d1";
const ENV = { APPLE_API_ISSUER: ISSUER, APPLE_API_KEY: "KEYID12345", APPLE_API_KEY_PATH: "/k/AuthKey_KEYID12345.p8" };

test("only a Developer ID Application certificate counts, not a self-signed or development one", () => {
  const listed = `  1) AAAA "Apple Development: a (X)"\n  2) BBBB "Developer ID Application: xin tix (AL6Y4UQ6ZX)"\n`;
  assert.equal(developerIdentity(listed), "Developer ID Application: xin tix (AL6Y4UQ6ZX)");
  assert.equal(developerIdentity('  1) AAAA "Fuyu Self-Signed Code Signing"\n'), null);
  assert.equal(developerIdentity(undefined), null);
});

test("the notarization key needs all three variables and a real Issuer ID", () => {
  assert.equal(notaryProblem(ENV), null);
  assert.match(notaryProblem({ APPLE_API_KEY: "k" }), /APPLE_API_ISSUER, APPLE_API_KEY_PATH not set/);
  assert.match(notaryProblem({ ...ENV, APPLE_API_ISSUER: "M6G54448K7" }), /not an Issuer ID/);
});

test("a dmg is signed, submitted, accepted and stapled, in that order", () => {
  const calls = [];
  const run = (command, args) => {
    calls.push([command, ...args.slice(0, 2)].join(" "));
    return args[0] === "notarytool" ? ok(JSON.stringify({ id: "s1", status: "Accepted" })) : ok();
  };
  assert.equal(notarizeDmg(run, "/x/Fuyu.dmg", { identity: "Developer ID Application: A (B)", env: ENV }), null);
  assert.deepEqual(calls, ["codesign --force --sign", "xcrun notarytool submit", "xcrun stapler staple"]);
});

test("a rejected, unparsable or unsignable dmg is reported and never stapled", () => {
  const calls = [];
  const run = (reply) => (command, args) => {
    calls.push(args[0]);
    return args[0] === "notarytool" ? reply : ok();
  };
  assert.match(notarizeDmg(run(ok(JSON.stringify({ id: "s2", status: "Invalid" }))), "/x/a.dmg", { identity: "I", env: ENV }), /status: Invalid, submission s2; see xcrun notarytool log s2/);
  assert.match(notarizeDmg(run(ok("not json")), "/x/a.dmg", { identity: "I", env: ENV }), /status: unknown/);
  assert.ok(!calls.includes("staple"));
  assert.match(notarizeDmg(() => ({ status: 1, stdout: "", stderr: "no identity" }), "/x/a.dmg", { identity: "I", env: ENV }), /codesign could not sign \/x\/a\.dmg: no identity/);
});

test("an app Tauri did not staple gets stapled, and one Apple has no ticket for is refused", () => {
  assert.equal(appNotarizedProblem(() => ok(), "/x/Fuyu.app"), null);
  const stapled = [];
  assert.equal(appNotarizedProblem((_c, args) => args[1] === "validate" ? { status: 1, stdout: "", stderr: "" } : (stapled.push(args[1]), ok()), "/x/Fuyu.app"), null);
  assert.deepEqual(stapled, ["staple"]);
  assert.match(appNotarizedProblem(() => ({ status: 65, stdout: "", stderr: "Record not found" }), "/x/Fuyu.app"), /not notarized \(stapler: Record not found\)/);
});
