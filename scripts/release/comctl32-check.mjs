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

function layout(buf) {
  if (buf.length < 64 || buf.readUInt16LE(0) !== 0x5a4d) throw new Error("not a Windows executable (no MZ header)");
  const pe = buf.readUInt32LE(0x3c);
  if (buf.readUInt32LE(pe) !== 0x4550) throw new Error("not a Windows executable (no PE header)");
  const sectionCount = buf.readUInt16LE(pe + 6);
  const optional = pe + 24;
  const optionalSize = buf.readUInt16LE(pe + 20);
  const wide = buf.readUInt16LE(optional) === 0x20b;
  const dirs = optional + (wide ? 112 : 96);
  const directory = (index) => ({ rva: buf.readUInt32LE(dirs + index * 8), size: buf.readUInt32LE(dirs + index * 8 + 4) });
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
  return { wide, directory, offset };
}

function cString(buf, at) {
  const end = buf.indexOf(0, at);
  return buf.toString("latin1", at, end < 0 ? buf.length : end);
}

function thunkNames(buf, pe, rva) {
  const names = [];
  const step = pe.wide ? 8 : 4;
  for (let at = pe.offset(rva); ; at += step) {
    const value = pe.wide ? buf.readBigUInt64LE(at) : BigInt(buf.readUInt32LE(at));
    if (value === 0n) return names;
    const byOrdinal = pe.wide ? value >> 63n : value >> 31n;
    names.push(byOrdinal ? `#${Number(value & 0xffffn)}` : cString(buf, pe.offset(Number(value & 0x7fffffffn)) + 2));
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
    const name = buf.readUInt32LE(at + 4);
    const lookup = buf.readUInt32LE(at + 16);
    if (!name) return table;
    const dll = cString(buf, pe.offset(name)).toLowerCase();
    table[dll] = [...(table[dll] ?? []), ...thunkNames(buf, pe, lookup)];
  }
}

export function inspectExe(buf) {
  const pe = layout(buf);
  return { imports: imports(buf, pe), delayImports: delayImports(buf, pe) };
}

export function comctl32Problems({ imports: table }) {
  const problems = [];
  const v6Only = (table["comctl32.dll"] ?? []).filter((name) => COMCTL32_V6_ONLY.includes(name));
  if (v6Only.length) {
    problems.push(`comctl32.dll is imported at load time with v6-only functions (${v6Only.join(", ")}); Windows refuses to start the exe whenever comctl32 v6 is not active (#1623)`);
  }
  return problems;
}

export function checkExe(path) {
  return comctl32Problems(inspectExe(readFileSync(path)));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const paths = process.argv.slice(2);
  if (!paths.length) {
    console.error("usage: node scripts/release/comctl32-check.mjs <exe…>");
    process.exit(2);
  }
  let failed = false;
  for (const path of paths) {
    const problems = checkExe(path);
    for (const problem of problems) console.error(`::error::${path}: ${problem}`);
    if (!problems.length) console.log(`${path}: no v6-only comctl32 import at load time`);
    failed ||= problems.length > 0;
  }
  process.exit(failed ? 1 : 0);
}
