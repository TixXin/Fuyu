import { NAMES } from "../package.mjs";

export const IDENTITIES = {
  dev: { ...NAMES.dev, chineseName: "浮屿 Dev" },
  next: { ...NAMES.next, chineseName: "浮屿" },
  release: { ...NAMES.release, chineseName: "浮屿" },
};

export const MINIMUM_SYSTEM = "15.0";
export const LANGUAGES = ["en", "zh-Hans"];
const ACTION = "com.tixxin.fuyu.action";

export function places(identity) {
  return {
    program: `Contents/MacOS/${identity.binary}`,
    command: "Contents/MacOS/fuyu-cli",
    adapter: "Contents/Frameworks/MediaRemoteAdapter.framework",
    icon: "Contents/Resources/icon.icns",
    description: "Contents/Info.plist",
    kind: "Contents/PkgInfo",
    texts: Object.fromEntries(LANGUAGES.map((language) => [language, `Contents/Resources/${language}.lproj/InfoPlist.strings`])),
  };
}

function reasons(identity) {
  const en = identity.productName;
  const zh = /\w$/.test(identity.chineseName) ? `${identity.chineseName} ` : identity.chineseName;
  const folder = (english, chinese) => [
    `${en} and its plugins open, search or save files ${english} when you ask them to.`,
    `${zh}和它的插件在你要用到${chinese}的文件时，才打开、查找或保存它们。`,
  ];
  return {
    NSAppleEventsUsageDescription: [
      `${en} switches to the right Terminal, iTerm2 or Ghostty tab for an AI session, and controls Apple Music or Spotify when the system media service is unavailable.`,
      `${zh}用它切到 AI 会话所在的终端、iTerm2 或 Ghostty 标签页，并在系统媒体服务不可用时控制 Apple Music 或 Spotify。`,
    ],
    NSLocalNetworkUsageDescription: [
      `${en} connects to another device on this network only when an address you set leads there, such as that of a proxy or an AI service.`,
      `只有你填的地址在这个网络里（比如代理或 AI 服务的地址），${zh}才会连接那台设备。`,
    ],
    NSMicrophoneUsageDescription: [
      `${en} records from the microphone only when you start a recording in one of its plugins.`,
      `只有你在插件里开始录音时，${zh}才会使用麦克风。`,
    ],
    NSDesktopFolderUsageDescription: folder("on your desktop", "桌面上"),
    NSDocumentsFolderUsageDescription: folder("in your Documents folder", "“文稿”文件夹里"),
    NSDownloadsFolderUsageDescription: folder("in your Downloads folder", "“下载”文件夹里"),
  };
}

function kinds(identity) {
  const plugin = `${identity.productName} Plugin Package`;
  const opens = (name, extension, rank) => ({
    CFBundleTypeExtensions: [extension],
    CFBundleTypeName: name,
    CFBundleTypeRole: "Viewer",
    LSHandlerRank: rank,
  });
  if (!identity.replacesOld) return { names: { [plugin]: `${identity.chineseName} 插件包` }, keys: { CFBundleDocumentTypes: [opens(plugin, "fuyu", "Alternate")] } };
  const action = "Fuyu Action";
  return {
    names: { [plugin]: "浮屿插件包", [action]: "浮屿动作" },
    keys: {
      CFBundleDocumentTypes: [opens(plugin, "fuyu", "Default"), { ...opens(action, "fuyuaction", "Owner"), LSItemContentTypes: [ACTION] }],
      UTExportedTypeDeclarations: [
        {
          UTTypeConformsTo: ["public.json"],
          UTTypeDescription: action,
          UTTypeIdentifier: ACTION,
          UTTypeTagSpecification: { "public.filename-extension": ["fuyuaction"], "public.mime-type": "application/vnd.fuyu.action+json" },
        },
      ],
      CFBundleURLTypes: [{ CFBundleURLName: identity.identifier, CFBundleURLSchemes: ["fuyu"] }],
    },
  };
}

export function infoPlist(identity, version) {
  return {
    CFBundleDevelopmentRegion: "en",
    CFBundleDisplayName: identity.displayName,
    CFBundleExecutable: identity.binary,
    CFBundleIconFile: "icon.icns",
    CFBundleIdentifier: identity.identifier,
    CFBundleInfoDictionaryVersion: "6.0",
    CFBundleLocalizations: LANGUAGES,
    CFBundleName: identity.displayName,
    CFBundlePackageType: "APPL",
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    LSHasLocalizedDisplayName: true,
    LSMinimumSystemVersion: MINIMUM_SYSTEM,
    LSUIElement: true,
    NSHighResolutionCapable: true,
    ...kinds(identity).keys,
    ...Object.fromEntries(Object.entries(reasons(identity)).map(([key, [english]]) => [key, english])),
  };
}

export function texts(identity) {
  const said = {
    CFBundleDisplayName: [identity.displayName, identity.chineseName],
    CFBundleName: [identity.displayName, identity.chineseName],
    ...reasons(identity),
    ...Object.fromEntries(Object.entries(kinds(identity).names).map(([english, chinese]) => [english, [english, chinese]])),
  };
  return Object.fromEntries(LANGUAGES.map((language, at) => [language, Object.fromEntries(Object.entries(said).map(([key, both]) => [key, both[at]]))]));
}

export function entitlements() {
  return { "com.apple.security.automation.apple-events": true, "com.apple.security.device.audio-input": true };
}

const escaped = (text) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

function node(value, indent) {
  if (typeof value === "boolean") return `${indent}<${value}/>`;
  if (typeof value === "string") return `${indent}<string>${escaped(value)}</string>`;
  const deeper = `${indent}  `;
  if (Array.isArray(value)) return [`${indent}<array>`, ...value.map((item) => node(item, deeper)), `${indent}</array>`].join("\n");
  const pairs = Object.entries(value).flatMap(([key, item]) => [`${deeper}<key>${escaped(key)}</key>`, node(item, deeper)]);
  return [`${indent}<dict>`, ...pairs, `${indent}</dict>`].join("\n");
}

export function toPlist(value) {
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    node(value, ""),
    "</plist>",
    "",
  ].join("\n");
}

export function toStrings(said) {
  const quoted = (text) => `"${text.replaceAll("\\", "\\\\").replaceAll('"', '\\"')}"`;
  return Object.entries(said).map(([key, text]) => `${quoted(key)} = ${quoted(text)};\n`).join("");
}
