export const IDENTITIES = {
  dev: {
    productName: "Fuyu Next",
    identifier: "com.tixxin.fuyu-next.dev",
    binary: "fuyu-next",
    publisher: "fuyu-next",
    shortcut: "${U+6D6E}${U+5C7F} Next",
    replacesOld: false,
  },
  release: {
    productName: "Fuyu",
    identifier: "com.tixxin.fuyu",
    binary: "fuyu",
    publisher: "tixxin",
    shortcut: null,
    replacesOld: true,
  },
};

export function hooks(identity) {
  const lines = [];
  if (identity.shortcut) lines.push(`!define SHORTCUTNAME "${identity.shortcut}"`);
  if (identity.replacesOld) lines.push("!macro NSIS_HOOK_PREINSTALL", '  RMDir /r "$INSTDIR\\plugins-v3"', "!macroend");
  return `${lines.join("\r\n")}\r\n`;
}

export function tauriConfig(identity, version, resources) {
  return {
    productName: identity.productName,
    version,
    identifier: identity.identifier,
    mainBinaryName: identity.binary,
    bundle: {
      active: true,
      publisher: identity.publisher,
      targets: ["nsis"],
      icon: ["icon.ico"],
      resources,
      windows: {
        webviewInstallMode: { type: "skip" },
        nsis: { template: "installer.nsi", installerHooks: "hooks.nsh", installerIcon: "icon.ico", uninstallerIcon: "icon.ico" },
      },
    },
  };
}

export function stubManifest(identity, version) {
  return [
    "[package]",
    `name = "${identity.binary}"`,
    `version = "${version}"`,
    'edition = "2024"',
    `description = "${identity.productName}"`,
    `authors = ["${identity.publisher}"]`,
    "publish = false",
    "",
    "[workspace]",
    "",
  ].join("\n");
}

export function portableMarker(identity) {
  return [
    `浮屿便携版：数据存在 ${identity.binary}.exe 旁边的 data 文件夹里。删掉这个文件就改用平常的数据文件夹。`,
    `Fuyu portable: data is kept in the data folder next to ${identity.binary}.exe. Delete this file to use the usual data folder.`,
    "",
  ].join("\r\n");
}
