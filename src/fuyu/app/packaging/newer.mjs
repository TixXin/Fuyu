import { compareVersions } from "../../../../scripts/release/channel.mjs";

const SITE = "https://fuyu.tix.xin/api/update";
const HUB = "https://github.com/TixXin/fuyu/releases";

export const PUBLISHED = {
  stable: [`${SITE}/stable/latest.json`, `${HUB}/latest/download/latest.json`],
  beta: [`${SITE}/beta/latest.json`, `${HUB}/download/beta-channel/latest.json`],
};

async function ask(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(20_000), headers: { "user-agent": "fuyu-packaging" } });
  if (!response.ok) throw new Error(`it answered ${response.status}`);
  return (await response.json()).version;
}

export async function refuseOlder(version, read = ask) {
  for (const [channel, addresses] of Object.entries(PUBLISHED)) {
    const answers = await Promise.allSettled(addresses.map(async (url) => String(await read(url)).replace(/^v/, "")));
    const published = answers.filter((answer) => answer.status === "fulfilled").map((answer) => answer.value);
    if (published.length === 0) {
      const why = answers.map((answer, index) => `${addresses[index]}: ${answer.reason?.message ?? answer.reason}`);
      throw new Error(`no release package: the published ${channel} version could not be read\n${why.join("\n")}`);
    }
    for (const other of published) {
      if (compareVersions(version, other) <= 0) {
        throw new Error(`no release package: ${version} is not newer than ${other}, which is published on the ${channel} channel; installs would update themselves back to it`);
      }
    }
  }
}
