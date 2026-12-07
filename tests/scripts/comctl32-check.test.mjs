import assert from "node:assert/strict";
import test from "node:test";
import { comctl32Problems, inspectExe } from "../../scripts/release/comctl32-check.mjs";

const SECTION_RVA = 0x1000;
const SECTION_RAW = 0x200;

function fakeExe({ imports = {}, delayed = {} }) {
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
  const thunks = (names) => {
    const at = alloc((names.length + 1) * 8);
    names.forEach((name, i) => {
      const value = name.startsWith("#") ? (1n << 63n) | BigInt(name.slice(1)) : BigInt(rva(text(`\0\0${name}`)));
      section.writeBigUInt64LE(value, at + i * 8);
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
    const table = alloc((lazy.length + 1) * 32);
    lazy.forEach(([dll, names], i) => {
      section.writeUInt32LE(1, table + i * 32);
      section.writeUInt32LE(rva(text(dll)), table + i * 32 + 4);
      section.writeUInt32LE(rva(thunks(names)), table + i * 32 + 16);
    });
    directories[13] = rva(table);
  }
  const headers = Buffer.alloc(SECTION_RAW);
  headers.writeUInt16LE(0x5a4d, 0);
  headers.writeUInt32LE(0x40, 0x3c);
  headers.writeUInt32LE(0x4550, 0x40);
  headers.writeUInt16LE(0x8664, 0x44);
  headers.writeUInt16LE(1, 0x46);
  headers.writeUInt16LE(240, 0x54);
  headers.writeUInt16LE(0x20b, 0x58);
  for (const [index, address] of Object.entries(directories)) headers.writeUInt32LE(address, 0x58 + 112 + Number(index) * 8);
  headers.write(".rdata", 0x148, "latin1");
  headers.writeUInt32LE(section.length, 0x148 + 8);
  headers.writeUInt32LE(SECTION_RVA, 0x148 + 12);
  headers.writeUInt32LE(section.length, 0x148 + 16);
  headers.writeUInt32LE(SECTION_RAW, 0x148 + 20);
  return Buffer.concat([headers, section]);
}

const problemsOf = (exe) => comctl32Problems(inspectExe(fakeExe(exe)));

test("an exe that imports GetWindowSubclass or TaskDialogIndirect from comctl32 at load time fails (#1623)", () => {
  const problems = problemsOf({
    imports: { "KERNEL32.dll": ["ExitProcess"], "comctl32.dll": ["GetWindowSubclass", "DefSubclassProc", "TaskDialogIndirect", "SetWindowSubclass"] },
  });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /GetWindowSubclass, TaskDialogIndirect/);
});

test("comctl32 delay-loaded, or imported only by names that v5 also exports, passes", () => {
  assert.deepEqual(problemsOf({
    imports: { "KERNEL32.dll": ["ExitProcess"] },
    delayed: { "comctl32.dll": ["GetWindowSubclass", "TaskDialogIndirect", "SetWindowSubclass"] },
  }), []);
  assert.deepEqual(problemsOf({
    imports: { "COMCTL32.dll": ["SetWindowSubclass", "DefSubclassProc", "RemoveWindowSubclass", "#411"] },
  }), []);
});

test("the reader returns what the exe holds", () => {
  const info = inspectExe(fakeExe({ imports: { "USER32.dll": ["MessageBoxW", "#12"] }, delayed: { "comctl32.dll": ["TaskDialogIndirect"] } }));
  assert.deepEqual(info.imports, { "user32.dll": ["MessageBoxW", "#12"] });
  assert.deepEqual(info.delayImports, { "comctl32.dll": ["TaskDialogIndirect"] });
  assert.throws(() => inspectExe(Buffer.from("not an exe")), /not a Windows executable/);
});
