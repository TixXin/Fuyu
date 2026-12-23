import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";

const picker = { files: [], names: new Map() };
globalThis.__fuyuPicker = picker;

const STUBS = {
  expo: [
    "const picker = globalThis.__fuyuPicker;",
    "export const requireOptionalNativeModule = (name) => name === 'FuyuPush'",
    "  ? { displayName: (uri) => picker.names.get(uri) ?? null }",
    "  : null;",
  ].join("\n"),
  "expo-file-system": [
    "const picker = globalThis.__fuyuPicker;",
    "export class File {",
    "  constructor(uri, extra = {}) { this.uri = uri; Object.assign(this, extra); }",
    "  get name() { return decodeURIComponent(this.uri.split('/').pop()); }",
    "  static async pickFileAsync() {",
    "    return { canceled: false, result: picker.files.map((item) => new File(item.uri, { size: item.size, type: item.type })) };",
    "  }",
    "}",
    "export class Directory {}",
    "export const FileMode = {};",
    "export const Paths = {};",
  ].join("\n"),
  "expo-image-picker": "export const UIImagePickerPreferredAssetRepresentationMode = {};",
  "expo-sharing": "export {};",
  "react-native": 'export const Platform = { OS: "android" };',
};

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (Object.hasOwn(STUBS, specifier)) return { url: `fuyu-picker-stub:${specifier}`, shortCircuit: true };
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url.startsWith("fuyu-picker-stub:")) return { format: "module", source: STUBS[url.slice("fuyu-picker-stub:".length)], shortCircuit: true };
    return nextLoad(url, context);
  },
});

const { pickAttachmentsFromFiles } = await import("../../../src/mobile/src/core/pickSessionAttachments.ts");
const { pickFiles } = await import("../../../src/mobile/src/core/phoneFiles.ts");

const CONTENT = "content://com.android.providers.media.documents/document/document%3A40";
const RAW = "content://com.android.providers.downloads.documents/document/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2Fnotes.txt";
const LOCAL = "file:///var/mobile/Containers/Inbox/%E6%8A%A5%E5%91%8A.pdf";

test("files picked from an Android provider keep the name the user saw instead of the provider's internal id", async () => {
  picker.files = [
    { uri: CONTENT, size: 12, type: "application/pdf" },
    { uri: RAW, size: 3, type: "text/plain" },
    { uri: LOCAL, size: 5, type: "application/pdf" },
  ];
  picker.names = new Map([[CONTENT, "合同 v2.pdf"], [RAW, "notes.txt"]]);

  const picked = await pickAttachmentsFromFiles();
  assert.equal(picked.status, "picked");
  assert.deepEqual(picked.items.map((item) => item.name), ["合同 v2.pdf", "notes.txt", "报告.pdf"]);

  assert.deepEqual((await pickFiles()).map((source) => source.name), ["合同 v2.pdf", "notes.txt", "报告.pdf"]);
});

test("a provider that does not report a name still gives a usable attachment", async () => {
  picker.files = [{ uri: CONTENT, size: 12, type: "application/pdf" }];
  picker.names = new Map();
  const picked = await pickAttachmentsFromFiles();
  assert.deepEqual(picked.items.map((item) => item.name), ["document:40"]);
});
