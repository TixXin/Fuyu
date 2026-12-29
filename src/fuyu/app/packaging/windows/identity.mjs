import { NAMES } from "../package.mjs";

export const IDENTITIES = {
  dev: { ...NAMES.dev, publisher: "fuyu-next", shortcut: "${U+6D6E}${U+5C7F} Dev" },
  next: { ...NAMES.next, publisher: "tixxin", shortcut: "${U+6D6E}${U+5C7F} Next" },
  release: { ...NAMES.release, publisher: "tixxin", shortcut: null },
};

const NOTIFY = "  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'";

const ASSOCIATIONS = [
  { ext: ["fuyu"], name: "Fuyu Plugin Package", description: "Fuyu Plugin Package" },
  { ext: ["fuyuaction"], name: "Fuyu Action", description: "Fuyu Action" },
];

function candidate(identity) {
  const prog = `${identity.productName.replaceAll(" ", "")}.Plugin`;
  const key = `Software\\Classes\\${prog}`;
  const list = "Software\\Classes\\.fuyu\\OpenWithProgids";
  return [
    "!macro NSIS_HOOK_POSTINSTALL",
    `  WriteRegStr HKCU "${key}" "" "${identity.productName} plugin package"`,
    `  WriteRegStr HKCU "${key}\\DefaultIcon" "" "$INSTDIR\\${identity.binary}.exe,0"`,
    `  WriteRegStr HKCU "${key}\\shell\\open\\command" "" '"$INSTDIR\\${identity.binary}.exe" "%1"'`,
    `  WriteRegStr HKCU "${list}" "${prog}" ""`,
    NOTIFY,
    "!macroend",
    "!macro NSIS_HOOK_PREUNINSTALL",
    `  DeleteRegValue HKCU "${list}" "${prog}"`,
    `  DeleteRegKey HKCU "${key}"`,
    NOTIFY,
    "!macroend",
  ];
}

export function hooks(identity) {
  const lines = ["!define FUYU_UNINSTALL_CLEANUP"];
  if (identity.shortcut) lines.push(`!define SHORTCUTNAME "${identity.shortcut}"`);
  if (identity.replacesOld) lines.push("!macro NSIS_HOOK_PREINSTALL", '  RMDir /r "$INSTDIR\\plugins-v3"', '  Delete "$INSTDIR\\bin\\*.old"', "!macroend");
  else lines.push(...candidate(identity));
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
      ...(identity.replacesOld ? { fileAssociations: ASSOCIATIONS } : {}),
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
