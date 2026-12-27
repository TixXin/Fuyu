import { execFileSync } from "node:child_process"
import { createHash, generateKeyPairSync, sign } from "node:crypto"
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from "node:fs"
import { createServer } from "node:http"
import { dirname, join } from "node:path"
import { crc32 } from "node:zlib"

const sha256 = bytes => createHash("sha256").update(bytes).digest("hex")
const files = new Map()
const fixture = process.argv[2]

function zip(entries) {
  const body = [], directory = []
  let offset = 0
  for (const [name, content] of entries) {
    const path = Buffer.from(name), bytes = Buffer.from(content)
    const local = Buffer.alloc(30), central = Buffer.alloc(46)
    local.writeUInt32LE(0x04034b50)
    local.writeUInt16LE(20, 4)
    local.writeUInt32LE(crc32(bytes), 14)
    local.writeUInt32LE(bytes.length, 18)
    local.writeUInt32LE(bytes.length, 22)
    local.writeUInt16LE(path.length, 26)
    central.writeUInt32LE(0x02014b50)
    central.writeUInt16LE(20, 4)
    local.copy(central, 6, 4)
    central.writeUInt32LE(offset, 42)
    body.push(local, path, bytes)
    directory.push(central, path)
    offset += local.length + path.length + bytes.length
  }
  const end = Buffer.alloc(22), table = Buffer.concat(directory)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(entries.length, 8)
  end.writeUInt16LE(entries.length, 10)
  end.writeUInt32LE(table.length, 12)
  end.writeUInt32LE(offset, 16)
  return Buffer.concat([...body, table, end])
}

function standaloneNode() {
  const cache = process.env.RUNNER_TOOL_CACHE
  if (process.platform !== "darwin" || !cache || process.env.FUYU_NODE_PATH) return process.execPath
  const folder = join(cache, "node")
  if (!existsSync(folder)) return process.execPath
  const versions = readdirSync(folder).filter(v => /^\d+\.\d+\.\d+$/.test(v))
  versions.sort((a, b) => b.localeCompare(a, "en", { numeric: true }))
  return versions.map(v => join(folder, v, process.arch, "bin", "node")).find(existsSync) ?? process.execPath
}

function nodeArchive() {
  const windows = process.platform === "win32"
  const source = standaloneNode()
  const version = execFileSync(source, ["-p", "process.versions.node"], { encoding: "utf8" }).trim()
  const target = (windows ? "win-" : "darwin-") + process.arch
  const folder = "node-v" + version + "-" + target
  const member = folder + (windows ? "/node.exe" : "/bin/node")
  const file = folder + (windows ? ".zip" : ".tar.xz")
  let program = readFileSync(source)
  let bytes
  if (windows) {
    bytes = zip([[member, program]])
  } else {
    mkdirSync(dirname(member), { recursive: true })
    if (program.readUInt32LE() === 0xfeedfacf) {
      copyFileSync(source, member)
    } else {
      const arch = process.arch === "arm64" ? "arm64" : "x86_64"
      execFileSync("/usr/bin/lipo", [source, "-thin", arch, "-output", member])
      program = readFileSync(member)
    }
    execFileSync(member, ["--version"])
    execFileSync("/usr/bin/tar", ["-cJf", file, member], { env: { COPYFILE_DISABLE: "1", LC_ALL: "C" } })
    bytes = readFileSync(file)
  }
  const path = "/v" + version + "/" + file
  files.set(path, bytes)
  const pin = { target, size: bytes.length, sha256: sha256(bytes), programSha256: sha256(program) }
  return { path, table: [{ version, protocol: 1, packages: [pin] }] }
}

function publish(name, fields) {
  const pair = generateKeyPairSync("ed25519")
  const raw = pair.publicKey.export({ type: "spki", format: "der" }).subarray(-32)
  const keyId = sha256(raw).slice(0, 16)
  const bytes = Buffer.from(JSON.stringify({
    format: 4, serial: 1, generatedAt: "2026-12-24T00:00:00Z", expires: "2027-01-24T00:00:00Z", ...fields,
  }))
  const signature = sign(null, bytes, pair.privateKey).toString("base64")
  files.set(name, bytes)
  files.set(name + ".sig", Buffer.from(JSON.stringify({ keyId, signature })))
  return { keyId, publicKey: raw.toString("base64") }
}

function plugin(folder, name) {
  const id = "@fuyu/" + name
  const manifest = readFileSync(join(fixture, "plugin.toml"), "utf8").replace("@demo/counter", id)
  const script = readFileSync(join(fixture, "plugin.mjs"), "utf8").replace("Clicks ", name + " ")
  const bytes = zip([["plugin.toml", manifest], ["plugin.mjs", script], ["icon.svg", readFileSync(join(fixture, "icon.svg"))]])
  const path = "/" + name + ".fuyu"
  files.set(path, bytes)
  const title = { zh: name, en: name }
  const release = {
    version: "1.0.0", runtime: "node", repository: "https://github.com/TixXin/fuyu", commit: "0".repeat(40),
    url: folder + path, size: bytes.length, sha256: sha256(bytes), publishedAt: "2026-12-23T00:00:00Z",
    title, summary: title, icon: "puzzle",
  }
  return { id, publisher: { github: "TixXin", official: true }, versions: [release] }
}

const node = nodeArchive()
const server = createServer((req, res) => {
  const body = files.get(req.url)
  if (req.url === node.path) appendFileSync("downloads", "node\n")
  res.writeHead(body ? 200 : 404, { "Content-Length": body?.length ?? 0 })
  res.end(body)
})
server.listen(0, "127.0.0.1", () => {
  const folder = "http://127.0.0.1:" + server.address().port
  const plugins = ["sample-one", "sample-two"].map(name => plugin(folder, name))
  const index = publish("/index.v4.json", { revokedSerial: 1, plugins })
  const revocation = publish("/revoked.v4.json", { entries: [], withdrawn: [] })
  console.log(JSON.stringify({ place: { folder, index, revocation }, table: node.table }))
})
process.stdin.resume()
process.stdin.once("end", () => server.close())
