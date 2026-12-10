import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { releaseArgsProblem, RELEASE_USAGE } from "../../../scripts/release/release-args.mjs";

test("pnpm release accepts its own flags and stops on --help or anything it does not know", () => {
  assert.equal(releaseArgsProblem([]), null);
  assert.equal(releaseArgsProblem(["--no-mac", "--base-url", "https://cdn.example/x", "--no-site", "--local"]), null);
  assert.deepEqual(releaseArgsProblem(["--help"]), { help: true });
  assert.deepEqual(releaseArgsProblem(["--no-mac", "-h"]), { help: true });
  assert.deepEqual(releaseArgsProblem(["--dry-run", "--no-mac", "beta"]), { unknown: ["--dry-run", "beta"] });
  for (const flag of ["--no-upload", "--no-issue-comments", "--no-smoke-test", "--no-prebuild", "--no-share-image", "--base-url"]) assert.ok(RELEASE_USAGE.includes(flag), flag);
});

test("release.mjs checks its arguments before it loads signing keys or starts any step", () => {
  const source = readFileSync(new URL("../../../scripts/release/release.mjs", import.meta.url), "utf8").replace(/\r/g, "");
  const check = source.indexOf("releaseArgsProblem(args)");
  assert.ok(check > 0);
  for (const later of ["loadSigningEnvironment()", "process.on(\"exit\"", "run(\"git\"", "run(\"gh\"", "run(\"pnpm\""]) {
    const at = source.indexOf(later);
    assert.ok(at === -1 || at > check, `${later} runs before the argument check`);
  }
  assert.match(source.slice(check, source.indexOf("\n}\n", check)), /process\.exit\(argsProblem\.help \? 0 : 2\)/);
});
