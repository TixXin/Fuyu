import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { signUpdate } from "../../../scripts/release/ci-build.mjs";
import { signedVersion, signedVersionProblem } from "../../../scripts/release/signed-version.mjs";
import { minisignSignature } from "./fakeSignature.mjs";

const BOUND = minisignSignature("timestamp:1797912055\tfile:a.bin\tversion:0.4.0-beta.3");
const UNBOUND = minisignSignature("timestamp:1797912055\tfile:a.bin");

test("the signed version is read from the trusted comment the way the client reads it", () => {
  assert.equal(signedVersion(BOUND), "0.4.0-beta.3");
  assert.equal(signedVersion(UNBOUND), null);
  assert.equal(signedVersion("not a signature"), null);
  assert.equal(signedVersionProblem(BOUND, "0.4.0-beta.3"), null);
  assert.match(signedVersionProblem(BOUND, "0.4.0"), /signed for version 0\.4\.0-beta\.3, not 0\.4\.0/);
  assert.match(signedVersionProblem(UNBOUND, "0.4.0-beta.3"), /carries no signed version/);
});

test("signing passes --app-version and fails when the signature it wrote is not bound to that version", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-signed-version-"));
  try {
    const file = join(dir, "Fuyu_0.4.0-beta.3_x64-setup.exe");
    const seen = [];
    const signer = (signature) => (command, args) => {
      seen.push([command, ...args].join(" "));
      writeFileSync(`${file}.sig`, signature);
      return { status: 0 };
    };
    const quiet = console.error;
    console.error = () => {};
    try {
      assert.equal(signUpdate(file, "0.4.0-beta.3", signer(BOUND)), true);
      assert.match(seen[0], /--app-version 0\.4\.0-beta\.3/);
      assert.equal(signUpdate(file, "0.4.0-beta.3", signer(UNBOUND)), false);
      assert.equal(signUpdate(file, "0.4.0", signer(BOUND)), false);
    } finally {
      console.error = quiet;
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
