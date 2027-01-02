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

test('command 中 cx.post 进 act 误调 cx.answer 仍被拒绝并正常结束命令', async () => {
  const host = fake(definePlugin({
    initial: () => ({}),
    view: () => view.text('ok'),
    command(_, _name, cx) { cx.post('reply') },
    act(_, act, cx) { if (act === 'reply') cx.answer('late') }
  })).start()
  assert.equal(await host.commandAnswer('ask', { text: 'hi' }), null)
  assert.ok(host.problems.some(p => p.code === 'bad-params' && /inside command/.test(p.message)))
  host.stop()
})

test('异步积压未发出的 memory 在 stop 时随回包带走，且超限 memory 不毁掉 stop 状态', async () => {
  const pushed = [], problems = []
  let remember, blocked = true
  const start = { start: { id: 1n, protocol: 1, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } }
  const first = definePlugin({
    initial: () => ({ count: 5 }),
    view: () => view.text('ok'),
    start(_, cx) { remember = cx.remember },
    act() {}
  }).createRuntime({
    diagnostic: p => problems.push(p),
    push(frame) {
      if (blocked) throw Object.assign(Error('busy'), { code: 'busy' })
      pushed.push(frame)
    }
  })
  try {
    first.turn([start])
    remember({ token: 'pending-mem' })
    await Promise.resolve()
    assert.equal(pushed.length, 0)
    const stopped = first.turn([{ stop: { id: 2n } }])
    assert.deepEqual(stopped.find(m => m.memory)?.memory.body, { token: 'pending-mem' })
    assert.deepEqual(stopped.find(m => m.done?.id === 2n)?.done.body, { count: 5 })
  } finally { first.dispose() }

  const second = definePlugin({
    initial: () => ({ count: 1 }),
    view: () => view.text('ok'),
    act(state, act, cx) {
      if (act === 'bad-mem') {
        state.count = 2
        cx.remember('x'.repeat((1 << 20) + 10))
      }
    }
  }).createRuntime({ diagnostic: p => problems.push(p) })
  try {
    second.turn([start])
    second.turn([{ act: { surface: { point: 'island.page/v2', id: 'main' }, act: { action: '"bad-mem"' } } }])
    const stopped = second.turn([{ stop: { id: 3n } }])
    assert.deepEqual(stopped.find(m => m.done?.id === 3n)?.done.body, { count: 2 })
    assert.ok(problems.some(p => p.code === 'too-large'))
  } finally { second.dispose() }
})

test('异步队列满 8 MiB 时 stateSaved(false) 里投递动作和改状态不会死循环，排空后补发重画与瘦身状态', async () => {
  const pushed = [], problems = []
  const page = { point: 'island.page/v2', id: 'main' }
  let post, blocked = true, calls = 0
  const drained = Promise.withResolvers()
  const app = definePlugin({
    initial: () => ({ tag: 'init', recovered: false }),
    view: state => view.text(`${state.tag}:${state.recovered}`),
    start(_, cx) { post = cx.post },
    act(state, act, cx) {
      if (act.kind === 'fill') cx.trail(act.id, { name: 'fill', text: 'x'.repeat(act.size) })
      if (act.kind === 'save') state.tag = act.tag
      if (act.kind === 'recover') state.recovered = true
    },
    stateSaved(state, ok, cx) {
      if (ok) return
      calls++
      state.tag = 'trimmed'
      cx.post({ kind: 'recover' })
    }
  }).createRuntime({
    diagnostic: p => problems.push(p),
    push(frame) {
      if (blocked) throw Object.assign(Error('busy'), { code: 'busy' })
      pushed.push(...frame)
      if (frame.some(m => m.state?.body?.recovered === true)) drained.resolve()
    }
  })
  try {
    app.turn([
      { start: { id: 1n, protocol: 1, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } },
      { visible: { surface: page, visible: true } }
    ])
    const chunk = 4 * (1 << 20) - 256
    post({ kind: 'fill', id: 'a', size: chunk })
    await Promise.resolve()
    post({ kind: 'fill', id: 'b', size: chunk })
    await Promise.resolve()
    post({ kind: 'save', tag: 'overflow' })
    await new Promise(resolve => setImmediate(resolve))
    assert.equal(calls, 1)
    assert.ok(problems.some(p => p.code === 'busy'))
    blocked = false
    await drained.promise
    assert.equal(calls, 1)
    assert.ok(pushed.some(m => m.changed?.surface?.id === 'main'))
    assert.deepEqual(pushed.findLast(m => m.state)?.state.body, { tag: 'trimmed', recovered: true })
  } finally { app.dispose() }
})

test('visible 中超 1 MiB 在 stateSaved(false) 瘦身时通知可见页重画，且 stateSaved 抛错不丢写盘重试', () => {
  const page = { point: 'island.page/v2', id: 'main' }
  const host = fake(definePlugin({
    initial: () => ({ label: 'ok' }),
    view: state => view.text(state.label),
    act() {},
    visible(state, _s, shown) { if (shown) state.label = 'x'.repeat(1 << 20) },
    stateSaved(state, ok) { if (!ok) state.label = 'trimmed-on-show' }
  })).start()
  host.show(page)
  assert.deepEqual(host.saved(), { label: 'trimmed-on-show' })
  assert.deepEqual(host.takeChanged(), [{ surface: page }])
  host.stop()

  const host2 = fake(definePlugin({
    initial: () => ({ count: 0 }),
    view: state => view.text(String(state.count)),
    act(state, act) { if (act === 'inc') state.count++ },
    stateSaved(_, ok) { if (!ok) throw Error('hook-boom') }
  })).start()
  host2.act(page, { action: '"inc"' })
  host2.send({ saved: { saved: false } })
  assert.ok(host2.problems.some(p => /hook-boom/.test(p.message)))
  const retried = host2.send({ act: { surface: page, seq: 9n, act: { action: '"noop"' } } })
  assert.deepEqual(retried, [{ state: { body: { count: 1 } } }])
  host2.stop()
})
