import assert from 'node:assert/strict'
import test from 'node:test'
import { definePlugin, view } from '../index.mjs'
import { FakeBus, fake } from '../fake.mjs'

const plugin = definePlugin({
  initial: () => ({ done: '' }),
  view: () => view.column([]),
  act(state, action, cx) {
    if (action.kind === 'done') state.done = action.code
    else cx.run(cx.patchSettings(action.changes), () => ({ kind: 'done', code: 'ok' }), failed => ({ kind: 'done', code: failed.code }))
  },
  command(state, command, cx) { cx.post({ kind: 'write', changes: { city: command, unit: null } }) }
})

test('a plugin writes its own settings and a reset goes back to the default', async () => {
  const host = fake(plugin).manifest({ settings: [{ key: 'city', default: 'a' }, { key: 'unit', default: 'c' }] })
    .setting('unit', 'f')
  new FakeBus(host)
  host.start()
  host.command('b')
  await host.settle()
  assert.equal(host.plugin().done, 'ok')
  assert.throws(() => host.applySettings({ set: { city: 'z' }, seen: { city: 'a' } }), { code: 'conflict' })
  host.applySettings({ set: { city: 'q' }, seen: { city: 'b' } })
  host.applySettings({ clear: ['unit'], seen: { unit: 'c' } })
})
