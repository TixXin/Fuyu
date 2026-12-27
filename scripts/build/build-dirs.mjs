import { execFileSync } from "node:child_process";
import path from "node:path";

export const TARGET_ROOT_ENV = "FUYU_CARGO_TARGET_ROOT";

export function mainCheckout(cwd = process.cwd()) {
  const common = execFileSync("git", ["rev-parse", "--git-common-dir"], { cwd, encoding: "utf8" }).trim();
  return path.dirname(path.resolve(cwd, common));
}

export function currentCheckout(cwd = process.cwd()) {
  return path.resolve(execFileSync("git", ["rev-parse", "--show-toplevel"], { cwd, encoding: "utf8" }).trim());
}

export function targetDir(main, name = "", env = process.env) {
  const root = env[TARGET_ROOT_ENV]?.trim();
  return path.join(root || path.join(main, "src", "desktop", "tauri", "target"), name);
}

export const PUBLISH_DIR = "publish";
