import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { NOT_LATEST, REPO } from "./plan.mjs";

export const sumOf = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

export function sumsOf(files) {
  return `${files.map((file) => `${sumOf(file)}  ${basename(file)}`).join("\n")}\n`;
}

export function damagedAsset(remote, files, sum = sumOf) {
  return files.find((file) => {
    const asset = remote.assets.find((entry) => entry.name === basename(file));
    return !asset || asset.state !== "uploaded" || asset.digest !== `sha256:${sum(file)}`;
  });
}

export function publishRelease(run, { tag, revision, title, notesFile, files }) {
  run("gh", ["release", "create", tag, "--repo", REPO, "--target", revision, "--draft", ...NOT_LATEST, "--title", title, "--notes-file", notesFile, ...files]);
  const id = run("gh", ["release", "view", tag, "--repo", REPO, "--json", "databaseId", "--jq", ".databaseId"], { capture: true }).stdout.trim();
  const remote = JSON.parse(run("gh", ["api", `repos/${REPO}/releases/${id}`], { capture: true }).stdout);
  const damaged = damagedAsset(remote, files);
  if (damaged) return `${basename(damaged)} was not uploaded intact; ${tag} stays a draft`;
  run("gh", ["release", "edit", tag, "--repo", REPO, "--draft=false", ...NOT_LATEST]);
  return null;
}
