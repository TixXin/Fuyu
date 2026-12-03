import { spawnSync } from "node:child_process";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export function runGh(args, input) {
  const result = spawnSync("gh", args, { input, encoding: "utf8", maxBuffer: 1 << 26, windowsHide: true });
  if (result.error) return { status: 127, stdout: "", stderr: result.error.message };
  return { status: result.status ?? 1, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
}

export class GhError extends Error {
  constructor(args, result) {
    super(`gh ${args.slice(0, 3).join(" ")} failed: ${(result.stderr || result.stdout).trim().split("\n")[0]}`);
    this.status = result.status;
    this.notFound = /HTTP 404|Not Found/i.test(result.stderr);
  }
}

export function createGitHub(run = runGh, { wait = sleep } = {}) {
  const call = (args, input) => {
    const result = run(args, input);
    if (result.status !== 0) throw new GhError(args, result);
    return result.stdout;
  };
  const api = (path, { method = "GET", body } = {}) => {
    const args = ["api", "-X", method, path];
    if (body !== undefined) args.push("--input", "-");
    const text = call(args, body === undefined ? undefined : JSON.stringify(body));
    return text.trim() ? JSON.parse(text) : null;
  };
  const optional = (path) => {
    try {
      return api(path);
    } catch (error) {
      if (error instanceof GhError && error.notFound) return null;
      throw error;
    }
  };
  return {
    available() {
      const result = run(["auth", "status"]);
      return result.status === 0;
    },
    login: () => api("user").login,
    canPush: (repo) => Boolean(api(`repos/${repo}`)?.permissions?.push),
    hasCommit: (repo, sha) => optional(`repos/${repo}/commits/${sha}`) !== null,
    readFile(repo, path, ref = "main") {
      const found = optional(`repos/${repo}/contents/${path}?ref=${encodeURIComponent(ref)}`);
      if (!found) return null;
      return { sha: found.sha, text: Buffer.from(found.content ?? "", "base64").toString("utf8") };
    },
    async fork(repo) {
      const fork = api(`repos/${repo}/forks`, { method: "POST", body: {} }).full_name;
      for (let tries = 0; ; tries += 1) {
        try {
          api(`repos/${fork}/merge-upstream`, { method: "POST", body: { branch: "main" } });
          return fork;
        } catch (error) {
          if (tries >= 10) throw error;
          await wait(3000);
        }
      }
    },
    branchSha: (repo, branch) => api(`repos/${repo}/git/ref/heads/${branch}`).object.sha,
    createBranch: (repo, branch, sha) => api(`repos/${repo}/git/refs`, { method: "POST", body: { ref: `refs/heads/${branch}`, sha } }),
    putFile: (repo, path, { text, message, branch, sha }) =>
      api(`repos/${repo}/contents/${path}`, { method: "PUT", body: { message, branch, content: Buffer.from(text, "utf8").toString("base64"), ...(sha ? { sha } : {}) } }),
    openPullRequest: (repo, { head, base, title, body }) => call(["pr", "create", "--repo", repo, "--base", base, "--head", head, "--title", title, "--body-file", "-"], body).trim(),
  };
}
