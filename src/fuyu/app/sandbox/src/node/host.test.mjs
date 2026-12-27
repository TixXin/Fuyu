import assert from "node:assert/strict"
import { execFileSync, spawn } from "node:child_process"
import { once } from "node:events"
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import test from "node:test"
import { fileURLToPath } from "node:url"
import { parseEnv } from "node:util"

const sdk = new URL("../../../../sdk/", import.meta.url)
const template = new URL("node/examples/counter/", sdk)
const host = fileURLToPath(new URL("host.mjs", import.meta.url))
const json = url => JSON.parse(readFileSync(url, "utf8"))

function bundleCounter() {
  const { main } = json(new URL("package.json", template))
  const words = language => parseEnv(readFileSync(new URL("text/" + language + ".toml", template), "utf8"))
  const texts = { zh: words("zh"), en: words("en") }
  const names = json(new URL("node/generated/names.json", sdk))
  const result = execFileSync(process.execPath, [fileURLToPath(new URL("cli/src/bundle.mjs", sdk))], {
    cwd: template, input: JSON.stringify({ main, texts, names }), encoding: "utf8",
    maxBuffer: 12 << 20, timeout: 60000
  })
  return JSON.parse(result).code
}

async function* frames(stream) {
  let rest = Buffer.alloc(0)
  for await (const bytes of stream) {
    rest = Buffer.concat([rest, bytes])
    while (rest.length >= 9) {
      const end = 9 + rest.readUInt32LE(5)
      if (rest.length < end) break
      yield { op: rest[0], copy: rest.readUInt32LE(1), body: rest.toString("utf8", 9, end) }
      rest = rest.subarray(end)
    }
  }
}

async function launch(t, source) {
  const data = mkdtempSync(join(tmpdir(), "fuyu-node-"))
  const code = join(data, "plugin.mjs")
  writeFileSync(code, source)
  const child = spawn(process.execPath, [host], { cwd: data, stdio: ["pipe", "pipe", "inherit"], timeout: 30000 })
  const closed = once(child, "close")
  t.after(async () => {
    child.stdin.end()
    await closed
    rmSync(data, { recursive: true, force: true })
  })
  const replies = frames(child.stdout)
  function send(op, copy, body) {
    const head = Buffer.alloc(9)
    head[0] = op
    head.writeUInt32LE(copy, 1)
    head.writeUInt32LE(body.length, 5)
    child.stdin.write(Buffer.concat([head, body]))
  }
  async function receive(op, copy) {
    const { value } = await replies.next()
    assert.ok(value, "Node host exited before replying")
    assert.equal(value.op, op, value.body)
    assert.equal(value.copy, copy)
    return JSON.parse(value.body)
  }
  send(0, 0, Buffer.from([1]))
  assert.equal((await receive(16, 0)).version, 1)
  send(1, 1, Buffer.from(JSON.stringify({ code, data, memory_mb: 64 })))
  return async messages => {
    const count = Buffer.alloc(4)
    count.writeUInt32LE(messages.length)
    send(2, 1, Buffer.concat([count, Buffer.from(JSON.stringify(messages))]))
    return receive(11, 1)
  }
}

const start = { start: { id: 1, protocol: 1, settings: {}, locale: "zh-CN", utc_offset_min: 480, data_dir: "" } }

test("the CLI default Node template renders and keeps its count in a real host worker", async t => {
  const turn = await launch(t, bundleCounter())
  assert.deepEqual(await turn([start]), [{ done: { id: 1, body: { serves: [] } } }])
  const surface = { point: "island.page/v2", id: "main" }
  const frame = { width: 400, height: 240, dark: false }
  const render = async id => {
    const [reply] = await turn([{ render: { id, surface, frame } }])
    assert.equal(reply.done.id, id)
    return reply.done.body.button
  }
  await turn([{ visible: { surface, visible: true } }])
  const button = await render(2)
  assert.equal(button.label, "已点 0 次")
  const clicked = await turn([{ act: { seq: 3, surface, act: { action: button.on } } }])
  assert.deepEqual(clicked.find(m => m.changed).changed.surface, surface)
  assert.equal((await render(4)).label, "已点 1 次")
  assert.deepEqual(await turn([{ stop: { id: 5 } }]), [{ done: { id: 5, body: { count: 1 } } }])
})

test("a worker delivers retries, gaps and resumed events until the watch ends", async t => {
  const turn = await launch(t, `
    import { definePlugin, TimerV1, view } from ${JSON.stringify(new URL("node/index.mjs", sdk).href)}
    export default definePlugin({
      initial: () => [],
      start(_, cx) {
        cx.watch(TimerV1.events.clock, null,
          (value, meta) => ["clock", String(value.unixMs), String(meta.seq)],
          (failure, meta) => [failure.code, String(meta.watch), meta.retrying],
          gap => ["gap", String(gap.watch), String(gap.from), String(gap.to)])
      },
      act(state, event) { state.push(event) },
      view: state => view.text(String(state.length))
    })
  `)
  const watch = (await turn([start])).find(m => m.watch).watch.id
  const failed = retrying => ({ "watch-failed": {
    watch, failure: { code: "peer-gone", message: "offline" }, retrying
  } })
  const gap = { gap: { watch, from: 3, to: 8 } }
  const signal = { signal: { watch, seq: 42, body: { unixMs: 123, utcOffsetMinutes: 0 } } }
  const retry = ["peer-gone", String(watch), true]
  const missed = ["gap", String(watch), "3", "8"]
  const resumed = ["clock", "123", "42"]
  const retrying = await turn([failed(true)])
  assert.ok(!retrying.some(m => m.unwatch))
  assert.deepEqual(retrying.find(m => m.state).state.body, [retry])
  const received = await turn([gap, signal])
  assert.deepEqual(received.find(m => m.state).state.body, [retry, missed, resumed])
  const ended = await turn([failed(false)])
  assert.deepEqual(ended.find(m => m.state).state.body, [
    retry, missed, resumed, ["peer-gone", String(watch), false]
  ])
  assert.deepEqual(await turn([signal, gap, failed(false)]), [])
})
