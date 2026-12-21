import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { errorText, isNativeError } from "../../../src/desktop/ui/i18n/nativeError.ts";
import * as errors from "../../../src/desktop/ui/i18n/sections/errors.ts";
import { getErrorMessage } from "../../../src/desktop/ui/utils/error.ts";

const zh = { errors: errors.zhCN };
const en = { errors: errors.en };
const nativeCodes = JSON.parse(readFileSync(new URL("../../../src/desktop/tauri/crates/fuyu-base/src/user_error_codes.json", import.meta.url), "utf8"));

test("a native error is worded in the island's language, what the service said after it", () => {
  const error = { code: "bark.status", args: { status: 500 }, detail: "busy", message: "Bark answered 500." };
  assert.equal(errorText(error, zh), "Bark 返回 500：busy");
  assert.equal(errorText(error, en), "Bark answered 500: busy");
  assert.equal(errorText({ code: "bark.noKey", message: "No Bark device key yet." }, zh), "还没有填 Bark 设备 Key。");
});

test("an unknown code falls back to its English message, and plain errors show as they are", () => {
  assert.equal(errorText({ code: "newer.code", detail: "x", message: "Something new." }, zh), "Something new：x");
  assert.equal(errorText({ code: "plain", message: "旧的报错" }, en), "旧的报错");
  assert.equal(errorText("还是字符串", en), "还是字符串");
  assert.equal(errorText(new Error("boom"), en), "boom");
  assert.equal(isNativeError({ code: 1, message: "x" }), false);
});

test("a missing sync folder is worded in the island's language with its path", () => {
  const error = { code: "sync.folderMissing", args: { path: "/Volumes/NAS/fuyu" }, message: "The sync folder /Volumes/NAS/fuyu is not there: No such file or directory (os error 2)" };
  assert.equal(errorText(error, zh), "找不到同步文件夹 /Volumes/NAS/fuyu，请确认网盘已挂载或移动硬盘已连接。");
  assert.match(errorText(error, en), /^The sync folder \/Volumes\/NAS\/fuyu cannot be found\./);
});

test("English text for logs reads the native error too", () => {
  assert.equal(getErrorMessage({ code: "bark.status", detail: "busy", message: "Bark answered 500." }), "Bark answered 500: busy");
  assert.equal(getErrorMessage("plain"), "plain");
});

test("both languages word every code", () => {
  assert.deepEqual(Object.keys(errors.zhCN.codes).sort(), Object.keys(errors.en.codes).sort());
});

test("every code the native side sends has its wording", () => {
  assert.equal(new Set(nativeCodes).size, nativeCodes.length);
  assert.deepEqual([...nativeCodes].sort(), Object.keys(errors.en.codes).sort());
});
