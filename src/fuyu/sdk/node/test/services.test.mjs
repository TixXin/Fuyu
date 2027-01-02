import assert from 'node:assert/strict'
import test from 'node:test'
import {
  AccessibilityV1, AgentsV1, AppsV1, AudioV1, BlobV1, ClipboardV1, DbV1, HistoryV1, HttpServerV1, NetV1, PowerV1, ProcessV1, SelectionV1, TextV1, TimerV1,
  action, base64, bytes, definePlugin, page, stringifyWire, view
} from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

const start = { start: { id: 5n, protocol: 1, locale: 'en', settings: {}, data_dir: '', utc_offset_min: 480 } }
function plugin(extra) {
  return definePlugin({
    initial: () => ({ last: '' }),
    view: state => view.text(state.last),
    act(state, act) { state.last = act },
    ...extra
  })
}

test('streaming request uses serde tags and the action sequence, and cancels on abort', async () => {
  const controller = new AbortController()
  const parts = []
  const host = new Fake(plugin({
    act(state, act, cx) {
      if (act !== 'load') { state.last = act; return }
      const call = cx.service(NetV1).methods.request({
        totalTimeoutMs: 50, proxy: { type: 'direct' }, body: [{ type: 'blob', id: 123n }]
      }, { signal: controller.signal, onPart: part => parts.push(part) })
      cx.run(call, () => 'done', e => e.code)
    }
  })).start()
  host.send({ act: { seq: 9n, surface: page(), act: { action: action('load') } } })
  assert.deepEqual(host.calls(), [{
    id: 1n, service: 'net/v1', method: 'request', budget_ms: 3600000, during: 9n,
    body: { totalTimeoutMs: 50, proxy: { type: 'direct' }, body: [{ type: 'blob', id: 123n }] }
  }])
  host.part(1n, { type: 'head', status: 200, url: 'about:blank', headers: [], notModified: false, validators: {} })
  host.part(1n, { type: 'bytes', data: 'AAE=' })
  controller.abort()
  await host.settle()
  assert.ok(host.messages.some(m => m.cancel?.id === 1n))
  host.reply(1n, null)
  await host.settle()
  assert.equal(parts[0].notModified, false)
  assert.deepEqual(parts[1].data, new Uint8Array([0, 1]))
  assert.equal(host.saved().last, 'cancelled')
})

test('split system replies resolve once per call and reject missing or oversized parts', async () => {
  let results
  const host = new Fake(plugin({
    start(_, cx) {
      const run = () => cx.service(ProcessV1).run({ program: 'sample', maxOutput: 4n << 20n })
      const pending = () => cx.service(HttpServerV1).pending()
      results = Promise.allSettled([run(), pending(), run(), pending(), pending(), run()])
    }
  })).start()
  const [output, waiting, direct, incomplete, crowded, oversized] = host.calls()
  assert.equal(output.budget_ms, 3600000)
  const block = '浮'.repeat(Math.floor((512 << 10) / 3)) + 'ab'
  const empty = { code: 5, stdout: '', stderr: '', truncated: false }
  host.part(waiting.id, [{ id: 99, path: '/first' }])
  for (let i = 0; i < 6; i++) host.part(output.id, { ...empty, stdout: block, truncated: i === 0 })
  host.part(waiting.id, [{ id: 7, path: '/second' }])
  host.reply(waiting.id, 2)
  for (let i = 0; i < 4; i++) host.part(output.id, { ...empty, stderr: block })
  host.reply(output.id, 10)
  host.reply(direct.id, empty)
  host.part(incomplete.id, [{ id: 1 }])
  host.reply(incomplete.id, 2)
  for (let id = 1; id <= 65; id++) host.part(crowded.id, [{ id }])
  for (let i = 0; i < 25; i++) host.part(oversized.id, { ...empty, stderr: block })
  host.reply(crowded.id, 65)
  host.reply(oversized.id, 25)
  const [run, pending, small, missing, tooMany, tooLarge] = await results
  assert.equal(run.status, 'fulfilled')
  assert.equal(run.value.code, 5)
  assert.equal(run.value.truncated, true)
  assert.ok(run.value.stdout === block.repeat(6))
  assert.ok(run.value.stderr === block.repeat(4))
  assert.deepEqual(pending.value, [{ id: 99n, path: '/first' }, { id: 7n, path: '/second' }])
  assert.deepEqual(small.value, empty)
  assert.equal(missing.reason.code, 'bad-result')
  assert.equal(tooMany.reason.code, 'too-large')
  assert.equal(tooLarge.reason.code, 'too-large')
  assert.deepEqual(host.messages.filter(m => m.cancel).map(m => m.cancel.id), [crowded.id, oversized.id])
})

