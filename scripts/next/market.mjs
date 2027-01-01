import { generateKeyPairSync } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { basename, dirname, join, normalize, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { collectFiles, packageDigest, sha256Hex } from "../../packages/plugin-manifest/src/package.mjs";
import { signDigest, signatureFileFor } from "../../packages/plugin-manifest/src/signature.mjs";
import { createZip } from "../../packages/plugin-manifest/src/zip.mjs";
import { publicKeyOf, signText } from "../../packages/plugin-market/src/keys.mjs";
import { parseToml } from "../check/toml.mjs";
import { nativePageIn, needsOf, strangersIn, webWindowIn } from "./market-needs.mjs";
import { picturesOf } from "./market-pictures.mjs";

const HERE = fileURLToPath(import.meta.url);
const ROOT = resolve(dirname(HERE), "..", "..");
const INDEX = "index.v4.json";
const REVOKED = "revoked.v4.json";
const PACKAGES = "packages";
const SIGNATURE = "fuyu-signature.json";
const REPOSITORY = "https://github.com/TixXin/fuyu";
const DAY = 24 * 60 * 60 * 1000;
const MOST_ICON = 16 * 1024;
const KEPT_VERSIONS = 5;
const PICTURES = "assets/market/";

const pictureName = (manifest, at, picture) => `${basename(manifest.id)}-${manifest.version}-${at + 1}.${picture.ending}`;

const HELP = `node scripts/next/market.mjs <做什么> [选项]

  keys    --out <目录>                造一套测试密钥和给开发版用的 market.json（要 --url）
  build   --plugins <目录> --out <市场目录> --packages-url <包的网址> --index-key <文件>
          [--revocation-key <文件>] [--release <json>]
          把编好的插件打包、签名、写进目录；没变的不动。撤下名单还没有时才要 --revocation-key
  revoke  --out <市场目录> --revocation-key <文件> [--entry <json>]
          [--take-back <编号>] [--others-need <版本>] [--index-key <文件>]
          撤下一个版本，或者放回来。不给 --index-key 就要再跑一次 build
  serve   --out <市场目录> --port <端口>   在本机开一个假市场

  --release 的 json：{ "@fuyu/timer": { "notes": {"zh","en"}, "urgent": false, "changesData": false } }
  --entry 的 json：{ "id": "2027-001", "name": "@fuyu/timer", "version": "1.0.0", "level": "disable", "reason": {"zh","en"} }`;

const read = (file) => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null);

function put(file, content) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(`${file}.new`, content);
  renameSync(`${file}.new`, file);
}

function seal(folder, name, document, key) {
  const text = `${JSON.stringify(document, null, 2)}\n`;
  put(join(folder, `${name}.sig`), `${JSON.stringify(signText(text, key), null, 2)}\n`);
  put(join(folder, name), text);
}

const after = (now, days) => new Date(now + days * DAY).toISOString();

export function revokedAfter(old, { now, add, takeBack, othersNeed }) {
  const entries = [...(old?.entries ?? [])];
  if (add) {
    if (entries.some((entry) => entry.id === add.id)) throw new Error(`编号 ${add.id} 用过了，换一个`);
    entries.push(add);
  }
  const withdrawn = [...(old?.withdrawn ?? [])];
  if (takeBack) {
    if (!entries.some((entry) => entry.id === takeBack)) throw new Error(`没有撤下过 ${takeBack}`);
    withdrawn.push({ id: takeBack });
  }
  const need = othersNeed ?? old?.othersNeed;
  return {
    format: 4,
    serial: (old?.serial ?? 0) + 1,
    generatedAt: new Date(now).toISOString(),
    expires: after(now, 90),
    entries,
    withdrawn,
    ...(need ? { othersNeed: need } : {}),
  };
}

function iconOf(files, manifest) {
  const file = files.find((one) => one.path === manifest.icon);
  if (!file) return manifest.icon;
  const drawn = file.data.toString("utf8").trim();
  return drawn.startsWith("<svg") && Buffer.byteLength(drawn) <= MOST_ICON ? drawn : "puzzle";
}

function runtimeOf({ runtime = "rust" }) {
  if (runtime !== "rust" && runtime !== "node") {
    throw new Error(`不认识的插件类型 runtime = ${JSON.stringify(runtime)}，只能写 "rust" 或 "node"`);
  }
  return runtime;
}

