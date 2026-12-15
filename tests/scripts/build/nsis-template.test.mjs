import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { WINDOWS_SHIPPED } from "../../../scripts/fuyu-cli/bundle.mjs";

const template = readFileSync(new URL("../../../src/desktop/tauri/windows/installer.nsi", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const config = JSON.parse(readFileSync(new URL("../../../src/desktop/tauri/tauri.conf.json", import.meta.url), "utf8"));

test("the NSIS template was copied from the installed Tauri CLI", () => {
  const cli = createRequire(import.meta.url)("@tauri-apps/cli/package.json").version;
  assert.match(template, new RegExp(`from tauri-cli v${cli.replace(/\./g, "\\.")} `), `copy the template of tauri-cli ${cli} and redo the "Fuyu:" changes`);
  assert.equal(config.bundle.windows.nsis.template, "windows/installer.nsi");
});

test("the NSIS template is pure ASCII so shortcut names do not depend on file encoding", () => {
  assert.ok(/^[\x00-\x7F]*$/.test(template));
});

test("PageLeaveReinstall and un.onInit propagate /REINSTALL before _?=$4", () => {
  assert.match(template, /\nVar ReinstallMode\n/);
  const pageLeaveStart = template.indexOf("Function PageLeaveReinstall\n");
  const pageLeaveEnd = template.indexOf("\nFunctionEnd", pageLeaveStart);
  assert.ok(pageLeaveStart >= 0 && pageLeaveEnd > pageLeaveStart);
  const pageLeave = template.slice(pageLeaveStart, pageLeaveEnd);

  const appendReinstall = pageLeave.indexOf('StrCpy $R1 "$R1 /REINSTALL"');
  const appendDir = pageLeave.indexOf('StrCpy $R1 "$R1 _?=$4"');
  assert.ok(appendReinstall > 0, "expected /REINSTALL to be appended in PageLeaveReinstall");
  assert.ok(appendReinstall < appendDir, "expected /REINSTALL to appear before _?=$4");

  const unInitStart = template.indexOf("Function un.onInit\n");
  const unInitEnd = template.indexOf("\nFunctionEnd", unInitStart);
  assert.ok(unInitStart >= 0 && unInitEnd > unInitStart);
  const unInit = template.slice(unInitStart, unInitEnd);
  assert.match(unInit, /\$\{GetOptions\} \$CMDLINE "\/REINSTALL" \$ReinstallMode/);
  assert.match(unInit, /StrCpy \$ReinstallMode 1/);
});

test("Section Uninstall runs --uninstall-cleanup after CheckIfAppIsRunning and before deleting binary or APPDATA", () => {
  const uninstallStart = template.indexOf("Section Uninstall\n");
  const uninstallEnd = template.indexOf("\nSectionEnd", uninstallStart);
  assert.ok(uninstallStart >= 0 && uninstallEnd > uninstallStart);
  const section = template.slice(uninstallStart, uninstallEnd);

  const checkRunning = section.indexOf('!insertmacro CheckIfAppIsRunning "$INSTDIR\\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"');
  const cleanupDeleteData = section.indexOf('ExecWait \'"$INSTDIR\\${MAINBINARYNAME}.exe" --uninstall-cleanup --delete-data\'');
  const cleanupKeepData = section.indexOf('ExecWait \'"$INSTDIR\\${MAINBINARYNAME}.exe" --uninstall-cleanup\'');
  const deleteBinary = section.indexOf('Delete "$INSTDIR\\${MAINBINARYNAME}.exe"');
  const rmAppData = section.indexOf('RmDir /r "$APPDATA\\${BUNDLEID}"');

  assert.ok(checkRunning >= 0, "expected CheckIfAppIsRunning in Section Uninstall");
  assert.ok(cleanupDeleteData > checkRunning, "expected --uninstall-cleanup --delete-data after CheckIfAppIsRunning");
  assert.ok(cleanupKeepData > cleanupDeleteData, "expected --uninstall-cleanup fallback branch");
  assert.ok(deleteBinary > cleanupKeepData, "expected main binary deletion after --uninstall-cleanup");
  assert.ok(rmAppData > deleteBinary, "expected $APPDATA removal after main binary deletion");

  const cleanupBlock = section.slice(checkRunning, deleteBinary);
  assert.match(cleanupBlock, /\$\{If\} \$UpdateMode <> 1/);
  assert.match(cleanupBlock, /\$\{AndIf\} \$ReinstallMode <> 1/);
  assert.match(cleanupBlock, /\$\{If\} \$DeleteAppDataCheckboxState = 1/);
});

test("Section Install cleans leftover bin\\*.old and routes only WINDOWS_SHIPPED through InstallBusyFile with compile-time guard", () => {
  const installStart = template.indexOf("Section Install\n");
  const installEnd = template.indexOf("\nSectionEnd", installStart);
  assert.ok(installStart >= 0 && installEnd > installStart);
  const section = template.slice(installStart, installEnd);

  const checkRunning = section.indexOf('!insertmacro CheckIfAppIsRunning "$INSTDIR\\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"');
  const cleanupOld = section.indexOf('!insertmacro CleanupOldBusyFiles "$INSTDIR\\bin"');
  const installResource = section.indexOf('!insertmacro InstallResource "{{this.[1]}}" "{{no-escape @key}}"');

  assert.ok(checkRunning >= 0);
  assert.ok(cleanupOld > checkRunning, "expected CleanupOldBusyFiles after CheckIfAppIsRunning");
  assert.ok(installResource > cleanupOld, "expected InstallResource after CleanupOldBusyFiles");

  const macroStart = template.indexOf("; Fuyu: busy-file-macros start");
  const macroEnd = template.indexOf("; Fuyu: busy-file-macros end");
  assert.ok(macroStart >= 0 && macroEnd > macroStart);
  const macros = template.slice(macroStart, macroEnd);
  const macrosCode = macros
    .split("\n")
    .filter((line) => !line.trim().startsWith(";"))
    .join("\n");

  const slashPath = WINDOWS_SHIPPED.replace(/\\/g, "/");
  const backslashPath = slashPath.replace(/\//g, "\\");

  assert.ok(!macrosCode.includes("/REBOOTOK"), "busy-file macros must not use /REBOOTOK");
  assert.ok(!macrosCode.includes("RebootFlag"), "busy-file macros must not touch RebootFlag");
  assert.ok(!macrosCode.includes("SetErrorLevel 2"), "InstallBusyFile must not abort passive/silent install with SetErrorLevel 2");
  assert.ok(!/\bQuit\b/.test(macrosCode), "InstallBusyFile must not Quit and skip remaining install steps");
  assert.match(macrosCode, /!macro InstallBusyFile[\s\S]*?Sleep\s+\d+[\s\S]*?DetailPrint[\s\S]*?File \/a "\/oname=\$\{target\}" "\$\{src\}"[\s\S]*?!macroend/);

  const installMacro = macros.match(/!macro InstallResource target src[\s\S]*?!macroend/)?.[0] ?? "";
  assert.ok(installMacro.includes(`!if "\${target}" == "${backslashPath}"`), `InstallResource must match ${backslashPath}`);
  assert.ok(installMacro.includes(`!else if "\${target}" == "${slashPath}"`), `InstallResource must match ${slashPath}`);
  assert.ok(installMacro.includes("!insertmacro AssertNotUnhandledExe"), "InstallResource must guard unhandled .exe resources at compile time");

  const uninstallMacro = macros.match(/!macro UninstallResource target[\s\S]*?!macroend/)?.[0] ?? "";
  assert.ok(uninstallMacro.includes(`!if "\${target}" == "${backslashPath}"`), `UninstallResource must match ${backslashPath}`);
  assert.ok(uninstallMacro.includes(`!else if "\${target}" == "${slashPath}"`), `UninstallResource must match ${slashPath}`);
  assert.ok(uninstallMacro.includes("!insertmacro AssertNotUnhandledExe"), "UninstallResource must guard unhandled .exe resources at compile time");

  assert.match(macros, /!macro AssertNotUnhandledExe target[\s\S]*?!error[\s\S]*?!macroend/);
});

test("Section Uninstall cleans bin\\*.old, routes bin\\fuyu.exe through UninstallResource, and keeps upstream RMDir \"$INSTDIR\"", () => {
  const uninstallStart = template.indexOf("Section Uninstall\n");
  const uninstallEnd = template.indexOf("\nSectionEnd", uninstallStart);
  assert.ok(uninstallStart >= 0 && uninstallEnd > uninstallStart);
  const section = template.slice(uninstallStart, uninstallEnd);

  const deleteBinary = section.indexOf('Delete "$INSTDIR\\${MAINBINARYNAME}.exe"');
  const cleanupOld = section.indexOf('!insertmacro CleanupOldBusyFiles "$INSTDIR\\bin"');
  const uninstallResource = section.indexOf('!insertmacro UninstallResource "{{this.[1]}}"');
  const upstreamAncestorRmDir = section.indexOf('RMDir /REBOOTOK "$INSTDIR\\\\{{this}}"');
  const rmInstDir = section.indexOf('RMDir "$INSTDIR"');

  assert.ok(deleteBinary >= 0);
  assert.ok(cleanupOld > deleteBinary, "expected CleanupOldBusyFiles after deleting main binary");
  assert.ok(uninstallResource > cleanupOld, "expected UninstallResource after CleanupOldBusyFiles");
  assert.ok(upstreamAncestorRmDir > uninstallResource, "expected upstream RMDir /REBOOTOK for resources_ancestors to remain intact");
  assert.ok(rmInstDir > upstreamAncestorRmDir, "expected plain RMDir \"$INSTDIR\" after resources_ancestors");
  assert.ok(!section.includes('RMDir /REBOOTOK "$INSTDIR"'), "Section Uninstall must not use RMDir /REBOOTOK \"$INSTDIR\"");
});
