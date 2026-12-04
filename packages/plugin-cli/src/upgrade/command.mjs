import { resolve } from "node:path";
import { SDK_PACKAGE, UpgradeRefused, upgrade } from "./index.mjs";

function report(result, out) {
  const subject = result.name ?? out.show(result.dir);
  if (result.changes.length === 0) {
    out.out(`${subject} is up to date with ${SDK_PACKAGE} ${result.sdkVersion}`);
    return;
  }
  out.out(result.dryRun ? `${subject}: the upgrade to ${SDK_PACKAGE} ${result.sdkVersion} would change` : `upgraded ${subject} to ${SDK_PACKAGE} ${result.sdkVersion}:`);
  for (const change of result.changes) out.out(`  ${change.file}: ${change.summary} (${change.step})`);
  if (result.dryRun) out.out("nothing was written (--dry-run)");
  else out.out(`next: ${result.install ? "npm install, then " : ""}npm run check, and commit the changes`);
}

export const UPGRADE_COMMAND = Object.freeze({
  help: [
    "  upgrade [folder]     Bring a plugin project up to this fuyu-plugin: raise the fuyu-plugin",
    "                       dependency, refresh the fuyu-plugin block in AGENTS.md and run the",
    "                       migrations in order. Refuses a project with uncommitted changes",
    "    --dry-run            list what would change and write nothing",
    "    --force              upgrade even with uncommitted changes or outside git",
  ],
  options: { "dry-run": { type: "boolean" }, force: { type: "boolean" } },
  run({ values, positionals }, io, out) {
    try {
      const result = upgrade(resolve(io.cwd, positionals[0] ?? "."), { dryRun: Boolean(values["dry-run"]), force: Boolean(values.force) });
      result.notes.forEach((note) => io.stderr.write(`note: ${note}\n`));
      report(result, out);
      return 0;
    } catch (error) {
      if (!(error instanceof UpgradeRefused)) throw error;
      out.error(error.message);
      return 1;
    }
  },
});