test('http-server mount encodes custom header, path and HMAC auth variants and rejects unknown modes', async () => {
  const seen = []
  let results
  let invalid
  const host = new Fake(plugin({
    start(_, cx) {
      const http = cx.service(HttpServerV1)
      const fallback = { status: 504 }
      results = Promise.all([
        http.mount({ path: '/default', fallback }),
        http.mount({ path: '/bearer', fallback, auth: { type: 'bearer', token: '0123456789abcdef' } }),
        http.mount({ path: '/header', fallback, auth: { type: 'header', name: 'x-webhook-token', token: '0123456789abcdef', prefix: 'Token ' } }),
        http.mount({ path: '/path', fallback, auth: { type: 'path', token: '0123456789abcdef' } }),
        http.mount({
          path: '/hmac',
          fallback,
          auth: {
            type: 'hmac',
            header: 'x-hub-signature-256',
            secret: '0123456789abcdef',
            prefix: 'sha256=',
            encoding: 'hex',
            parts: [{ type: 'header', name: 'x-time' }, { type: 'text', text: '.' }, { type: 'bodySha256' }]
          }
        })
      ])
      invalid = http.mount({ path: '/none', fallback, auth: { type: 'none' } })
    }
  })).serve(HttpServerV1, {
    mount(input) {
      seen.push(input)
      const token = input.auth?.type === 'hmac' ? '' : (input.auth?.token ?? 'session-token')
      const suffix = input.auth?.type === 'path' ? '/' + input.auth.token : ''
      return { url: 'http://127.0.0.1:39271' + input.path + suffix, port: 39271, token }
    }
  }).start()
  await assert.rejects(invalid, { code: 'bad-params' })
  const mounted = await results
  assert.equal(seen.length, 5)
  assert.equal(seen[0].auth, undefined)
  assert.equal(seen[2].auth.prefix, 'Token ')
  assert.deepEqual(seen[4].auth.parts, [{ type: 'header', name: 'x-time' }, { type: 'text', text: '.' }, { type: 'bodySha256' }])
  assert.equal(mounted[3].url, 'http://127.0.0.1:39271/path/0123456789abcdef')
  assert.equal(mounted[4].token, '')
  host.stop()
})

test('SQLite values keep signed integers, integral reals, nulls and bytes through both directions', () => {
  const row = [1n, 1, -9223372036854775808n, 9007199254740993n, null, 'abc', new Uint8Array([255])]
  const received = []
  const runtime = plugin({
    start(_, cx) {
      cx.provide(DbV1, {
        query(query, request) {
          received.push(query)
          request.part({ columns: ['a', 'b', 'c', 'd', 'e', 'f', 'g'], rows: [row] })
        }
      })
    }
  }).createRuntime()
  runtime.turn([start])
  const request = '[{"call":{"id":8,"caller":[],"service":"db/v1","method":"query","body":' +
    '{"db":18446744073709551615,"pageRows":1,"sql":"select ?","params":[1,1.0,-9223372036854775808,9007199254740993,null,"abc",{"base64":"/w=="}]}}}]'
  const reply = runtime.turnJson(request)
  assert.deepEqual(received, [{ db: 18446744073709551615n, pageRows: 1, sql: 'select ?', params: row }])
  assert.equal(reply, '[{"part":{"id":8,"body":{"columns":["a","b","c","d","e","f","g"],' +
    '"rows":[[1,{"f":"1e0"},-9223372036854775808,9007199254740993,null,"abc",{"base64":"/w=="}]]}}},{"done":{"id":8,"body":null}}]')
})

