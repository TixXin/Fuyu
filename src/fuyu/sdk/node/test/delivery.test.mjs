import assert from 'node:assert/strict'
import test from 'node:test'
import { BlobV1, IntentsV1, NotificationsV1, ServicesV1, definePlugin, view } from '@fuyu-app/plugin'
import { fake, FakeBus } from '@fuyu-app/plugin/fake'

function setup(caller, shared) {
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
  const bus = shared ?? new FakeBus(host, caller)
  if (shared) bus.serveIntents(host, caller)
  host.start()
  return { host, bus, seen, cx: context }
}

const files = { kind: 'files', count: 2 }
const payload = { files: ['b', 'a'] }
const handler = (plugin, command = 'open', kind = 'files') => ({ plugin, command, kind, title: '打开' })

function sender(caller, shared) {
  const { bus, cx } = setup(caller, shared)
  const intents = cx.service(IntentsV1)
  const find = (query = files) => intents.find(query)
  const dispatch = (target, data = payload) => intents.dispatch({ target, payload: data })
  async function reject(target, code, data = payload) {
    const before = bus.sent.length
    await assert.rejects(dispatch(target, data), { code })
    assert.equal(bus.sent.length, before)
  }
  async function send(target, data = payload) {
    const before = bus.sent.length
    assert.deepEqual(await dispatch(target, data), { plugin: target.plugin, command: target.command })
    assert.equal(bus.sent.length, before + 1)
    assert.deepEqual(bus.sent.at(-1), { target, payload: data })
  }
  return { bus, find, dispatch, reject, send }
}

test('only the original sender can use a matching choice and success consumes all siblings', async () => {
  const { bus, find, reject, send } = sender()
  const other = sender([], bus)
  assert.deepEqual(await find(), [])
  bus.targets = [handler('a'), handler('b'), handler('@test/plugin')]
  const choices = await find()
  assert.deepEqual(choices.map(t => t.plugin), ['a', 'b'])
  const [first, target] = choices
  assert.equal(first.ticket, target.ticket)
  await other.reject(target, 'peer-gone')
  await reject(target, 'bad-params', { text: 'wrong kind' })
  await reject(target, 'bad-params', { files: ['a'] })
  await reject({ ...target, plugin: 'third' }, 'bad-params')
  await reject({ ...target, command: 'other' }, 'bad-params')
  await send(target)
  await reject(target, 'peer-gone')
  await reject(first, 'peer-gone')
  const [gone, sibling] = await find()
  bus.targets.shift()
  await reject(gone, 'peer-gone')
  await reject(sibling, 'peer-gone')
  assert.deepEqual(bus.sent, [{ target, payload }])
})

test('a query sees an in-place withdrawal and an identical return cannot revive either old choice', async () => {
  const { bus, find, reject, send } = sender()
  const targets = [handler('a'), handler('b')]
  bus.targets = targets
  const old = await find()
  const kept = await find()
  assert.notEqual(old[0].ticket, kept[0].ticket)
  const removed = bus.targets.shift()
  assert.deepEqual((await find()).map(t => t.plugin), ['b'])
  targets.unshift(removed)
  const fresh = await find()
  assert.deepEqual(fresh.map(t => t.plugin), ['a', 'b'])
  await reject({ ...old[0], title: 'Open' }, 'bad-params')
  await reject(old[0], 'bad-params', { files: ['a'] })
  await reject(old[0], 'peer-gone')
  await reject(old[0], 'peer-gone')
  await reject(old[1], 'peer-gone')
  await reject(kept[0], 'bad-params', { text: 'wrong kind' })
  await send(kept[1])
  await reject(kept[0], 'peer-gone')
  await reject(kept[1], 'peer-gone')
  await send(fresh[0])
  await reject(fresh[0], 'peer-gone')
  await reject(fresh[1], 'peer-gone')
  assert.deepEqual(bus.sent, [{ target: kept[1], payload }, { target: fresh[0], payload }])
})

test('assignment and set record withdrawals even without an intervening query', async () => {
  const { bus, find, reject, send } = sender()
  const open = handler('a')
  const preview = handler('a', 'preview')
  bus.targets = [open, preview]
  const old = await find()
  const kept = await find()
  bus.targets = [preview]
  bus.targets = [open, preview]
  await reject(old[0], 'peer-gone')
  await reject(old[1], 'peer-gone')
  await send(kept[1])

  const before = await find()
  const other = await find()
  bus.set([{ ...open, kind: 'text' }, preview])
  bus.set([{ ...preview, title: 'Preview' }, open])
  await reject(before[0], 'peer-gone')
  await reject(before[1], 'peer-gone')
  await reject({ ...other[1], title: 'Preview' }, 'bad-params')
  await send(other[1])
  assert.equal(bus.sent.at(-1).target.title, '打开')
})

