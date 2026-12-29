import assert from 'node:assert/strict'
import test from 'node:test'
import {
  AgentsV1, ControlV1, DbV1, TranscriptV1,
  action, definePlugin, page, view
} from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

const start = { start: { id: 1n, protocol: 1, locale: 'zh-CN', settings: {}, data_dir: '', utc_offset_min: 480 } }

function makePlugin(extra) {
  return definePlugin({
    initial: () => ({ log: [] }),
    view: state => view.text(state.log.join('|')),
    act(state, entry) { state.log.push(String(entry)) },
    ...extra
  })
}

test('Node providers publish filtered signals with tuple or param carrier and keep bigint parameters exact', () => {
  const key = { agent: 'claudeCode', id: 'sess-1' }
  const maxDb = 18446744073709551615n
  const runtime = makePlugin({
    start(_, cx) {
      cx.provide(TranscriptV1, {
        page: () => ({ entries: [], before: 0n, missing: null }),
        tool_output: ({ callId }) => ({ found: true, output: callId, totalBytes: 6n, cut: false, missing: null })
      })
      cx.provide(DbV1, {})
      cx.provide(AgentsV1, { sessions: () => [] })
    },
    command(_, name, cx) {
      if (name === 'stream') {
        cx.publish([TranscriptV1.events.stream, key], {
          streamId: 'turn-1', seq: 2n, phase: 'delta', text: '浮屿', thinking: '', replace: false
        })
      } else if (name === 'appended') {
        cx.publish({ ...TranscriptV1.events.appended, param: key }, {
          pos: 99n, who: 'agent', text: '完成', atMs: 1800000000000n, cut: false
        })
      } else if (name === 'db') {
        cx.publish([DbV1.events.changed, { db: maxDb }], { db: maxDb, tables: [] })
      } else if (name === 'sessions') {
        cx.publish([AgentsV1.states.sessions, null], [])
      }
    }
  }).createRuntime()

  assert.deepEqual(runtime.turn([start]), [{
    done: { id: 1n, body: { serves: ['agents.transcript/v1', 'db/v1', 'agents/v1'] } }
  }])

  const wire = runtime.turnJson('[{"command":{"id":10,"command":"stream"}},{"command":{"id":11,"command":"appended"}},{"command":{"id":12,"command":"db"}},{"command":{"id":13,"command":"sessions"}}]')
  assert.ok(wire.includes('"param":{"agent":"claudeCode","id":"sess-1"}'))
  assert.ok(wire.includes('"param":{"db":18446744073709551615}'))
  assert.ok(!wire.includes('"service":"agents/v1","signal":"sessions","kind":"state","param"'))
})

test('publishing filtered signals without a valid parameter fails with bad-params', () => {
  const failures = []
  const runtime = makePlugin({
    start(_, cx) {
      cx.provide(TranscriptV1, {})
      cx.provide(AgentsV1, {})
    },
    act(_, kind, cx) {
      try {
        if (kind === 'missing') cx.publish(TranscriptV1.events.stream, { streamId: 'a', seq: 1n })
        if (kind === 'arity') cx.publish([TranscriptV1.events.stream], { streamId: 'a', seq: 1n })
        if (kind === 'bad-key') cx.publish([TranscriptV1.events.stream, { agent: 'claudeCode' }], { streamId: 'a', seq: 1n })
        if (kind === 'extra-on-unit') cx.publish([AgentsV1.states.sessions, { id: 'x' }], [])
        if (kind === 'extra-carrier-on-unit') cx.publish({ ...AgentsV1.states.sessions, param: { id: 'x' } }, [])
        if (kind === 'bad-kind') cx.publish({ service: 'agents/v1', signal: 'sessions', kind: 'bogus', input: '()', output: '()' }, null)
      } catch (e) {
        failures.push(e.code)
      }
    }
  }).createRuntime()

  runtime.turn([start])
  for (const [index, kind] of ['missing', 'arity', 'bad-key', 'extra-on-unit', 'extra-carrier-on-unit', 'bad-kind'].entries()) {
    runtime.turn([{ act: { seq: BigInt(index + 1), surface: page(), act: { action: action(kind) } } }])
  }
  assert.deepEqual(failures, ['bad-params', 'bad-params', 'bad-params', 'bad-params', 'bad-params', 'bad-params'])
})

test('Fake simulates transcript live stream, tool output and new session control contracts', async () => {
  const target = { agent: 'claudeCode', id: 'sess-7' }
  const other = { agent: 'claudeCode', id: 'sess-8' }
  const host = new Fake(makePlugin({
    start(_, cx) {
      cx.watch(TranscriptV1.events.stream, target, piece => `stream:${piece.phase}:${piece.text}`)
      cx.watch(TranscriptV1.events.appended, target, entry => `entry:${entry.pos}:${entry.text}`)
      cx.run(cx.service(TranscriptV1).tool_output({
        agent: target.agent, id: target.id, callId: 'call-3', maxBytes: 1024
      }), out => `tool:${out.found}:${out.output}`)
      cx.run(cx.service(ControlV1).new_session_options({ device: 'phone-1' }),
        opts => `opts:${opts.allowed}:${opts.agents?.[0]?.agent ?? ''}`)
      cx.run(cx.service(ControlV1).start_session({
        agent: 'claudeCode', dirId: 'repo', text: 'build', permissionMode: 'plan', clientId: 'c-1'
      }), res => `start:${res.accepted}:${res.id ?? ''}`)
    }
  }))
    .serve(TranscriptV1, {
      tool_output: req => ({
        found: req.callId === 'call-3', output: 'ok', totalBytes: 2n, cut: false, missing: null
      })
    })
    .serve(ControlV1, {
      new_session_options: () => ({
        allowed: true,
        dirs: [{ id: 'repo', label: 'Fuyu', path: 'E:/fuyu' }],
        agents: [{ agent: 'claudeCode', permissionModes: ['default', 'plan'], effortOptions: ['high'] }],
        limits: { minIntervalMs: 3000n, perTenMinutes: 5, perDay: 20, maxRunning: 2 }
      }),
      start_session: req => ({
        accepted: true, agent: req.agent ?? '', id: 'sess-new', pending: false, message: ''
      })
    })
    .start()

  await host.settle()
  assert.equal(host.emit(TranscriptV1.events.stream, { streamId: 's1', seq: 1n, phase: 'delta', text: 'ignored' }, other), 0)
  assert.equal(host.emit(TranscriptV1.events.stream, { streamId: 's1', seq: 1n, phase: 'delta', text: 'hello' }, target), 1)
  assert.equal(host.emit(TranscriptV1.events.appended, { pos: 5n, who: 'agent', text: 'hello world' }, target), 1)
  assert.deepEqual(host.saved().log, [
    'tool:true:ok',
    'opts:true:claudeCode',
    'start:true:sess-new',
    'stream:delta:hello',
    'entry:5:hello world'
  ])
})
