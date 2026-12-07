import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export const COMCTL32_V6_ONLY = [
  "AttachScrollBars", "CCEnableScrollBar", "CCGetScrollInfo", "CCSetScrollInfo", "DPA_GetSize", "DSA_Clone",
  "DSA_GetSize", "DSA_Sort", "DetachScrollBars", "DllInstall", "DrawScrollBar", "DrawShadowText", "DrawSizeBox",
  "GetWindowSubclass", "HIMAGELIST_QueryInterface", "HandleScrollCmd", "ImageList_CoCreateInstance",
  "ImageList_DestroyShared", "ImageList_ReadEx", "ImageList_Resize", "ImageList_WriteEx", "LoadIconMetric",
  "LoadIconWithScaleDown", "PropertySheetInternalW", "QuerySystemGestureStatus", "ScrollBar_Menu",
  "ScrollBar_MouseMove", "SizeBoxHwnd", "TaskDialog", "TaskDialogIndirect", "TaskDialogInternal",
];

export const DELAY_LOADED_V6_ALLOWED = ["TaskDialogIndirect"];

function layout(buf) {
  if (buf.length < 64 || buf.readUInt16LE(0) !== 0x5a4d) throw new Error("not a Windows executable (no MZ header)");
  const pe = buf.readUInt32LE(0x3c);
  if (buf.readUInt32LE(pe) !== 0x4550) throw new Error("not a Windows executable (no PE header)");
  const sectionCount = buf.readUInt16LE(pe + 6);
  const optional = pe + 24;
  const optionalSize = buf.readUInt16LE(pe + 20);
  const wide = buf.readUInt16LE(optional) === 0x20b;
  const imageBase = wide ? Number(buf.readBigUInt64LE(optional + 24)) : buf.readUInt32LE(optional + 28);
  const directoryCount = buf.readUInt32LE(optional + (wide ? 108 : 92));
  const dirs = optional + (wide ? 112 : 96);
  const directory = (index) =>
    index < directoryCount ? { rva: buf.readUInt32LE(dirs + index * 8), size: buf.readUInt32LE(dirs + index * 8 + 4) } : { rva: 0, size: 0 };
  const sections = [];
  for (let i = 0, at = optional + optionalSize; i < sectionCount; i += 1, at += 40) {
    sections.push({
      rva: buf.readUInt32LE(at + 12),
      size: Math.max(buf.readUInt32LE(at + 8), buf.readUInt32LE(at + 16)),
      raw: buf.readUInt32LE(at + 20),
    });
  }
  const offset = (rva) => {
    const section = sections.find((s) => rva >= s.rva && rva < s.rva + s.size);
    if (!section) throw new Error(`RVA 0x${rva.toString(16)} is outside every section`);
    return rva - section.rva + section.raw;
  };
  return { wide, imageBase, directory, offset };
}

function cString(buf, at) {
  const end = buf.indexOf(0, at);
  return buf.toString("latin1", at, end < 0 ? buf.length : end);
}

function thunkNames(buf, pe, rva, base = 0) {
  const names = [];
  const step = pe.wide ? 8 : 4;
  for (let at = pe.offset(rva); ; at += step) {
    const value = pe.wide ? buf.readBigUInt64LE(at) : BigInt(buf.readUInt32LE(at));
    if (value === 0n) return names;
    const byOrdinal = pe.wide ? value >> 63n : value >> 31n;
    names.push(byOrdinal ? `#${Number(value & 0xffffn)}` : cString(buf, pe.offset(Number(value & 0x7fffffffn) - base) + 2));
  }
}

function imports(buf, pe) {
  const dir = pe.directory(1);
  const table = {};
  if (!dir.rva) return table;
  for (let at = pe.offset(dir.rva); ; at += 20) {
    const lookup = buf.readUInt32LE(at);
    const name = buf.readUInt32LE(at + 12);
    const thunks = buf.readUInt32LE(at + 16);
    if (!name && !thunks) return table;
    const dll = cString(buf, pe.offset(name)).toLowerCase();
    table[dll] = [...(table[dll] ?? []), ...thunkNames(buf, pe, lookup || thunks)];
  }
}

function delayImports(buf, pe) {
  const dir = pe.directory(13);
  const table = {};
  if (!dir.rva) return table;
  for (let at = pe.offset(dir.rva); ; at += 32) {
    const base = buf.readUInt32LE(at) & 1 ? 0 : pe.imageBase;
    const name = buf.readUInt32LE(at + 4);
    const lookup = buf.readUInt32LE(at + 16);
    if (!name) return table;
    const dll = cString(buf, pe.offset(name - base)).toLowerCase();
    table[dll] = [...(table[dll] ?? []), ...thunkNames(buf, pe, lookup - base, base)];
  }
}

export function inspectExe(buf) {
  const pe = layout(buf);
  return { imports: imports(buf, pe), delayImports: delayImports(buf, pe) };
}

export function comctl32Problems({ imports: table, delayImports: delayed = {} }) {
  const problems = [];
  const v6Only = (table["comctl32.dll"] ?? []).filter((name) => COMCTL32_V6_ONLY.includes(name));
  if (v6Only.length) {
    problems.push(`comctl32.dll is imported at load time with v6-only functions (${v6Only.join(", ")}); Windows refuses to start the exe whenever comctl32 v6 is not active (#1623)`);
  }
  const lazyV6Only = (delayed["comctl32.dll"] ?? []).filter(
    (name) => COMCTL32_V6_ONLY.includes(name) && !DELAY_LOADED_V6_ALLOWED.includes(name),
  );
  if (lazyV6Only.length) {
    problems.push(`comctl32.dll is delay-loaded with v6-only functions (${lazyV6Only.join(", ")}); their first call crashes with 0xC06D007F whenever comctl32 v6 is not active (#1623). Only ${DELAY_LOADED_V6_ALLOWED.join(", ")} (tauri's WebView2 error dialog) may stay`);
  }
  return problems;
}

export function cargoExecutables(messages, target) {
  return messages
    .split(/\r?\n/)
    .filter((line) => line.startsWith("{"))
    .map((line) => JSON.parse(line))
    .filter((message) => message.reason === "compiler-artifact" && message.target?.name === target && message.executable)
    .map((message) => message.executable);
}

export function checkExe(path) {
  return comctl32Problems(inspectExe(readFileSync(path)));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  const fromCargo = args[0] === "--cargo-artifacts";
  const paths = fromCargo ? cargoExecutables(readFileSync(0, "utf8"), args[1]) : args;
  if (!paths.length) {
    console.error(
      fromCargo
        ? `no executable for target ${args[1]} in the cargo messages on stdin`
        : "usage: node scripts/release/comctl32-check.mjs <exe…> | --cargo-artifacts <target> < cargo-messages.json",
    );
    process.exit(2);
  }
  let failed = false;
  for (const path of paths) {
    const problems = checkExe(path);
    for (const problem of problems) console.error(`::error::${path}: ${problem}`);
    if (!problems.length) console.log(`${path}: no v6-only comctl32 import at load time or delay-loaded beyond ${DELAY_LOADED_V6_ALLOWED.join(", ")}`);
    failed ||= problems.length > 0;
  }
  process.exit(failed ? 1 : 0);
}
