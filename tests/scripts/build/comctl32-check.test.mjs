import assert from "node:assert/strict";
import test from "node:test";
import { cargoExecutables, comctl32Problems, inspectExe } from "../../../scripts/release/comctl32-check.mjs";

const SECTION_RVA = 0x1000;
const SECTION_RAW = 0x200;

function fakeExe({ imports = {}, delayed = {}, wide = true, directoryCount = 16, delayByAddress = false }) {
  const imageBase = wide ? 0x140000000n : 0x400000n;
  const thunkSize = wide ? 8 : 4;
  const section = Buffer.alloc(0x2000);
  let cursor = 0;
  const alloc = (size) => {
    const at = cursor;
    cursor += Math.ceil(size / 8) * 8;
    return at;
  };
  const rva = (at) => SECTION_RVA + at;
  const text = (value) => {
    const at = alloc(value.length + 1);
    section.write(value, at, "latin1");
    return at;
  };
  const thunks = (names, base = 0n) => {
    const at = alloc((names.length + 1) * thunkSize);
    names.forEach((name, i) => {
      const ordinalFlag = wide ? 1n << 63n : 1n << 31n;
      const value = name.startsWith("#") ? ordinalFlag | BigInt(name.slice(1)) : base + BigInt(rva(text(`\0\0${name}`)));
      if (wide) section.writeBigUInt64LE(value, at + i * thunkSize);
      else section.writeUInt32LE(Number(value), at + i * thunkSize);
    });
    return at;
  };
  const directories = {};
  const dlls = Object.entries(imports);
  if (dlls.length) {
    const table = alloc((dlls.length + 1) * 20);
    dlls.forEach(([dll, names], i) => {
      const lookup = rva(thunks(names));
      section.writeUInt32LE(lookup, table + i * 20);
      section.writeUInt32LE(rva(text(dll)), table + i * 20 + 12);
      section.writeUInt32LE(lookup, table + i * 20 + 16);
    });
    directories[1] = rva(table);
  }
  const lazy = Object.entries(delayed);
  if (lazy.length) {
    const base = delayByAddress ? imageBase : 0n;
    const table = alloc((lazy.length + 1) * 32);
    lazy.forEach(([dll, names], i) => {
      section.writeUInt32LE(delayByAddress ? 0 : 1, table + i * 32);
      section.writeUInt32LE(Number(base + BigInt(rva(text(dll)))), table + i * 32 + 4);
      section.writeUInt32LE(Number(base + BigInt(rva(thunks(names, base)))), table + i * 32 + 16);
    });
    directories[13] = rva(table);
  }
  const optional = 0x58;
  const optionalSize = wide ? 240 : 224;
  const dirs = optional + (wide ? 112 : 96);
  const sectionTable = optional + optionalSize;
  const headers = Buffer.alloc(SECTION_RAW);
  headers.writeUInt16LE(0x5a4d, 0);
  headers.writeUInt32LE(0x40, 0x3c);
  headers.writeUInt32LE(0x4550, 0x40);
  headers.writeUInt16LE(wide ? 0x8664 : 0x14c, 0x44);
  headers.writeUInt16LE(1, 0x46);
  headers.writeUInt16LE(optionalSize, 0x54);
  headers.writeUInt16LE(wide ? 0x20b : 0x10b, optional);
  if (wide) headers.writeBigUInt64LE(imageBase, optional + 24);
  else headers.writeUInt32LE(Number(imageBase), optional + 28);
  headers.writeUInt32LE(directoryCount, optional + (wide ? 108 : 92));
  for (const [index, address] of Object.entries(directories)) headers.writeUInt32LE(address, dirs + Number(index) * 8);
  headers.write(".rdata", sectionTable, "latin1");
  headers.writeUInt32LE(section.length, sectionTable + 8);
  headers.writeUInt32LE(SECTION_RVA, sectionTable + 12);
  headers.writeUInt32LE(section.length, sectionTable + 16);
  headers.writeUInt32LE(SECTION_RAW, sectionTable + 20);
  return Buffer.concat([headers, section]);
}

