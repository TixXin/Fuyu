import { isMainThread, MessageChannel, Worker, workerData } from "node:worker_threads"
import { pathToFileURL } from "node:url"

const HELLO = 0, LOAD = 1, TURN = 2, STOP = 3, BYE = 4, PING = 5, CREDIT = 6
const PIECE = 10, ANSWER = 11, GONE = 12, LOG = 13, ENDED = 14
const READY = 16, PONG = 17, PUSH = 18, STOPPING = 19
const LIMIT = 4 << 20, ROOM = 8 << 20, COST = 1024, VERSION = 1
const tokens = /"[^"\\]*(?:\\.[^"\\]*)*"\s*:?|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g
const known = new Set(["start", "call", "done", "failed", "part", "cancel", "signal",
  "watch-failed", "gap", "render", "rows", "act", "command", "visible", "delivery", "closed", "settings", "stop", "saved"])

function decode(text) {
  const marked = text.replace(tokens, token => {
    if (token.startsWith('"')) {
      if (token.endsWith(":") || !/^"(?:~|\\u007[eE])/.test(token)) return token
      return '"~' + token.slice(1)
    }
    if (token.length < 16 || /[.eE]/.test(token)) return token
    if (token.length > 21) throw new RangeError("integer is too large")
    const n = BigInt(token)
    return n > 9007199254740991n || n < -9007199254740991n ? '"~' + token + '"' : token
  })
  return JSON.parse(marked, (_, value) => {
    if (typeof value !== "string" || !value.startsWith("~")) return value
    return value.startsWith("~~") ? value.slice(1) : BigInt(value.slice(1))
  })
}

function encode(value) {
  const text = JSON.stringify(value, (_, v) => {
    if (typeof v === "bigint") return "~" + v
    return typeof v === "string" && v.startsWith("~") ? "~" + v : v
  })
  return text.replace(tokens, token => {
    if (!token.startsWith('"~') || token.endsWith(":")) return token
    return token.startsWith('"~~') ? '"' + token.slice(2) : token.slice(2, -1)
  })
}

function compact(batch) {
  const changed = new Set()
  return batch.filter(message => {
    if (!message?.changed) return true
    const key = encode(message.changed)
    if (changed.has(key)) return false
    changed.add(key)
    return true
  })
}

async function plugin() {
  const { port, code, data, credit } = workerData
  delete workerData.port
  delete workerData.credit
  let turn, pending, busy = 0, failed = false
  let parse = decode, stringify = encode
  function fail(why) {
    if (failed) return
    failed = true
    port.postMessage({ why })
  }
  function send(batch, last) {
    if (failed) return false
    if (!Array.isArray(batch)) throw new TypeError("expected Outbound[]")
    let part = [], size = 2
    const pieces = []
    for (const message of compact(batch)) {
      const item = stringify(message)
      const bytes = Buffer.byteLength(item)
      if (bytes + 2 > LIMIT) return fail("Oversize")
      if (size + bytes + (part.length ? 1 : 0) > LIMIT) {
        pieces.push(Buffer.from("[" + part.join(",") + "]"))
        part = []
        size = 2
      }
      size += bytes + (part.length ? 1 : 0)
      part.push(item)
      if (pieces.length > 2) return fail("Oversize")
    }
    if (part.length || last) pieces.push(Buffer.from("[" + part.join(",") + "]"))
    const cost = pieces.reduce((n, b) => n + b.length + COST, 0)
    if (cost > ROOM) return fail("Oversize")
    if (Atomics.load(credit, 0) < cost) {
      if (last || ++busy >= 3) fail("Oversize")
      return false
    }
    busy = 0
    Atomics.sub(credit, 0, cost)
    pieces.forEach((body, i) => {
      const op = !last ? PUSH : i + 1 === pieces.length ? ANSWER : PIECE
      port.postMessage({ op, body })
    })
    return true
  }
  const push = batch => {
    if (!send(batch, false)) throw Object.assign(new Error("Node queue full"), { code: "busy" })
  }
  Object.assign(push, { push, dataDir: data })
  function dispatch(raw) {
    try {
      handle(raw)
    } catch (error) {
      fail(error?.code === "busy" ? "Oversize" : "Code")
    }
  }
  function handle(raw) {
    const bytes = Buffer.from(raw.buffer, raw.byteOffset, raw.length)
    const input = parse(bytes.toString("utf8", 4))
    if (!Array.isArray(input) || input.length !== bytes.readUInt32LE()) return fail("Code")
    const batch = [], replies = []
    for (const message of input) {
      const key = Object.keys(message)[0]
      if (known.has(key)) {
        batch.push(message)
      } else {
        const id = message[key]?.id
        if (id != null) replies.push({ failed: { id, failure: { code: "unsupported", message: "Unknown request" } } })
        else console.warn("Unknown Node plugin message")
      }
    }
    const result = batch.length ? turn(batch, push) : []
    if (result?.then) {
      Promise.resolve(result).then(value => {
        if (value != null) send(value, false) || fail("Oversize")
      }).catch(() => fail("Code"))
    } else if (result != null) {
      if (!Array.isArray(result)) return fail("Code")
      for (const reply of result) replies.push(reply)
    }
    send(replies, true)
  }
  port.on("message", message => {
    if (message === PING) {
      port.postMessage({ op: PONG, heap: process.memoryUsage().heapUsed })
    } else if (!turn) {
      pending = message
    } else {
      dispatch(message)
    }
  })
  try {
    const { default: entry, parseWire, stringifyWire } = await import(pathToFileURL(code).href)
    if (typeof entry?.createRuntime === "function") {
      parse = parseWire ?? decode
      stringify = stringifyWire ?? encode
      const runtime = entry.createRuntime({ push })
      turn = runtime.turn.bind(runtime)
    } else {
      turn = typeof entry === "function" ? entry : entry.turn.bind(entry)
    }
    port.postMessage({ op: READY })
  } catch {
    return fail("Load")
  }
  if (pending) dispatch(pending)
  pending = undefined
}

function host() {
  const slots = new Map()
  let ready = false
  function write(op, copy, body = Buffer.alloc(0)) {
    const frame = Buffer.allocUnsafe(9 + body.length)
    frame[0] = op
    frame.writeUInt32LE(copy, 1)
    frame.writeUInt32LE(body.length, 5)
    frame.set(body, 9)
    process.stdout.write(frame)
  }
  function json(op, copy, value) {
    write(op, copy, Buffer.from(JSON.stringify(value)))
  }
  function ended(copy, why) {
    slots.delete(copy)
    if (why) json(GONE, copy, { why, detail: "Node Worker " + why })
    write(ENDED, copy)
  }
  function terminate(slot, why) {
    if (slot.stopping) return
    slot.stopping = true
    slot.why = why
    write(STOPPING, slot.copy)
    slot.port.close()
    slot.worker.terminate().catch(() => {})
  }
  function load(copy, body) {
    const { code, data, memory_mb } = JSON.parse(body.toString())
    const { port1: port, port2 } = new MessageChannel()
    const credit = new Int32Array(new SharedArrayBuffer(4))
    credit[0] = ROOM
    let worker
    try {
      worker = new Worker(new URL(import.meta.url), {
        workerData: { port: port2, code, data, credit },
        transferList: [port2],
        stdout: true,
        stderr: true,
        resourceLimits: {
          maxOldGenerationSizeMb: memory_mb,
          maxYoungGenerationSizeMb: Math.min(16, Math.max(2, Math.floor(memory_mb / 4))),
          stackSizeMb: 4,
        },
      })
    } catch {
      port.close()
      port2.close()
      return ended(copy, "Load")
    }
    const slot = {
      worker, port, copy, credit, heap: 0, turning: false, loaded: false,
      silent: 0, at: performance.now(), beat: 0, logs: 0,
    }
    slots.set(copy, slot)
    const log = bytes => {
      if (!slot.stopping && ++slot.logs <= 10 && process.stdout.writableLength < 65536) {
        write(LOG, copy, bytes.subarray(0, 2048))
      }
    }
    worker.stdout.on("data", log)
    worker.stderr.on("data", log)
    worker.on("error", error => {
      const why = error?.code === "ERR_WORKER_OUT_OF_MEMORY" ? "Memory" : slot.loaded ? "Code" : "Load"
      terminate(slot, why)
    })
    worker.once("exit", () => {
      port.close()
      ended(copy, slot.stopping ? slot.why : slot.loaded ? "Code" : "Load")
    })
    port.on("message", ({ op, why, body, heap }) => {
      if (slot.stopping) return
      if (why) return terminate(slot, why)
      if (op === READY) {
        slot.loaded = true
      } else if (op === PONG) {
        slot.beat++
        slot.silent = 0
        slot.cpu = undefined
        slot.burned = 0
        slot.heap = heap
      } else if (op === ANSWER || op === PIECE || op === PUSH) {
        if (op !== PUSH && !slot.turning) return terminate(slot, "Code")
        if (body.length > LIMIT) return terminate(slot, "Oversize")
        if (op === ANSWER) slot.turning = false
        write(op, copy, body)
      } else {
        terminate(slot, "Code")
      }
    })
  }
  function check(slot, now) {
    if (slot.stopping) return
    const step = slot.turning || !slot.loaded || slot.silent ? 250 : 1000
    const gap = now - slot.at
    if (gap < step - 10) return
    slot.at = now
    if (slot.sent && slot.beat === slot.sent.beat) {
      if (gap > 2 * step) return
      slot.silent += gap
      if (slot.silent >= 18000 || (slot.silent >= 4500 && slot.burned >= 2700)) {
        return terminate(slot, "Endless")
      }
      if (!slot.probing && typeof slot.worker.cpuUsage === "function") {
        const beat = slot.beat
        slot.probing = true
        slot.worker.cpuUsage().then(({ user, system }) => {
          if (beat !== slot.beat) return
          const cpu = (user + system) / 1000
          slot.cpu ??= cpu
          slot.burned = cpu - slot.cpu
        }).catch(() => {}).finally(() => { slot.probing = false })
      }
      return
    }
    slot.sent = { beat: slot.beat }
    slot.port.postMessage(PING)
  }
  setInterval(() => {
    const now = performance.now()
    for (const slot of slots.values()) check(slot, now)
  }, 250).unref()
  function receive(op, copy, body) {
    if (op === BYE) process.exit(0)
    if (!ready) {
      if (op !== HELLO || body[0] !== VERSION) process.exit(1)
      ready = true
      return json(READY, 0, { version: VERSION, node: process.versions.node, features: ["worker", "push", "credit", "bigint"] })
    }
    if (op === PING) {
      const heaps = {}
      for (const slot of slots.values()) {
        heaps[slot.copy] = slot.heap
        slot.logs = 0
      }
      return json(PONG, 0, { rss: process.memoryUsage.rss(), heaps })
    }
    if (op === LOAD) return load(copy, body)
    const slot = slots.get(copy)
    if (!slot || slot.stopping) return
    if (op === STOP) return terminate(slot)
    if (op === CREDIT) return Atomics.add(slot.credit, 0, body.readUInt32LE() + COST)
    if (op !== TURN || slot.turning || body.length < 4) return terminate(slot, "Code")
    slot.turning = true
    slot.port.postMessage(body, [body.buffer])
  }
  const head = Buffer.alloc(9)
  let body, offset = 0
  process.stdin.on("data", chunk => {
    let at = 0
    while (at < chunk.length) {
      const target = body ?? head
      const count = Math.min(target.length - offset, chunk.length - at)
      chunk.copy(target, offset, at, at + count)
      offset += count
      at += count
      if (offset !== target.length) continue
      offset = 0
      if (!body) {
        const size = head.readUInt32LE(5)
        if (size > LIMIT + 4) process.exit(1)
        body = Buffer.alloc(size)
        if (size) continue
      }
      receive(head[0], head.readUInt32LE(1), body)
      body = undefined
    }
  })
  process.stdin.on("end", () => process.exit(0))
  process.stdin.on("error", () => process.exit(1))
  process.stdout.on("error", () => process.exit(1))
}

if (isMainThread) host()
else await plugin()
