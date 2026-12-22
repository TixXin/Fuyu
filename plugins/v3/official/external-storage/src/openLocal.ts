// eslint-disable-next-line fuyu/review-sensitive -- opens selected files in the OS file manager or default app
import { spawn } from "node:child_process";
import { openSpec } from "./ops.ts";

export function openWithSystem(targetPath: string, platform: string, reveal: boolean): void {
  const spec = openSpec(targetPath, platform, reveal);
  if (!spec) throw new Error("unsupported");
  if (process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN === "1") return;
  const child = spawn(spec.command, spec.args, {
    detached: true,
    stdio: "ignore",
    windowsHide: true,
    windowsVerbatimArguments: Boolean(spec.verbatim),
  });
  child.on("error", () => undefined);
  child.unref();
}
