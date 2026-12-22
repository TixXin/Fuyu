import { createHash } from "node:crypto";
import { createZip } from "../../../packages/plugin-manifest/src/zip.mjs";
import { ciRunTitle } from "../../../scripts/release/ci-artifact.mjs";

export const REVISION = "0123456789abcdef0123456789abcdef01234567";
export const MAIN_HEAD = "89abcdef0123456789abcdef0123456789abcdef";
export const LOGIN = "releaser";

export function goodView({ repo, id, workflow, version, revision = REVISION }) {
  return {
    id,
    path: `.github/workflows/${workflow}`,
    event: "workflow_dispatch",
    head_branch: "main",
    head_sha: MAIN_HEAD,
    display_title: ciRunTitle(workflow, version, revision),
    repository: { full_name: repo },
    head_repository: { full_name: repo },
    triggering_actor: { login: LOGIN },
    status: "completed",
    conclusion: "success",
  };
}

export function zipOf(files) {
  return createZip(Object.entries(files).map(([path, text]) => ({ path, data: Buffer.from(text) })));
}

export function withCiRun(base, { repo = "o/r", id, workflow, version, artifact, files = { "fuyu.exe": "exe" }, view = {}, compare = "identical", digest = null, calls = [] }) {
  const zip = zipOf(files);
  const recorded = digest ?? `sha256:${createHash("sha256").update(zip).digest("hex")}`;
  const ok = (value) => ({ status: 0, stdout: JSON.stringify(value), stderr: "" });
  const run = (command, args, options) => {
    if (command === "gh" && args[0] === "api") {
      const endpoint = args[1];
      if (endpoint === `repos/${repo}/actions/runs/${id}`) return calls.push("run view") && ok({ ...goodView({ repo, id, workflow, version }), ...view });
      if (endpoint === "user") return ok({ login: LOGIN });
      if (endpoint === `repos/${repo}/compare/${MAIN_HEAD}...main`) return ok({ status: compare });
      if (endpoint === `repos/${repo}/actions/runs/${id}/artifacts?per_page=100`) {
        return ok({ artifacts: [{ id: 99, name: artifact, expired: false, digest: recorded }] });
      }
    }
    return base(command, args, options);
  };
  const fetchZip = (fromRepo, artifactId) => {
    calls.push(`fetch ${fromRepo}#${artifactId}`);
    return zip;
  };
  return { run, fetchZip, calls };
}
