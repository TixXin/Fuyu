import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtemp, open, readFile, rename, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const output = fileURLToPath(new URL("../../src/fuyu/app/market/src/node/pins.json", import.meta.url));
const targets = ["win-x64", "win-arm64", "darwin-x64", "darwin-arm64"];
const tar = process.platform === "linux" ? "bsdtar" : "tar";
const [ring, ...versions] = process.argv.slice(2);
const usage = "用法 node scripts/next/node-runtime.mjs <已核对的 Node 发布公钥环.gpg> <版本[:协议号]> [可退回的旧版本[:协议号] ...]";
if (!ring || !versions.length) throw new Error(usage);

function parse(spec) {
  const match = /^((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))(?::([1-9]\d*))?$/.exec(spec);
  if (!match || Number(match[2]) > 0xffffffff) throw new Error(usage);
  return { version: match[1], protocol: Number(match[2] ?? 1) };
}

async function download(folder, version, name, limit) {
  const url = `https://nodejs.org/dist/v${version}/${name}`;
  const response = await fetch(url, { redirect: "error", signal: AbortSignal.timeout(1200000) });
  if (response.status !== 200 || !response.body) throw new Error(`${url} 返回 ${response.status}`);
  const path = join(folder, name);
  const file = await open(path, "wx");
  const digest = createHash("sha256");
  let size = 0;
  try {
    for await (const piece of response.body) {
      size += piece.length;
      if (size > limit) throw new Error(`${name} 过大`);
      digest.update(piece);
      await file.writeFile(piece);
    }
  } finally {
    await file.close();
  }
  return { path, size, sha256: digest.digest("hex") };
}

function gitPath(path) {
  if (process.platform !== "win32") return path;
  return path.replaceAll("\\", "/").replace(/^([A-Za-z]):/, (_, drive) => "/" + drive.toLowerCase());
}

async function signedSums(folder, version) {
  const list = await download(folder, version, "SHASUMS256.txt", 1 << 20);
  const signature = await download(folder, version, "SHASUMS256.txt.sig", 1 << 20);
  const args = ["--homedir", folder, "--keyring", resolve(ring), signature.path, list.path].map(gitPath);
  execFileSync("gpgv", args, { stdio: "inherit" });
  return (await readFile(list.path, "utf8")).split(/\r?\n/);
}

function checkProgram(program, target) {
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

async function packageFor(folder, version, sums, target) {
  const stem = `node-v${version}-${target}`;
  const windows = target.startsWith("win-");
  const name = stem + (windows ? ".zip" : ".tar.xz");
  const member = stem + (windows ? "/node.exe" : "/bin/node");
  const matches = sums.map(line => /^([0-9a-f]{64})\s+\*?(.+)$/.exec(line)).filter(match => match?.[2] === name);
  if (matches.length !== 1) throw new Error(`官方校验表里找不到唯一的 ${name}`);
  const { path, size, sha256 } = await download(folder, version, name, 200 << 20);
  if (sha256 !== matches[0][1]) throw new Error(`${name} 的 SHA-256 不符`);
  const listing = execFileSync(tar, ["-tvf", path, member], { encoding: "utf8" }).trimEnd();
  if (!listing.startsWith("-") || listing.includes("\n") || !listing.endsWith(" " + member) || (!windows && listing[3] !== "x")) {
    throw new Error(`${member} 不是唯一的普通文件`);
  }
  const program = execFileSync(tar, ["-xOf", path, member], { maxBuffer: 256 << 20 });
  checkProgram(program, target);
  const programSha256 = createHash("sha256").update(program).digest("hex");
  return { target, size, sha256, programSha256 };
}

const releases = versions.map(parse);
const table = [];
for (const { version, protocol } of releases) {
  if (table.length && table.at(-1).version.localeCompare(version, "en", { numeric: true }) <= 0) {
    throw new Error("请按从新到旧的顺序写版本，不要重复");
  }
  const folder = await mkdtemp(join(tmpdir(), "fuyu-node-"));
  try {
    const sums = await signedSums(folder, version);
    const packages = [];
    for (const target of targets) packages.push(await packageFor(folder, version, sums, target));
    table.push({ version, protocol, packages });
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}
const fresh = output + "." + process.pid + ".tmp";
try {
  await writeFile(fresh, JSON.stringify(table, null, 2) + "\n", { flag: "wx" });
  await rename(fresh, output);
} finally {
  await rm(fresh, { force: true });
}
console.log(`已核对官方签名和归档，写入 ${output}`);