test('a provider can call back without delaying the end of the current turn', async () => {
  const pushes = []
  const app = plugin({
    start(_, cx) {
      cx.provide(SelectionV1, {
        async get(_, request) {
          const result = await request.service(TimerV1).now()
          return { got: 'text', text: String(result.unixMs) }
        }
      })
    }
  }).createRuntime({ push: messages => pushes.push(stringifyWire(messages)) })
  assert.deepEqual(app.turn([start]), [{ done: { id: 5n, body: { serves: ['selection/v1'] } } }])
  const call = { call: { id: 8n, service: 'selection/v1', method: 'get', caller: ['@me/app'], body: null } }
  assert.deepEqual(app.turn([call]), [{ call: {
    id: 1n, service: 'timer/v1', method: 'now', body: null, budget_ms: 30000, during: 8n
  } }])
  assert.equal(app.turnJson('[{"done":{"id":1,"body":{"unixMs":9007199254740993,"utcOffsetMinutes":0}}}]'), '[]')
  await new Promise(resolve => setImmediate(resolve))
  assert.deepEqual(pushes, ['[{"done":{"id":8,"body":{"got":"text","text":"9007199254740993"}}}]'])
  assert.equal(app.turn([{ call: { ...call.call, method: 'other' } }])[0].failed.failure.code, 'no-method')
})

test('cancel aborts a provider and discards its late answer', async () => {
  let request
  const app = plugin({
    start(_, cx) {
      cx.provide(SelectionV1, { async get(_, context) { request = context; return { got: 'nothing' } } })
    }
  }).createRuntime()
  app.turn([start])
  const sent = app.turn([{ call: { service: 'selection/v1', method: 'get', caller: [], id: 4n, body: null } }, { cancel: { id: 4n } }])
  assert.ok(request.signal.aborted)
  assert.deepEqual(sent, [])
  await new Promise(resolve => setImmediate(resolve))
  assert.deepEqual(app.turn([]), [])
})

test('watch ids share no names with queries, filter parameters and handle replacement and failure', () => {
  const cancel = []
  for (const [contract, name] of [[AppsV1, 'front'], [AccessibilityV1, 'focused'], [AgentsV1, 'sessions']]) {
    assert.equal(contract.methods[name].stream, false)
    assert.equal(contract.states[name].kind, 'state')
  }
  const host = new Fake(plugin({
    start(_, cx) {
      cancel.push(cx.watch(AccessibilityV1.states.focused, null, (value, meta) => (value?.kind ?? 'none') + meta.watch))
      cancel.push(cx.watch(DbV1.events.changed, { db: 7n }, event => String(event.db), e => e.code))
    }
  })).start()
  assert.equal(host.emit(AccessibilityV1.states.focused, null), 1)
  assert.equal(host.saved().last, 'none1')
  host.emit(AccessibilityV1.states.focused, { kind: 'edit', password: false, own: true })
  assert.equal(host.saved().last, 'edit1')
  assert.equal(host.emit(DbV1.events.changed, { db: 8n, tables: [] }, { db: 8n }), 0)
  assert.equal(host.emit(DbV1.events.changed, { db: 7n, tables: [] }, { db: 7n }), 1)
  assert.equal(host.saved().last, '7')
  host.fail(2n, 'peer-gone', 'offline')
  assert.equal(host.saved().last, 'peer-gone')
  cancel[0]()
  cancel[1]()
  assert.deepEqual(host.send({ signal: { watch: 2n, seq: 4n, body: {} } }), [{ unwatch: { id: 1n } }])
})