const problemsOf = (exe) => comctl32Problems(inspectExe(fakeExe(exe)));

test("an exe that imports GetWindowSubclass or TaskDialogIndirect from comctl32 at load time fails (#1623)", () => {
  const problems = problemsOf({
    imports: { "KERNEL32.dll": ["ExitProcess"], "comctl32.dll": ["GetWindowSubclass", "DefSubclassProc", "TaskDialogIndirect", "SetWindowSubclass"] },
  });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /imported at load time with v6-only functions \(GetWindowSubclass, TaskDialogIndirect\)/);
});

test("a delay-loaded v6-only comctl32 function other than TaskDialogIndirect fails", () => {
  const problems = problemsOf({ delayed: { "comctl32.dll": ["GetWindowSubclass", "LoadIconMetric", "TaskDialogIndirect", "SetWindowSubclass"] } });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /delay-loaded with v6-only functions \(GetWindowSubclass, LoadIconMetric\)/);
});

test("comctl32 delay-loaded with TaskDialogIndirect, or imported only by names that v5 also exports, passes", () => {
  assert.deepEqual(problemsOf({
    imports: { "KERNEL32.dll": ["ExitProcess"] },
    delayed: { "comctl32.dll": ["TaskDialogIndirect", "SetWindowSubclass", "RemoveWindowSubclass", "DefSubclassProc"] },
  }), []);
  assert.deepEqual(problemsOf({
    imports: { "COMCTL32.dll": ["SetWindowSubclass", "DefSubclassProc", "RemoveWindowSubclass", "#411"] },
  }), []);
});

test("the reader returns what a 64-bit exe holds", () => {
  const info = inspectExe(fakeExe({ imports: { "USER32.dll": ["MessageBoxW", "#12"] }, delayed: { "comctl32.dll": ["TaskDialogIndirect"] } }));
  assert.deepEqual(info.imports, { "user32.dll": ["MessageBoxW", "#12"] });
  assert.deepEqual(info.delayImports, { "comctl32.dll": ["TaskDialogIndirect"] });
  assert.throws(() => inspectExe(Buffer.from("not an exe")), /not a Windows executable/);
});

test("the reader handles a 32-bit exe, including old delay-load descriptors that hold addresses", () => {
  for (const delayByAddress of [false, true]) {
    const info = inspectExe(fakeExe({
      wide: false,
      delayByAddress,
      imports: { "USER32.dll": ["MessageBoxW", "#12"] },
      delayed: { "comctl32.dll": ["GetWindowSubclass", "#410"] },
    }));
    assert.deepEqual(info.imports, { "user32.dll": ["MessageBoxW", "#12"] });
    assert.deepEqual(info.delayImports, { "comctl32.dll": ["GetWindowSubclass", "#410"] });
  }
});

test("data directories past NumberOfRvaAndSizes are not read", () => {
  const info = inspectExe(fakeExe({ directoryCount: 13, imports: { "USER32.dll": ["MessageBoxW"] }, delayed: { "comctl32.dll": ["GetWindowSubclass"] } }));
  assert.deepEqual(info.imports, { "user32.dll": ["MessageBoxW"] });
  assert.deepEqual(info.delayImports, {});
});

test("cargo --message-format=json output yields the executables of the named target only", () => {
  const messages = [
    JSON.stringify({ reason: "compiler-artifact", target: { name: "fuyu_lib" }, executable: null }),
    JSON.stringify({ reason: "compiler-artifact", target: { name: "fuyu_lib" }, executable: "C:\\t\\debug\\deps\\fuyu_lib-1.exe" }),
    JSON.stringify({ reason: "compiler-artifact", target: { name: "plugin_base" }, executable: "C:\\t\\debug\\deps\\plugin_base-2.exe" }),
    JSON.stringify({ reason: "build-finished", success: true }),
    "   Compiling fuyu v0.3.16",
  ].join("\r\n");
  assert.deepEqual(cargoExecutables(messages, "fuyu_lib"), ["C:\\t\\debug\\deps\\fuyu_lib-1.exe"]);
  assert.deepEqual(cargoExecutables(messages, "missing"), []);
});
