import assert from 'node:assert/strict'
import test from 'node:test'
import { BlobV1, TimerV1, definePlugin, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

test('cx.run 和 cx.watch 拒绝 async 回调，不把 Promise 当动作投递也不产生未捕获拒绝', async () => {
  const acts = []
  const plugin = definePlugin({
    initial: () => ({}),
    view: () => view.text('ok'),
    start(_, cx) {
      cx.run(Promise.resolve('ok'), async () => { throw Error('then-reject') })
      cx.run(Promise.reject(Error('task-fail')), () => 'unused', async () => 'bad-failed')
      cx.watch(
        TimerV1.events.clock,
        null,
        async () => { throw Error('signal-reject') },
        async () => 'bad-watch-fail',
        async () => 'bad-gap'
      )
    },
    act(_, act) { acts.push(act) }
  })
  const host = fake(plugin).start()
  const [watch] = host.watches()
  host.send({ signal: { watch: watch.id, seq: 1n, body: { unixMs: 1n, utcOffsetMinutes: 0 } } })
  host.send({ gap: { watch: watch.id, from: 1n, to: 2n } })
  host.send({ 'watch-failed': { watch: watch.id, failure: { code: 'peer-gone', message: 'offline' }, retrying: true } })
  await host.settle()
  assert.deepEqual(acts, [])
  assert.equal(host.problems.filter(p => /Use cx\.run/.test(p.message)).length, 5)
})

test('借用图片命令经 cx.post 进 act 再读图时不会提前回 done', async () => {
  const pushed = []
  const app = definePlugin({
    initial: () => ({ length: 0 }),
    view: state => view.text(String(state.length)),
    command(_, _name, cx) {
      cx.post({ kind: 'load', image: cx.value.image })
    },
    act(state, act, cx) {
      if (act.kind === 'load') cx.run(cx.blobs.read({ blob: act.image }), data => ({ kind: 'done', length: data.length }))
      if (act.kind === 'done') state.length = act.length
    }
  }).createRuntime({ push: frame => pushed.push(...frame) })
  try {
    app.turn([{ start: { id: 1n, protocol: 1, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } }])
    const first = app.turn([{ command: { id: 2n, command: 'ocr', input: { image: 42n } } }])
    assert.ok(!first.some(m => m.done?.id === 2n))
    const sizeCall = first.find(m => m.call?.service === 'blob/v1' && m.call.method === 'size')
    assert.equal(sizeCall.call.body.id, 42n)
    assert.equal(sizeCall.call.during, 2n)
    app.turn([{ done: { id: sizeCall.call.id, body: 3n } }])
    await new Promise(resolve => setImmediate(resolve))
    const readCall = pushed.find(m => m.call?.service === 'blob/v1' && m.call.method === 'read')
    assert.ok(readCall)
    assert.ok(!pushed.some(m => m.done?.id === 2n))
    app.turn([{ done: { id: readCall.call.id, body: 'AQID' } }])
    await new Promise(resolve => setImmediate(resolve))
    assert.ok(pushed.some(m => m.done?.id === 2n && m.done.body === null))
    assert.equal(app.state.length, 3)
  } finally { app.dispose() }
})

test('cx.blobs.read 带 release 时释放报错不覆盖原始读取异常', async () => {
  let blobs, released = 0
  const host = fake(definePlugin({
    initial: () => ({}),
    view: () => view.text('ok'),
    start(_, cx) { blobs = cx.blobs },
    act() {}
  })).serve(BlobV1, {
    size: () => 10n,
    release() {
      released++
      throw Object.assign(Error('gone'), { code: 'not-found' })
    }
  }).start()
  await assert.rejects(blobs.read({ blob: 7n }, { release: true, limit: 4n }), { code: 'too-large' })
  assert.equal(released, 1)
  host.stop()
})