test('audio outputs list, watch state and switch default output through fake host', async () => {
  let chosen = 'spk'
  const list = () => [
    { id: 'spk', name: 'Speakers', kind: 'speaker', isDefault: chosen === 'spk' },
    { id: 'pods', name: 'AirPods', kind: 'bluetooth', isDefault: chosen === 'pods' }
  ]
  const host = new Fake(definePlugin({
    initial: () => ({ ids: [], err: '' }),
    start(_, cx) {
      cx.watch(AudioV1.states.outputs, null, outputs => ({ outputs }))
    },
    view: state => view.column(state.ids.map(id => view.button(id, { pick: id.split(':')[0] }))),
    act(state, act, cx) {
      if ('outputs' in act) { state.ids = act.outputs.map(o => `${o.id}:${o.kind}:${o.isDefault}`); return }
      if ('err' in act) { state.err = act.err; return }
      cx.run(cx.service(AudioV1).set_output({ id: act.pick }), () => ({ outputs: list() }), e => ({ err: e.code }))
    }
  })).serve(AudioV1, {
    outputs: () => list(),
    set_output({ id }) { chosen = id }
  }).start()
  const [watch] = host.watches()
  host.send({ signal: { watch: watch.id, seq: 1000n, body: [
    ...list(),
    { id: 'vr', name: 'VR Headset', kind: 'future-kind', isDefault: false }
  ] } })
  assert.deepEqual(host.saved().ids, ['spk:speaker:true', 'pods:bluetooth:false', 'vr:other:false'])
  host.show(page())
  host.click(page(), 'pods:bluetooth:false')
  await host.settle()
  assert.equal(chosen, 'pods')
  assert.deepEqual(host.saved().ids, ['spk:speaker:false', 'pods:bluetooth:true'])
})

test('power/v1 exposes idle duration, parameterized idle state and power actions', async () => {
  assert.equal(PowerV1.methods.idle.stream, false)
  assert.equal(PowerV1.states.idle.kind, 'state')
  assert.equal(PowerV1.methods.sleep.stream, false)
  assert.equal(PowerV1.events.sleep.kind, 'event')
  const acted = []
  const host = new Fake(plugin({
    start(_, cx) {
      cx.watch(PowerV1.states.idle, { seconds: 300 }, ({ idle }) => idle ? 'away' : 'here')
      cx.run(cx.service(PowerV1).idle(), ({ seconds, millis }) => `${seconds}:${millis}`)
    },
    view: () => view.row([
      view.button('Lock', 'lock'),
      view.button('Sleep', 'sleep'),
      view.button('Off', 'off')
    ]),
    act(state, act, cx) {
      if (act === 'lock') cx.run(cx.service(PowerV1).lock_screen(), () => 'locked')
      else if (act === 'sleep') cx.run(cx.service(PowerV1).sleep(), () => 'slept')
      else if (act === 'off') cx.run(cx.service(PowerV1).display_off(), () => 'dark')
      else state.last = act
    }
  })).serve(PowerV1, {
    idle: () => ({ seconds: 12, millis: 12500n }),
    lock_screen: () => { acted.push('lock') },
    sleep: () => { acted.push('sleep') },
    display_off: () => { acted.push('off') }
  }).start()
  await host.settle()
  assert.equal(host.saved().last, '12:12500')
  assert.equal(host.emit(PowerV1.states.idle, { idle: true }, { seconds: 60 }), 0)
  assert.equal(host.emit(PowerV1.states.idle, { idle: true }, { seconds: 300 }), 1)
  assert.equal(host.saved().last, 'away')
  host.show(page())
  host.click(page(), 'Lock')
  host.click(page(), 'Sleep')
  host.click(page(), 'Off')
  await host.settle()
  assert.deepEqual(acted, ['lock', 'sleep', 'off'])
  assert.equal(host.saved().last, 'dark')
})

test('the clock uses one sample and picks up a new offset from timer/v1', async () => {
  const seen = []
  const host = new Fake(plugin({
    start(_, cx) {
      seen.push(cx.env.time())
      cx.run(cx.service(TimerV1).now(), () => 'updated')
    },
    act(_, _event, cx) { seen.push(cx.env.time()) }
  })).at(99n).utcOffset(480).serve(TimerV1, {
    now: (_, context) => ({ unixMs: context.now(), utcOffsetMinutes: -60 })
  }).start()
  await host.settle()
  assert.deepEqual(seen, [
    { unixMs: 99n, localMs: 28800099n, utcOffsetMinutes: 480 },
    { unixMs: 99n, localMs: -3599901n, utcOffsetMinutes: -60 }
  ])
})

