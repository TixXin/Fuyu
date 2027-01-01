import { compareVersions } from "../channel.mjs";

export const WORKFLOW = "release-next-page.yml";
export const KEPT = 2;
export const SOURCES = {
  manifest: "src/fuyu/page/Cargo.toml",
  page: "src/fuyu/page/src/talk.rs",
  host: "src/fuyu/app/market/src/page.rs",
  pins: "src/fuyu/app/market/src/page/pins.json",
};

export const tagOf = (version) => `next-page-v${version}`;

export function planProblem({ version, protocol, hostProtocol, pins }) {
  if (protocol !== hostProtocol) return `the page program speaks protocol ${protocol} but Fuyu speaks ${hostProtocol}; change ${SOURCES.page} and ${SOURCES.host} together`;
  const newest = pins[0]?.version;
  if (newest && compareVersions(version, newest) <= 0) return `${version} is not newer than ${newest}; raise the version in ${SOURCES.manifest}`;
  return null;
}

export function nextPins(pins, { version, protocol, packages }) {
  return [{ version, protocol, packages }, ...pins.filter((pin) => pin.protocol === protocol && pin.version !== version)].slice(0, KEPT);
}

export function notes(version) {
  return [
    `Fuyu Next 画插件原生页面用的小程序，版本 ${version}。浮屿第一次用到时自己会下载，不用手动装。`,
    "",
    `The small program Fuyu Next uses to draw the native pages of plugins, version ${version}. Fuyu downloads it by itself when a page first needs it.`,
    "",
  ].join("\n");
}
