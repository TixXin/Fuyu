import { resolve } from "node:path";
import { loadSigningKey } from "../keys.mjs";
import { MARKET_REPOSITORY, publish } from "../publish.mjs";

export const PUBLISH_COMMAND = Object.freeze({
  help: [
    "  publish [folder]     Check, sign the pushed commit and open the market pull request in one go:",
    "                       adds the version to plugins/v3/<scope>/<name>.json in the market repository",
    "    --commit <rev>       the commit to publish (default HEAD; it must be pushed to GitHub)",
    "    --dry-run            do the checks and signing, print the file and the pull request, change nothing",
    "    --out <file>         write the market file there instead of opening a pull request",
    "    --no-check           skip fuyu-plugin check --market",
    `    --market <owner/repo>  the market repository (default: ${MARKET_REPOSITORY})`,
    "    --key <file>         the signing key (see keygen)",
  ],
  options: { commit: { type: "string" }, "dry-run": { type: "boolean" }, out: { type: "string" }, "no-check": { type: "boolean" }, market: { type: "string" }, key: { type: "string" }, official: { type: "boolean" } },
  async run({ values, positionals }, io, out) {
    const dir = resolve(io.cwd, positionals[0] ?? ".");
    const { privateKey } = loadSigningKey({ file: values.key ? resolve(io.cwd, values.key) : undefined, env: io.env });
    const result = await publish(dir, {
      commit: values.commit,
      dryRun: Boolean(values["dry-run"]),
      out: values.out ? resolve(io.cwd, values.out) : undefined,
      check: !values["no-check"],
      market: values.market,
      official: Boolean(values.official),
      privateKey,
      github: io.github,
      log: (text) => io.stderr.write(`${text}\n`),
    });
    if (result.checked) result.checked.warnings.forEach(out.warn);
    if (!result.ok) {
      result.checked.errors.forEach(out.error);
      out.error("check --market found errors; fix them before publishing");
      return 1;
    }
    result.warnings.forEach(out.warn);
    out.out(`signed ${result.signed.name} ${result.signed.version} at ${result.signed.commit}`);
    if (result.file) out.out(`wrote ${out.show(result.file)}: put it at ${result.target} in https://github.com/${result.market} and open a pull request titled "${result.request.title}"`);
    if (result.url) out.out(`opened ${result.url}`);
    if (values["dry-run"]) out.out(`\n${result.target} would be:\n${result.text}\npull request: ${result.request.title}\n\n${result.request.body}`);
    return 0;
  },
});