test('raw Base64, inline text and images, and owned blobs keep their distinct wire formats', async () => {
  let released
  const host = new Fake(plugin({
    start(_, cx) {
      const data = bytes('AAE=')
      cx.run(cx.service(ClipboardV1).write({ image: { inline: data }, text: { inline: 'AAE=' } }), () => undefined)
      cx.run(cx.blobs.read({ blob: 7n }, { release: true }), base64, e => e.code)
    }
  })).serve(BlobV1, {
    size: () => 10n, read: () => new Uint8Array(), release({ id }) { released = id; return true }
  }).start()
  await host.settle()
  assert.deepEqual(host.calls()[0].body, { image: { inline: 'AAE=' }, text: { inline: 'AAE=' } })
  assert.equal(released, 7n)
  assert.equal(host.saved().last, 'bad-result')
  host.reply(host.calls()[0].id, null)
})

test('内联字节和 blob 都在读取前检查取消和大小，限额包含边界', async () => {
  let blobs
  const host = new Fake(plugin({ start(_, cx) { blobs = cx.blobs } })).start()
  const bytes = new Uint8Array([1, 2, 3]).subarray(1)
  const signal = AbortSignal.abort()
  for (const source of [bytes, { bytes }, { inline: bytes }]) {
    assert.equal(await blobs.read(source, { limit: 2n }), bytes)
    await assert.rejects(blobs.read(source, { limit: 1n }), { code: 'too-large' })
    await assert.rejects(blobs.read(source, { signal }), { code: 'cancelled' })
  }
  await assert.rejects(blobs.read({ blob: 7n }, { signal }), { code: 'cancelled' })
  assert.deepEqual(host.calls(), [])
  host.stop()
  await assert.rejects(blobs.read(bytes), { code: 'cancelled' })
})

test('wrong field names, unsafe numbers and incomplete writes fail before dispatch', async () => {
  const rejected = []
  const host = new Fake(plugin({
    start(_, cx) {
      rejected.push(cx.service(HistoryV1).set_note({ id: 'x' }))
      rejected.push(cx.service(NetV1).request({ total_timeout_ms: 5 }, { onPart() {} }))
      rejected.push(cx.service(DbV1).execute({ db: 0n, statement: { sql: 'select 1' } }))
      rejected.push(cx.service(BlobV1).size({ id: 9007199254740992 }))
      rejected.push(cx.service(BlobV1).size({ id: -1n }))
    }
  })).start()
  for (const call of rejected) await assert.rejects(call, { code: 'bad-params' })
  assert.deepEqual(host.calls(), [])
})

test('published state and the method with the same name keep distinct destinations', () => {
  const app = plugin({
    start(_, cx) {
      cx.provide(AgentsV1, { sessions: () => [] })
    },
    command(_, _name, cx) { cx.publish(AgentsV1.states.sessions, []) }
  }).createRuntime()
  assert.deepEqual(app.turn([start]), [{ done: { id: 5n, body: { serves: ['agents/v1'] } } }])
  const result = app.turn([
    { call: { id: 7n, service: 'agents/v1', method: 'sessions', caller: [], body: null } },
    { command: { id: 8n, command: 'refresh' } }
  ])
  assert.deepEqual(result, [
    { done: { id: 7n, body: [] } },
    { publish: { service: 'agents/v1', signal: 'sessions', kind: 'state', body: [], during: 8n } },
    { done: { id: 8n, body: null } }
  ])
})

test('text/v1 to_traditional sends batches, propagates unsupported and aborts on stop', async () => {
  const host = new Fake(plugin({
    start(_, cx) {
      cx.run(cx.service(TextV1).to_traditional({ texts: ['头发', '发现'] }), list => list.join(','), e => e.code)
    }
  })).serve(TextV1, {
    to_traditional: ({ texts }) => texts.map(t => t === '头发' ? '頭髮' : '發現')
  }).start()
  await host.settle()
  assert.equal(host.saved().last, '頭髮,發現')

  const older = new Fake(plugin({
    start(_, cx) {
      cx.run(cx.service(TextV1).to_traditional({ texts: ['干净'] }), list => list.join(','), e => e.code)
    }
  })).serve(TextV1, {}).start()
  await older.settle()
  assert.equal(older.saved().last, 'no-method')

  let outcome
  const stopped = new Fake(plugin({
    start(_, cx) {
      outcome = cx.service(TextV1).to_traditional({ texts: ['干活'] }, { signal: cx.signal })
    }
  })).start()
  stopped.stop()
  await assert.rejects(outcome, { code: 'cancelled' })
})
