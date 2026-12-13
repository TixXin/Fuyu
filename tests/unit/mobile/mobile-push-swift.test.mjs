import { execFileSync } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("../../../scripts/mobile/push-swift-check.mjs", import.meta.url));
const skip = process.platform === "darwin" ? false : "needs the Swift compiler on macOS";

test("the iOS notification extension opens the push test vector", { skip }, () => {
  execFileSync(process.execPath, [script], { stdio: "pipe" });
});