export function packed(folder, key) {
  const all = collectFiles(folder).filter((file) => file.path !== SIGNATURE);
  const files = all.filter((file) => !file.path.startsWith(PICTURES));
  const manifestFile = files.find((file) => file.path === "plugin.toml");
  if (!manifestFile) throw new Error(`${folder} 里没有 plugin.toml`);
  const manifest = parseToml(manifestFile.data.toString("utf8"));
  runtimeOf(manifest);
  const digest = packageDigest(files);
  const subject = { role: "market", name: manifest.id, version: manifest.version, digest };
  const signature = signatureFileFor({ name: manifest.id, version: manifest.version }, digest, [signDigest(subject, key)]);
  const signed = [...files, { path: SIGNATURE, data: Buffer.from(`${JSON.stringify(signature, null, 2)}\n`) }];
  const pictures = picturesOf(all.filter((file) => file.path.startsWith(PICTURES)));
  return { bytes: createZip(signed), manifest, icon: iconOf(files, manifest), pictures };
}

export function releaseOf({ bytes, manifest, icon, pictures = [] }, { packagesUrl, commit, now, about = {} }) {
  const base = packagesUrl.replace(/\/+$/, "");
  const file = `${basename(manifest.id)}-${manifest.version}.fuyu`;
  return {
    version: manifest.version,
    runtime: runtimeOf(manifest),
    repository: REPOSITORY,
    commit,
    ...(about.minFuyu ? { minFuyu: about.minFuyu } : {}),
    needs: needsOf(manifest),
    ...(manifest.part_of ? { partOf: manifest.part_of } : {}),
    ...(manifest.parts?.length ? { parts: manifest.parts } : {}),
    ...(manifest.requires?.length ? { requires: manifest.requires } : {}),
    ...(manifest.better_with?.length ? { betterWith: manifest.better_with.map(({ service, zh, en }) => ({ service, zh, en })) } : {}),
    ...(webWindowIn(manifest) ? { webWindow: about.webWindow ?? {} } : {}),
    ...(nativePageIn(manifest) ? { nativePage: about.nativePage ?? {} } : {}),
    provides: [...new Set(manifest.provides ?? [])].sort(),
    systems: about.systems ?? manifest.systems ?? [],
    url: `${base}/${file}`,
    sha256: sha256Hex(bytes),
    size: bytes.length,
    changesData: about.changesData ?? false,
    publishedAt: about.publishedAt ?? new Date(now).toISOString(),
    urgent: about.urgent ?? false,
    title: manifest.title,
    summary: manifest.summary,
    icon,
    categories: manifest.categories ?? [],
    license: manifest.license,
    notes: about.notes ?? { zh: "", en: "" },
    ...(pictures.length
      ? {
          pictures: pictures.map((picture, at) => ({
            url: `${base}/${pictureName(manifest, at, picture)}`,
            sha256: sha256Hex(picture.data),
            size: picture.data.length,
            width: picture.width,
            height: picture.height,
          })),
        }
      : {}),
  };
}

export function withRelease(plugins, id, release) {
  const others = plugins.filter((plugin) => plugin.id !== id);
  const mine = plugins.find((plugin) => plugin.id === id) ?? { id, publisher: { github: "TixXin", official: true }, versions: [] };
  if (mine.versions.some((one) => one.version === release.version)) return null;
  const versions = [release, ...mine.versions].slice(0, KEPT_VERSIONS);
  return [...others, { ...mine, versions }].sort((left, right) => (left.id < right.id ? -1 : 1));
}

export function indexAfter(old, { now, revokedSerial, plugins }) {
  for (const plugin of plugins) {
    for (const version of plugin.versions) runtimeOf(version);
  }
  return {
    format: 4,
    serial: (old?.serial ?? 0) + 1,
    generatedAt: new Date(now).toISOString(),
    expires: after(now, 7),
    revokedSerial,
    plugins,
  };
}

export function build({ from, out, packagesUrl, indexKey, revocationKey, releases = {}, commit, now = Date.now(), say = console.log }) {
  let revoked = read(join(out, REVOKED));
  const signer = revocationKey ? publicKeyOf(revocationKey).keyId : read(join(out, `${REVOKED}.sig`))?.keyId;
  if (publicKeyOf(indexKey).keyId === signer) throw new Error("签目录和签撤下名单的要是两把钥匙");
  if (!revoked) {
    if (!revocationKey) throw new Error("还没有撤下名单，第一次要给 --revocation-key");
    revoked = revokedAfter(null, { now });
    seal(out, REVOKED, revoked, revocationKey);
  }
  const old = read(join(out, INDEX));
  let plugins = old?.plugins ?? [];
  const folders = readdirSync(from).map((name) => join(from, name)).filter((folder) => existsSync(join(folder, "plugin.toml")));
  for (const folder of folders) {
    const one = packed(folder, indexKey);
    for (const name of strangersIn(one.manifest)) say(`${one.manifest.id} 用了认不出的名字 ${name}：主程序和 sdk 契约里都没有，看看是不是写错了`);
    const release = releaseOf(one, { packagesUrl, commit, now, about: releases[one.manifest.id] });
    const next = withRelease(plugins, one.manifest.id, release);
    const listed = plugins.find((plugin) => plugin.id === one.manifest.id)?.versions.find((version) => version.version === release.version);
    if (!next) {
      if (listed.sha256 !== release.sha256) say(`${one.manifest.id} ${release.version} 内容变了，版本号没变：没有放进去，先改版本号`);
      continue;
    }
    put(join(out, PACKAGES, basename(new URL(release.url).pathname)), one.bytes);
    one.pictures.forEach((picture, at) => put(join(out, PACKAGES, pictureName(one.manifest, at, picture)), picture.data));
    plugins = next;
    say(`${one.manifest.id} ${release.version} 放进去了，${Math.ceil(one.bytes.length / 1024)} KB`);
  }
  const index = indexAfter(old, { now, revokedSerial: revoked.serial, plugins });
  seal(out, INDEX, index, indexKey);
  return index;
}

