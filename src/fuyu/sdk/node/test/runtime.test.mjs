import assert from 'node:assert/strict'
import test from 'node:test'
import { TimerV1, action, checkView, definePlugin, nodes, page, points, stringifyWire, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const start = { start: { id: 1n, protocol: 1, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } }
const counter = definePlugin({
  initial: () => ({ count: 0 }),
  view: state => view.button('已点 ' + state.count + ' 次', 'add'),
  act(state, act) { if (act === 'add') state.count++ }
})

test('one mixed batch preserves u64 ids and the action inside the JSON string', () => {
  const runtime = counter.createRuntime()
  const output = runtime.turnJson(String.raw`[
    {"start":{"id":18446744073709551615,"protocol":1,"settings":{},"locale":"zh-CN","utc_offset_min":480,"data_dir":""}},
    {"visible":{"surface":{"point":"island.page/v2","id":"main"},"visible":true}},
    {"render":{"id":2,"surface":{"point":"island.page/v2","id":"main"},"frame":{"width":400,"height":240,"dark":false}}},
    {"act":{"seq":3,"surface":{"point":"island.page/v2","id":"main"},"act":{"action":"\"add\""}}}
  ]`)
  assert.equal(output, '[{"done":{"id":18446744073709551615,"body":{"serves":[]}}},' +
    '{"done":{"id":2,"body":{"button":{"label":"已点 0 次","on":"\\"add\\""}}}},' +
    '{"changed":{"surface":{"point":"island.page/v2","id":"main"}}},{"state":{"body":{"count":1}}}]')
  assert.deepEqual(runtime.turn([{ stop: { id: 4n } }]), [{ done: { id: 4n, body: { count: 1 } } }])
  assert.deepEqual(runtime.turn([]), [])
})

test('异步消息遇到 busy 后按序补送，不重复已发出的消息', async () => {
  const sent = []
  let post, blocked = true
  const delivered = Promise.withResolvers()
  const app = definePlugin({
    ...counter,
    start(_, cx) { post = cx.post }
  }).createRuntime({
    push(frame) {
      if (blocked) throw Object.assign(Error('busy'), { code: 'busy' })
      sent.push(frame[0].state.body.count)
      if (sent.length === 2) delivered.resolve()
    }
  })
  try {
    app.turn([start])
    post('add')
    await Promise.resolve()
    post('add')
    await Promise.resolve()
    assert.deepEqual(sent, [])
    blocked = false
    await delivered.promise
    assert.deepEqual(sent, [1, 2])
    blocked = true
    post('add')
    await Promise.resolve()
    const next = app.turn([{ act: { surface: page(), act: { action: action('add') } } }])
    assert.deepEqual(next.map(m => m.state.body.count), [4])
    blocked = false
    await new Promise(resolve => setTimeout(resolve, 40))
    assert.deepEqual(sent, [1, 2])
  } finally { app.dispose() }
})

test('异步队列满 8 MiB 丢帧时不标已保存并在排空后补存，turn 不把 pending 拼进同步回包', async () => {
  const pushed = [], savedNotices = [], problems = []
  let post, blocked = true, delivered = Promise.withResolvers()
  const app = definePlugin({
    initial: () => ({ tag: '' }),
    view: state => view.text(state.tag),
    start(_, cx) { post = cx.post },
    act(state, act, cx) {
      if (act.kind === 'fill') {
        cx.trail(act.id, { name: 'fill', text: 'x'.repeat(act.size) })
      } else if (act.kind === 'save') {
        state.tag = act.tag
        cx.remember({ tag: act.tag })
      }
    },
    stateSaved(_, ok) { savedNotices.push(ok) }
  }).createRuntime({
    diagnostic: problem => problems.push(problem),
    push(frame) {
      if (blocked) throw Object.assign(Error('busy'), { code: 'busy' })
      pushed.push(frame)
      if (frame.some(m => m.state?.body?.tag === 'kept')) delivered.resolve()
    }
  })
  try {
    app.turn([start])
    const chunk = 3 * (1 << 20)
    post({ kind: 'fill', id: 'a', size: chunk })
    await Promise.resolve()
    post({ kind: 'fill', id: 'b', size: chunk })
    await Promise.resolve()
    const syncReply = app.turn([{ render: { id: 2n, surface: page(), frame: { width: 200, height: 100, dark: false } } }])
    assert.equal(syncReply.length, 1)
    assert.equal(syncReply[0].done.id, 2n)
    post({ kind: 'fill', id: 'c', size: chunk })
    post({ kind: 'save', tag: 'kept' })
    await Promise.resolve()
    assert.ok(problems.some(p => p.code === 'busy'))
    assert.deepEqual(savedNotices, [false])
    blocked = false
    await delivered.promise
    assert.ok(pushed.some(frame => frame.some(m => m.put?.surface?.id === 'a')))
    assert.ok(pushed.some(frame => frame.some(m => m.put?.surface?.id === 'b')))
    assert.ok(pushed.some(frame => frame.some(m => m.state?.body?.tag === 'kept')))
    assert.ok(pushed.some(frame => frame.some(m => m.memory?.body?.tag === 'kept')))
  } finally { app.dispose() }
})

test('unknown requests fail individually and malformed messages do not consume the rest', () => {
  const diagnostics = []
  const runtime = counter.createRuntime({ diagnostic: problem => diagnostics.push(problem) })
  const batch = runtime.turn([start, { future: { id: 6n } }, { newer: {} }, { render: { id: 8n } }, { stop: { id: 9n } }])
  assert.deepEqual(batch.filter(m => m.failed).map(m => [m.failed.id, m.failed.failure.code]), [[6n, 'unsupported'], [8n, 'unsupported']])
  assert.equal(diagnostics[0].code, 'unsupported')
  assert.equal(batch.at(-1).done.id, 9n)
  const other = counter.createRuntime()
  assert.equal(other.turn([{ start: { ...start.start, protocol: 5 } }])[0].failed.failure.code, 'unsupported')
})

test('按钮的编号按十进制字符串往返，拒绝直接编码 bigint', () => {
  const id = 18446744073709551615n
  assert.throws(() => view.button('打开', { id }), TypeError)
  assert.throws(() => action({ id }), TypeError)
  const button = checkView(view.button('打开', { id: String(id) })).button
  assert.equal(BigInt(JSON.parse(button.on).id), id)
})

test('a fake click survives a restart and settings are saved without another click', () => {
  const plugin = definePlugin({ ...counter, settingsChanged(state, cx) { state.count = cx.env.settings.count } })
  const first = fake(plugin).start()
  first.show()
  first.click(page(), '已点 0 次')
  assert.deepEqual(first.takeChanged(), [{ surface: page() }])
  assert.deepEqual(first.saved(), { count: 1 })
  first.changeSettings({ count: 7 })
  assert.deepEqual(first.saved(), { count: 7 })
  const second = fake(plugin).state(first.stop()).start()
  assert.deepEqual(second.texts(), ['已点 7 次'])
})

test('a bad state cannot overwrite a valid one, including at stop', () => {
  const reports = []
  const plugin = definePlugin({
    ...counter,
    act(state, act) { state.count = act === 'bad' ? 1n : 'x'.repeat(1 << 20) },
    stateSaved(_, saved) { reports.push(saved) }
  })
  const host = fake(plugin).state({ count: 2 }).start()
  host.act(page(), { action: action('bad') })
  host.act(page(), { action: action('large') })
  assert.deepEqual(reports, [false, false])
  assert.deepEqual(host.saved(), { count: 2 })
  assert.deepEqual(host.problems.map(p => p.code), ['bad-result', 'too-large'])
  assert.throws(() => host.stop(), { code: 'too-large' })
  assert.deepEqual(host.saved(), { count: 2 })
})

test('row refresh, input, settings, memory and lifetimes are separate', () => {
  const calls = []
  const plugin = definePlugin({
    ...counter,
    start(_, cx) {
      cx.onDispose(() => calls.push(1))
      cx.onDispose(() => calls.push(2))
      cx.remember({ working: true })
      cx.trail('now', { name: 'Running', ttl_ms: 3000n })
    },
    view() {
      return view.column([
        view.input({ name: 'Search', key: 'q', submit: action('submit') }),
        view.list({ id: 'items', total: 10 })
      ])
    },
    act(state, act, cx) {
      state.count = Number(cx.value)
      cx.rowsChanged(cx.surface, 'items')
      cx.edit(cx.surface, 'q', 'clear')
    },
    rows(state, _s, _list, from) { return [{ id: String(from), title: [{ text: String(state.count) }] }] }
  })
  const host = fake(plugin).start()
  host.show()
  host.submit(page(), 'q', '12')
  assert.deepEqual(host.takeChanged(), [{ surface: page(), list: 'items' }])
  assert.deepEqual(host.takeEdits(), [{ surface: page(), key: 'q', edit: 'clear' }])
  assert.deepEqual(host.rows(page(), 'items', 5, 6), [{ id: '5', title: [{ text: '12' }] }])
  assert.equal(host.trail('now').ttl_ms, 3000n)
  assert.deepEqual(host.memory, { working: true })
  assert.deepEqual(host.stop(), { count: 12 })
  assert.deepEqual(calls, [2, 1])
})

test('all node tags have constructors, names and tree limits are checked', () => {
  assert.equal(points.IslandPage, 'island.page/v2')
  for (const [name, tag] of Object.entries(nodes)) assert.equal(typeof view[name], 'function', tag)
  assert.deepEqual(checkView(view.timeText({ clock: { ago: 6n } })), { 'time-text': { clock: { ago: 6n } } })
  assert.throws(() => checkView(view.button('', 'x')), /Unnamed/)
  assert.throws(() => checkView(view.column(Array(500).fill(view.text('x')))), /Too many/)
  assert.throws(() => checkView(view.text('x'.repeat(256 << 10))), { code: 'too-large' })
  const input = view.input({ name: 'Query', key: 'q' })
  assert.throws(() => checkView(view.row([input, input])), /Duplicate/)
  assert.throws(() => checkView(view.preview({ name: 'x', width: 1, height: 2, content: input })), /Unexpected/)
  let tree = view.text('ok')
  for (let i = 0; i < 12; i++) tree = view.row([tree])
  assert.throws(() => checkView(tree), /too deep/)
})

test('manifest defaults and existing settings survive a partial change, failed saves retry on the next action', () => {
  const plugin = definePlugin({
    ...counter,
    settingsChanged(state, cx) {
      state.count = cx.env.settings.base + cx.env.settings.increment
    }
  })
  const host = fake(plugin).manifest({ fuyu: { settings: [{ key: 'base', default: 10 }] } }).start()
  host.changeSettings({ increment: 3 })
  assert.deepEqual(host.saved(), { count: 13 })
  assert.deepEqual(host.send({ saved: { saved: false } }), [])
  assert.deepEqual(host.send({ act: { surface: page(), act: { action: action('noop') } } }), [{ state: { body: { count: 13 } } }])
})

test('an undeclared slot and an incorrect service list fail in a manifest-aware fake', () => {
  const plugin = definePlugin({ ...counter, start(_, cx) { cx.banner('result', { title: 'Done' }) } })
  assert.throws(() => fake(plugin).manifest({ points: [] }).start(), /Undeclared/)
  assert.throws(() => fake(counter).manifest({ provides: ['todos/v1'] }).start(), /serves/)
})

test('a bound slider reaches drive and only the release redraws and saves', () => {
  const seen = []
  const app = definePlugin({
    initial: () => ({ level: 0 }),
    view: () => view.text('level'),
    start(_, cx) { cx.livePut('level', 1n, 20) },
    act() {},
    drive(state, name, value, finalValue) {
      seen.push([name, value, finalValue])
      state.level = value
    }
  }).createRuntime()
  try {
    assert.deepEqual(app.turn([start]).find(m => m['live.put'])['live.put'], { name: 'level', seq: 1n, value: 20 })
    app.turn([{ visible: { surface: page(), visible: true } }])
    assert.deepEqual(app.turn([{ drive: { name: 'level', value: 30, final_value: false } }]), [])
    const released = app.turn([{ drive: { name: 'level', value: 40, final_value: true } }])
    assert.deepEqual(released, [{ changed: { surface: page() } }, { state: { body: { level: 40 } } }])
    assert.deepEqual(seen, [['level', 30, false], ['level', 40, true]])
  } finally { app.dispose() }
})

test('对象里的 undefined 属性在保存状态和编码动作时自动忽略，顶层与数组内仍拒绝', () => {
  assert.equal(stringifyWire({ id: 1, tag: undefined, nested: { a: undefined, b: null } }), '{"id":1,"nested":{"b":null}}')
  assert.throws(() => stringifyWire(undefined), TypeError)
  assert.throws(() => stringifyWire([1, undefined]), TypeError)
  assert.equal(action({ id: 1, tag: undefined }), '{"id":1}')
  const plugin = definePlugin({
    initial: () => ({ selected: 'item-1', count: 1 }),
    view: state => view.button('清空', { kind: 'clear', tag: undefined, prev: state.selected }),
    act(state, act) {
      if (act.kind === 'clear') state.selected = undefined
    }
  })
  const host = fake(plugin).start()
  host.show()
  host.click(page(), '清空')
  assert.deepEqual(host.problems, [])
  assert.deepEqual(host.saved(), { count: 1 })
  assert.deepEqual(host.stop(), { count: 1 })
})

test('同批消息中 posted 立即生效，stop 前跑完 posted 且 onDispose 可调用宿主清理', () => {
  const problems = []
  const app = definePlugin({
    initial: () => ({ ticks: 0, stopped: false }),
    start(_, cx) {
      cx.watch(TimerV1.events.clock, null, () => 'tick')
      cx.onDispose(() => {
        cx.hideBanner('tip')
        cx.blobs.release(9n).catch(() => {})
      })
    },
    view: state => view.text('ticks:' + state.ticks),
    act(state, act) {
      if (act === 'tick') state.ticks++
      if (act === 'final') state.stopped = true
    },
    stop(_, cx) { cx.post('final') }
  }).createRuntime({ diagnostic: problem => problems.push(problem) })
  try {
    const watch = app.turn([start]).find(m => m.watch).watch.id
    const signal = seq => ({ signal: { watch, seq, body: { unixMs: 100n, utcOffsetMinutes: 0 } } })
    const frame = { width: 200, height: 100, dark: false }
    const rendered = app.turn([signal(1n), { render: { id: 2n, surface: page(), frame } }])
    assert.equal(rendered.find(m => m.done?.id === 2n).done.body.text.spans[0].text, 'ticks:1')
    const stopping = app.turn([signal(2n), { stop: { id: 3n } }])
    assert.deepEqual(stopping.find(m => m.done?.id === 3n).done.body, { ticks: 2, stopped: true })
    assert.ok(stopping.some(m => m.remove?.surface?.point === points.Banner && m.remove.surface.id === 'tip'))
    assert.ok(stopping.some(m => m.call?.service === 'blob/v1' && m.call.method === 'release' && m.call.body.id === 9n))
    assert.deepEqual(problems, [])
  } finally { app.dispose() }
})

test('写盘失败或超 1 MiB 后在 stateSaved(false) 里瘦身的新状态立即保存且不跳过 memory', () => {
  const plugin = definePlugin({
    initial: () => ({ text: 'init' }),
    view: state => view.text(state.text),
    act(state, act, cx) {
      if (act === 'grow') state.text = 'medium'
      if (act === 'huge') {
        state.text = 'x'.repeat(1 << 20)
        cx.remember({ kept: 1 })
      }
    },
    stateSaved(state, ok) {
      if (!ok) state.text = 'trimmed'
    }
  })
  const host = fake(plugin).start()
  host.act(page(), { action: action('grow') })
  assert.deepEqual(host.saved(), { text: 'medium' })
  const retried = host.send({ saved: { saved: false } })
  assert.deepEqual(retried, [{ state: { body: { text: 'trimmed' } } }])
  assert.deepEqual(host.saved(), { text: 'trimmed' })
  host.act(page(), { action: action('huge') })
  assert.deepEqual(host.saved(), { text: 'trimmed' })
  assert.deepEqual(host.memory, { kept: 1 })
  const host2 = fake(definePlugin({
    initial: () => ({ text: 'init' }),
    view: state => view.text(state.text),
    act(state, act, cx) {
      if (act === 'huge') {
        state.text = 'x'.repeat(1 << 20)
        cx.remember({ kept: 2 })
      }
    },
    stateSaved(state, ok) {
      if (!ok) state.text = 'slim'
    }
  })).start()
  host2.act(page(), { action: action('huge') })
  assert.deepEqual(host2.saved(), { text: 'slim' })
  assert.deepEqual(host2.memory, { kept: 2 })
})

test('超长报错在 4096 码元处截断代理对时不产出孤立代理转义', () => {
  const app = definePlugin({
    initial: () => ({}),
    view() { throw Error('a'.repeat(4095) + '😀') },
    act() {}
  }).createRuntime()
  try {
    app.turn([start])
    const wire = app.turnJson(stringifyWire([{
      render: { id: 2n, surface: page(), frame: { width: 200, height: 100, dark: false } }
    }]))
    assert.ok(!/\\ud[89a-f][0-9a-f]{2}/i.test(wire))
    const [reply] = JSON.parse(wire)
    assert.equal(reply.failed.id, 2)
    assert.ok(reply.failed.failure.message.isWellFormed())
  } finally { app.dispose() }
})
