import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { readManifest } from "../build.mjs";
import { aggregateErrors, versionRows } from "./aggregate.mjs";
import { REPORTS_ENV, parseReports, readDownloads, readIndex, readSource } from "./read.mjs";

function nameOf(arg, cwd) {
  if (arg === undefined) return existsSync(join(cwd, "package.json")) ? String(readManifest(cwd).name ?? "") || null : null;
  const folder = resolve(cwd, arg);
  return existsSync(join(folder, "package.json")) ? String(readManifest(folder).name ?? arg) : arg;
}

function lines(report) {
  const out = [`${report.name}${report.tier ? `  (${report.tier})` : ""}`];
  out.push(report.installs === null ? "installs: not in the market index yet" : `installs: ${report.installs} (release downloads of every listed version)`);
  out.push("versions:");
  for (const row of report.versions) {
    const used = row.downloads === null ? "" : `  ${row.downloads} downloads${row.share === null ? "" : ` (${row.share}%)`}`;
    out.push(`  ${row.version.padEnd(14)}${(row.publishedAt ?? "").slice(0, 10).padEnd(12)}${row.engines ? `fuyu ${row.engines}` : ""}${used}`);
  }
  if (report.downloadsError) out.push(`downloads per version: unavailable (${report.downloadsError})`);
  if (report.errors === null) out.push(`errors: not shown; give --reports <file|url> or set ${REPORTS_ENV} (users send reports only when they turned them on and you set an address)`);
  else if (report.errors.total === 0) out.push("errors: none in the reports");
  else {
    out.push(`errors: ${report.errors.total} reports`);
    for (const [label, list] of [["code", report.errors.byCode], ["plugin version", report.errors.byVersion], ["system", report.errors.byOs]]) {
      out.push(`  by ${label}: ${list.map((item) => `${item.key} ${item.count}`).join(", ")}`);
    }
  }
  return out;
}

export const STATS_COMMAND = Object.freeze({
  help: [
    "  stats [folder|plugin] How a published plugin is doing: installs and downloads per version from the market,",
    "                       and error counts when you have the reports users sent",
    "    --reports <file|url> error reports (the JSON lines from Settings → Plugins → Error reports,",
    `                         or an address that returns them; default ${REPORTS_ENV})`,
    "    --index <file|url>   read this market index instead of the public one",
    "    --no-releases        skip the per-version download counts (GitHub)",
    "    --json               the result as JSON",
  ],
  options: { reports: { type: "string" }, index: { type: "string" }, "no-releases": { type: "boolean" }, json: { type: "boolean" } },
  async run({ values, positionals }, io, out) {
    const name = nameOf(positionals[0], io.cwd);
    if (!name) {
      out.error("stats needs a plugin: run it in a plugin folder, or give the name, for example @someone/clock");
      return 2;
    }
    const fetchImpl = io.fetch ?? globalThis.fetch;
    const source = { cwd: io.cwd, fetchImpl };
    let doc;
    try {
      doc = await readIndex(values.index, source);
    } catch (error) {
      out.error(`cannot read the market index: ${error.message}`);
      return 1;
    }
    const plugin = doc.plugins.find((item) => item.name === name);
    if (!plugin) {
      out.error(`${name} is not in the market index${doc.generatedAt ? ` (generated ${doc.generatedAt})` : ""}`);
      return 1;
    }
    let downloads = null;
    let downloadsError = null;
    if (!values["no-releases"]) {
      try {
        downloads = await readDownloads(fetchImpl, plugin.versions);
      } catch (error) {
        downloadsError = error.message;
      }
    }
    const reportsAt = values.reports ?? io.env[REPORTS_ENV];
    let errors = null;
    if (reportsAt) {
      try {
        errors = aggregateErrors(parseReports(await readSource(reportsAt, source)), name);
      } catch (error) {
        out.error(`cannot read the error reports: ${error.message}`);
        return 1;
      }
    }
    const report = {
      name,
      tier: plugin.curation?.tier ?? null,
      installs: plugin.stats?.installs ?? null,
      versions: versionRows(plugin, downloads),
      downloadsError,
      errors,
    };
    if (values.json) out.out(JSON.stringify(report, null, 2));
    else lines(report).forEach((line) => out.out(line));
    return 0;
  },
});
