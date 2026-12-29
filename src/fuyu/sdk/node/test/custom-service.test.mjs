import assert from 'node:assert/strict'
import test from 'node:test'
import { defineService, definePlugin, view } from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

const Mine = defineService('@demo/mine/v1', {
  methods: { add: {}, ping: {}, slow: { budgetMs: 120000 } },
  states: { total: {} },
  events: { moved: { param: true } }
})
const Theirs = defineService('@demo/theirs/v1', { methods: { add: {}, ping: {} } })

test('a name outside @author/name/vN is refused', () => {
  for (const name of ['tally', 'tally/v1', '@demo/tally', '@demo/tally/v0', '@Demo/tally/v1', '@demo/a/b/v1']) {
    assert.throws(() => defineService(name, {}), TypeError, name)
  }
})

test('a custom service speaks plain JSON and turns nothing into null', async () => {
  let added, pinged
  const host = new Fake(definePlugin({
    initial: () => ({}),
    view: () => view.text(''),
    act() {},
    start(_, cx) {
      cx.provide(Mine, { add: ({ by }) => ({ total: by }), ping() {} })
      cx.publish(Mine.states.total, { total: 0 })
      added = cx.service(Theirs).add({ by: 1 })
      pinged = cx.service(Theirs).ping()
    }
  })).start()
  assert.deepEqual(host.serves(), ['@demo/mine/v1'])
  const { publish } = host.messages.find(m => m.publish)
  assert.deepEqual([publish.service, publish.signal, publish.kind, publish.body], ['@demo/mine/v1', 'total', 'state', { total: 0 }])
  const [add, ping] = host.calls()
  assert.deepEqual([add.service, add.method, add.budget_ms, add.body], ['@demo/theirs/v1', 'add', 30000, { by: 1 }])
  assert.equal(ping.body, null)
  host.reply(add.id, { total: 5 })
  host.reply(ping.id, null)
  assert.deepEqual(await added, { total: 5 })
  assert.equal(await pinged, null)
  const ask = (id, method, body) => host.send({ call: { id, service: Mine.name, method, body, caller: ['@test/plugin'] } })
    .find(m => m.done)?.done.body
  assert.deepEqual(ask(100n, 'add', { by: 2 }), { total: 2 })
  assert.equal(ask(101n, 'ping', null), null)
  assert.equal(Mine.methods.slow.budget_ms, 120000)
  assert.equal(Mine.events.moved.input, 'json')
})
