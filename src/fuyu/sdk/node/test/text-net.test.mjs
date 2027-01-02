import assert from 'node:assert/strict'
import test from 'node:test'
import { IpcV1, NetV1, TextV1, definePlugin, view } from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

function plugin(extra) {
  return definePlugin({
    initial: () => ({ last: '' }),
    view: state => view.text(state.last),
    act(state, act) { state.last = act },
    ...extra
  })
}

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

test('net/v1 request carries publicOnly, surfaces protected/unsupported and cancels on stop', async () => {
  const parts = []
  const host = new Fake(plugin({
    start(_, cx) {
      cx.run(
        cx.service(NetV1).methods.request(
          { url: 'https://example.com/', publicOnly: true },
          { onPart: part => parts.push(part) }
        ),
        () => 'ok',
        e => e.code
      )
    }
  })).start()
  assert.equal(host.calls()[0].body.publicOnly, true)
  host.part(1n, { type: 'head', status: 200, url: 'https://example.com/', headers: [], notModified: false, validators: {} })
  host.part(1n, { type: 'text', text: '<title>Hi</title>' })
  host.part(1n, { type: 'end', bytes: 17n })
  host.reply(1n, null)
  await host.settle()
  assert.equal(host.saved().last, 'ok')
  assert.equal(parts[1].text, '<title>Hi</title>')

  for (const code of ['protected', 'unsupported']) {
    const failed = new Fake(plugin({
      start(_, cx) {
        cx.run(
          cx.service(NetV1).methods.request({ url: 'http://127.0.0.1/', publicOnly: true }, { onPart() {} }),
          () => 'ok',
          e => e.code
        )
      }
    })).start()
    failed.fail(1n, code, code)
    await failed.settle()
    assert.equal(failed.saved().last, code)
  }

  let pending
  const stopped = new Fake(plugin({
    start(_, cx) {
      pending = cx.service(NetV1).methods.request(
        { url: 'https://example.com/', publicOnly: true },
        { signal: cx.signal, onPart() {} }
      )
    }
  })).start()
  stopped.stop()
  await assert.rejects(pending, { code: 'cancelled' })
})

test('ipc/v1 opens with default sameUser, round-trips bytes, propagates unsupported and aborts on stop', async () => {
  const seen = []
  const host = new Fake(plugin({
    start(_, cx) {
      const ipc = cx.service(IpcV1)
      cx.run((async () => {
        const { id } = await ipc.open({ address: '/tmp/demo.sock', timeoutMs: 5_000 })
        await ipc.write({ id, data: new Uint8Array([1, 2]) })
        const got = await ipc.read({ id, most: 16, timeoutMs: 5_000 })
        await ipc.close({ id })
        return Array.from(got.data).join(',')
      })(), value => value, e => e.code)
    }
  })).serve(IpcV1, {
    open(req) {
      seen.push(req)
      return { id: 7n }
    },
    write() { return null },
    read() { return { data: new Uint8Array([9, 8]), end: false } },
    close() { return null }
  }).start()
  await host.settle()
  assert.equal(host.saved().last, '9,8')
  assert.equal(seen[0].address, '/tmp/demo.sock')
  assert.equal(seen[0].sameUser, undefined)

  const unsupported = new Fake(plugin({
    start(_, cx) {
      cx.run(cx.service(IpcV1).open({ address: '\\\\.\\pipe\\demo', timeoutMs: 1_000 }), () => 'ok', e => e.code)
    }
  })).start()
  unsupported.fail(1n, 'unsupported', 'unsupported')
  await unsupported.settle()
  assert.equal(unsupported.saved().last, 'unsupported')

  let pending
  const stopped = new Fake(plugin({
    start(_, cx) {
      pending = cx.service(IpcV1).open({ address: '/tmp/demo.sock', timeoutMs: 5_000 }, { signal: cx.signal })
    }
  })).start()
  stopped.stop()
  await assert.rejects(pending, { code: 'cancelled' })
})