export function revoke({ out, indexKey, revocationKey, add, takeBack, othersNeed, now = Date.now() }) {
  const revoked = revokedAfter(read(join(out, REVOKED)), { now, add, takeBack, othersNeed });
  const old = read(join(out, INDEX));
  if (indexKey && !old) throw new Error("还没有目录，先跑 build");
  seal(out, REVOKED, revoked, revocationKey);
  if (indexKey) seal(out, INDEX, indexAfter(old, { now, revokedSerial: revoked.serial, plugins: old.plugins }), indexKey);
  return revoked;
}

export function testKeys(out, url) {
  const made = {};
  for (const name of ["index", "revocation"]) {
    const { privateKey } = generateKeyPairSync("ed25519");
    put(join(out, `${name}-test.pem`), privateKey.export({ format: "pem", type: "pkcs8" }));
    made[name] = publicKeyOf(privateKey);
  }
  put(join(out, "market.json"), `${JSON.stringify({ folder: url, ...made }, null, 2)}\n`);
}

export function serve(folder, port, log = console.log) {
  const root = resolve(folder);
  const server = createServer((request, response) => {
    const file = normalize(join(root, decodeURIComponent(new URL(request.url, "http://localhost").pathname)));
    if (!file.startsWith(root + sep) || !existsSync(file) || !statSync(file).isFile()) return response.writeHead(404).end();
    const bytes = readFileSync(file);
    const from = Number(/^bytes=(\d+)-$/.exec(request.headers.range ?? "")?.[1] ?? 0);
    log(`${request.method} ${request.url}${from ? ` 从 ${from}` : ""}`);
    if (from >= bytes.length && from) return response.writeHead(416).end();
    const headers = { "content-length": bytes.length - from, "accept-ranges": "bytes" };
    if (from) headers["content-range"] = `bytes ${from}-${bytes.length - 1}/${bytes.length}`;
    response.writeHead(from ? 206 : 200, headers).end(bytes.subarray(from));
  });
  return new Promise((done) => {
    server.listen(port, "127.0.0.1", () => done(server));
  });
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: Object.fromEntries(
      ["plugins", "out", "url", "index-key", "revocation-key", "release", "entry", "take-back", "others-need", "packages-url", "port"].map((name) => [name, { type: "string" }]),
    ),
  });
  const need = (name) => values[name] ?? fail(`少了 --${name}`);
  const key = (name) => readFileSync(need(name), "utf8");
  const maybe = (name) => (values[name] ? key(name) : undefined);
  switch (positionals[0]) {
    case "keys":
      return testKeys(need("out"), need("url"));
    case "build": {
      const commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).trim();
      const index = build({
        from: need("plugins"),
        out: need("out"),
        packagesUrl: need("packages-url"),
        indexKey: key("index-key"),
        revocationKey: maybe("revocation-key"),
        releases: values.release ? read(values.release) : {},
        commit,
      });
      return console.log(`目录第 ${index.serial} 版，${index.plugins.length} 个插件，${index.expires.slice(0, 10)} 前要再跑一次`);
    }
    case "revoke": {
      const revoked = revoke({
        out: need("out"),
        indexKey: maybe("index-key"),
        revocationKey: key("revocation-key"),
        add: values.entry ? read(values.entry) : undefined,
        takeBack: values["take-back"],
        othersNeed: values["others-need"],
      });
      return console.log(`撤下名单第 ${revoked.serial} 版，${revoked.entries.length} 条`);
    }
    case "serve": {
      await serve(need("out"), Number(need("port")));
      return console.log(`假市场开在 http://127.0.0.1:${values.port}`);
    }
    default:
      return console.log(HELP);
  }
}

function fail(why) {
  throw new Error(why);
}

if (process.argv[1] && resolve(process.argv[1]) === HERE) {
  main().catch((error) => {
    console.error(error.message);
    process.exit(1);
  });
}
