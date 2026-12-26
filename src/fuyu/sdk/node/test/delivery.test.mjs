import assert from 'node:assert/strict'
import test from 'node:test'
import { BlobV1, IntentsV1, NotificationsV1, ServicesV1, definePlugin, view } from '@fuyu/plugin'
import { fake, FakeBus } from '@fuyu/plugin/fake'

function setup() {
  const seen = []
  let context
  const host = fake(definePlugin({
    initial: () => ({}),
    view: () => view.text('ok'),
    act() {},
    start(_, cx) {
      context = cx
      cx.watch(ServicesV1.events.changed, null, event => { seen.push(event) })
      cx.watch(NotificationsV1.events.acted, null, event => { seen.push(event) })
      cx.banner('ask', { title: 'ask' })
    },
    command(_, name, cx) {
      if (name === 'read') cx.run(cx.blobs.read({ blob: cx.value.image }), bytes => { seen.push([...bytes]) })
    },
    bannerDelivery(_, id, state, cx) { seen.push([id, cx.deliveryRevision, state]) },
    bannerClosed(_, id, why) { seen.push([id, why]) }
  }))
  const bus = new FakeBus(host)
  host.start()
  return { host, bus, seen, cx: context }
}

test('one choice accepts only the promised file count and consumes all siblings', async () => {
  const { bus, cx } = setup()
  const intents = cx.service(IntentsV1)
  const query = { kind: 'files', count: 2 }
  assert.deepEqual(await intents.find(query), [])
  bus.targets = ['a', 'b'].map(plugin => ({ plugin, command: 'take', title: 'take', kind: 'files' }))
  const [first, target] = await intents.find(query)
  const payload = { files: ['b', 'a'] }
  await assert.rejects(intents.dispatch({ target, payload: { files: ['a'] } }), { code: 'bad-params' })
  assert.deepEqual(await intents.dispatch({ target, payload }), { plugin: 'b', command: 'take' })
  await assert.rejects(intents.dispatch({ target: first, payload }), { code: 'peer-gone' })
  assert.deepEqual(bus.sent, [{ target, payload }])
  const [gone] = await intents.find(query)
  bus.targets.shift()
  await assert.rejects(intents.dispatch({ target: gone, payload }), { code: 'peer-gone' })
  assert.equal(bus.sent.length, 1)
})

test('a service changes provider without a restart and never aliases another version', async () => {
  const { bus, cx, seen } = setup()
  const query = () => cx.service(ServicesV1).resolve(['read/v1', 'read/v2'])
  bus.setService('read/v1', 'a', 'starting')
  assert.deepEqual((await query()).map(one => one.phase), ['starting', 'missing'])
  bus.setService('read/v1', 'b', 'ready')
  assert.deepEqual((await query())[0], { name: 'read/v1', revision: 2n, provider: 'b', phase: 'ready', methods: 'unknown' })
  assert.deepEqual(seen.map(s => s.revision), [1n, 2n])
})

test('receipts keep their revision and closed is a separate event', () => {
  const { host, seen } = setup()
  for (const state of ['queued', 'shown']) host.deliverBanner('ask', 9n, state)
  host.deliverBanner('ask', 10n, 'unavailable')
  host.closeBanner('ask', 'handed-back')
  assert.deepEqual(seen, [['ask', 9n, 'queued'], ['ask', 9n, 'shown'], ['ask', 10n, 'unavailable'], ['ask', 'handed-back']])
})

test('old and duplicate notification presses are ignored', async () => {
  const { bus, cx, seen } = setup()
  const notices = cx.service(NotificationsV1)
  const show = { id: 'done', title: 'Done', actions: [{ label: 'Open', action: 'open' }] }
  const old = await notices.show(show)
  await assert.rejects(notices.show(show), { code: 'conflict' })
  const next = await notices.show({ ...show, replace: true })
  assert.equal(bus.press('done', old.revision, 'open'), false)
  assert.equal(bus.press('done', next.revision, 'open'), true)
  assert.equal(bus.press('done', next.revision, 'open'), false)
  assert.deepEqual(seen, [{ id: 'done', seq: next.revision, action: 'open' }])
  const last = await notices.show(show)
  await notices.close('done')
  assert.equal(bus.press('done', last.revision), false)
  bus.delivery = 'unavailable'
  assert.equal((await notices.show(show)).state, 'unavailable')
})

test('the image command keeps the loan while asynchronous reads are pending', async () => {
  const { host, seen } = setup()
  host.serve(BlobV1, { size: () => 1n, read: () => Uint8Array.of(8) })
  const batch = host.send({ command: { id: 77n, command: 'read', input: { image: 12n } } })
  assert.ok(!batch.some(m => m.done?.id === 77n))
  await host.settle()
  assert.deepEqual(seen, [[8]])
  assert.equal(host.messages.filter(m => m.done?.id === 77n).length, 1)
})
