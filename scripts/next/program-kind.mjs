export function checkProgram(program, target) {
  const windows = target.startsWith("win-");
  const arm = target.endsWith("-arm64");
  if (program.length < 64) throw new Error(`${target} 的程序太短`);
  if (windows) {
    const offset = program.readUInt32LE(60);
    if (program.readUInt16LE() === 0x5a4d && offset + 6 <= program.length &&
        program.readUInt32LE(offset) === 0x4550 && program.readUInt16LE(offset + 4) === (arm ? 0xaa64 : 0x8664)) return;
  } else if (program.readUInt32LE() === 0xfeedfacf && program.readUInt32LE(4) === (arm ? 0x0100000c : 0x01000007)) {
    return;
  }
  throw new Error(`程序格式或处理器与 ${target} 不符`);
}