test('reading or replacing a mutated array first records its missing declarations', async () => {
  const { bus, find, reject, send } = sender()
  const a = handler('a')
  const b = handler('b')
  const targets = [a, b]
  bus.targets = targets
  const old = await find()
  targets.shift()
  assert.deepEqual(bus.targets, [b])
  targets.unshift(a)
  await reject(old[0], 'peer-gone')
  await reject(old[1], 'peer-gone')
  const other = await find()
  const kept = await find()
  targets.pop()
  bus.targets = [a, b]
  await reject(other[1], 'peer-gone')
  await send(kept[0])
})

test('a dispatch observes an edited declaration, while title changes, sorting and waking preserve choices', async () => {
  const { bus, find, reject, send } = sender()
  const a = handler('a')
  const b = handler('b')
  bus.targets = [a, b]
  const old = await find()
  const kept = await find()
  a.kind = 'text'
  await reject(kept[0], 'bad-params', { files: ['short'] })
  a.kind = 'files'
  await reject(old[0], 'peer-gone')
  await send(kept[1])

  const [original] = await find()
  a.title = 'Open'
  bus.targets.reverse()
  bus.set(bus.targets)
  bus.setEnabled('a', true)
  const fresh = await find()
  assert.deepEqual(fresh.map(t => t.plugin), ['b', 'a'])
  assert.equal(fresh[1].title, 'Open')
  await reject({ ...original, title: 'Open' }, 'bad-params')
  await send(original)
  await send(fresh[1])
})

test('same-version reinstall and rollback retire all commands of that package only', async () => {
  const { bus, find, reject, send } = sender('sidebar')
  bus.set([handler('a'), handler('a', 'preview'), handler('b')])
  const before = await find()
  const preview = await find()
  const kept = await find()
  bus.reinstall('a')
  await reject(before[0], 'peer-gone')
  await reject(before[2], 'peer-gone')
  await reject(preview[1], 'peer-gone')
  const replacement = await find()
  bus.reinstall('a')
  await reject(replacement[0], 'peer-gone')
  await reject(replacement[2], 'peer-gone')
  await send(kept[2])
  const restored = await find()
  await send(restored[1])
})

test('withdrawing a receiver keeps its outbound choices, disabling it retires both roles', async () => {
  const a = sender('a')
  const { bus } = a
  const sidebar = sender('sidebar', bus)
  const both = [handler('a'), handler('b')]
  bus.set(both)
  const first = await a.find()
  assert.deepEqual(first.map(t => t.plugin), ['b'])
  bus.set([both[1]])
  bus.set(both)
  await a.send(first[0])

  const outbound = await a.find()
  const inbound = await sidebar.find()
  const kept = await sidebar.find()
  bus.setEnabled('a', false)
  bus.setEnabled('a', false)
  assert.deepEqual((await sidebar.find()).map(t => t.plugin), ['b'])
  await assert.rejects(a.find({ ...files, count: 0 }), { code: 'bad-params' })
  await assert.rejects(a.find(), { code: 'peer-gone' })
  assert.equal(bus.sent.length, 1)
  bus.setEnabled('a', true)
  await a.reject(outbound[0], 'peer-gone')
  await sidebar.reject(inbound[0], 'peer-gone')
  await sidebar.reject(inbound[1], 'peer-gone')
  await sidebar.send(kept[1])
  await a.send((await a.find())[0])
  await sidebar.send((await sidebar.find())[0])
})

test('replacing or restarting a sender without commands preserves other senders', async () => {
  const left = sender('left')
  const { bus } = left
  const right = sender('right', bus)
  bus.set([handler('a'), handler('b')])
  const first = await left.find()
  const independent = await right.find()
  await right.reject(first[0], 'peer-gone')
  bus.reinstall('left')
  await left.reject(first[0], 'peer-gone')
  await left.reject(first[1], 'peer-gone')
  const next = await left.find()
  bus.setEnabled('left', false)
  bus.reinstall('left')
  await assert.rejects(left.find(), { code: 'peer-gone' })
  bus.setEnabled('left', true)
  await left.reject(next[0], 'peer-gone')
  await left.reject(next[1], 'peer-gone')
  await right.send(independent[0])
  await left.send((await left.find())[1])
})

test('the caller path filters receivers and a circular dispatch consumes a matching group', async () => {
  const direct = sender('sidebar')
  const { bus } = direct
  const via = sender(['a', 'sidebar'], bus)
  bus.set([handler('a'), handler('b'), handler('sidebar')])
  const filtered = await via.find()
  assert.deepEqual(filtered.map(t => t.plugin), ['b'])
  const [first, second] = await direct.find()
  await via.reject(first, 'bad-params')
  await direct.reject(second, 'peer-gone')
  await direct.send(filtered[0])
})

test('payload validation precedes ticket lookup, matching follows it', async () => {
  const { bus, find, reject, send } = sender()
  bus.set([handler('a'), handler('b'), handler('link', 'open', 'url')])
  for (const query of [{ ...files, count: 257 }, { kind: 'text', count: 2 }]) {
    await assert.rejects(find(query), { code: 'bad-params' })
  }
  const [first, second] = await find()
  await reject(first, 'bad-params', { files: ['', 'a'] })
  await send(second)
  for (const bad of [{ files: [] }, { files: Array(257).fill('x') }, { files: [''] }, { url: 'a:bad link' }]) {
    await reject(first, 'bad-params', bad)
  }
  await reject(first, 'peer-gone', { files: ['short'] })
  await reject(first, 'peer-gone', { text: 'other' })
  const [link] = await find({ kind: 'url', count: 1 })
  await reject(link, 'bad-params', { url: '1invalid:x' })
  await send(link, { url: 'app+link:ok' })
})

test('each sender can hold 32 nonempty groups and loses only its own oldest on the 33rd', async () => {
  const left = sender('left')
  const { bus } = left
  const right = sender('right', bus)
  bus.set([handler('a'), handler('b')])
  const owners = [left, right]
  const groups = [[], []]
  for (let i = 0; i < 32; i++) {
    for (const [index, who] of owners.entries()) groups[index].push(await who.find())
  }
  bus.set([handler('b')])
  for (const [index, who] of owners.entries()) {
    const [oldest, next] = groups[index]
    assert.deepEqual(await who.find({ kind: 'text', count: 1 }), [])
    await who.reject({ ...oldest[1], title: 'changed' }, 'bad-params')
    const newest = await who.find()
    await who.reject(oldest[1], 'peer-gone')
    await who.reject(oldest[0], 'peer-gone')
    await who.send(next[1])
    await who.send(newest[0])
  }
  assert.equal(bus.sent.length, 4)
})

test('31 fully withdrawn groups free their slots and do not evict the first file choice', async () => {
  const { bus, find, reject, send } = sender()
  const open = handler('a')
  const text = handler('a', 'open', 'text')
  bus.set([open, text])
  const [oldest] = await find()
  const withdrawn = []
  for (let i = 0; i < 31; i++) {
    const targets = await find({ kind: 'text', count: 1 })
    assert.equal(targets.length, 1)
    withdrawn.push(targets[0])
  }
  bus.set([open])
  bus.set([open, text])
  await reject({ ...withdrawn[0], title: 'changed' }, 'peer-gone', { text: 'old' })
  await reject(withdrawn.at(-1), 'peer-gone', { text: 'old' })
  for (let i = 0; i < 30; i++) await find()
  const [newest] = await find()
  await send(oldest)
  await send(newest)
})

test('back-to-back dispatches consume one ticket synchronously', async () => {
  const { bus, find, dispatch, reject } = sender()
  bus.set([handler('a'), handler('b')])
  const [first, second] = await find()
  const [one, two] = await Promise.allSettled([dispatch(first), dispatch(second)])
  assert.deepEqual(one, { status: 'fulfilled', value: { plugin: 'a', command: 'open' } })
  assert.equal(two.status, 'rejected')
  assert.equal(two.reason.code, 'peer-gone')
  assert.deepEqual(bus.sent, [{ target: first, payload }])
  await reject(first, 'peer-gone')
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

test('a locked screen still takes notifications but no button presses', async () => {
  const { bus, cx, seen } = setup()
  bus.locked = true
  const sent = await cx.service(NotificationsV1).show({ id: 'done', title: 'Done', actions: [{ label: 'Open', action: 'open' }] })
  assert.equal(sent.state, 'shown')
  assert.equal(bus.press('done', sent.revision, 'open'), false)
  assert.equal(bus.press('done', sent.revision), true)
  assert.deepEqual(seen, [{ id: 'done', seq: sent.revision, action: null }])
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
