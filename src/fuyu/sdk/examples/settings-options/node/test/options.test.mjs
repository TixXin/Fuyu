import assert from 'node:assert/strict'
import test from 'node:test'
import { createRuntime, points, ScreenV1, surface } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import demo from '../src/index.ts'

function start(system) {
  return { start: {
    id: 1n, protocol: 1, locale: 'zh-CN', system, utc_offset_min: 0, data_dir: '',
    settings: { screen: 'primary', layout: '1 × 1' }
  } }
}

function ask(id, screen) {
  const body = screen === undefined
    ? { key: 'screen', options_from: 'screens', values: {} }
    : { key: 'layout', options_from: 'layouts', values: { screen } }
  return { call: { id, service: '$fuyu.settings', method: 'options', caller: [], body } }
}

function display(id, width, height, primary) {
  const bounds = { x: 0, y: 0, width, height }
  return { id, bounds, workArea: bounds, primary, scale: 2 }
}

test('保留全量设置通知，未实现查询的插件明确拒绝', () => {
  const runtime = createRuntime({
    initial: () => ({ count: 0 }),
    settingsChanged(state) { state.count++ }
  })
  assert.deepEqual(runtime.turn([start('windows')])[0].done.body.serves, [])
  const answer = runtime.turn([ask(2n, 'left'), { settings: { values: { screen: 'right' } } }])
  assert.equal(answer[0].failed.failure.code, 'unsupported')
  assert.equal(answer[0].failed.id, 2n)
  assert.deepEqual(answer[1].state.body, { count: 1 })
  runtime.dispose()
})

test('只读实例状态，拒绝别的插件代发和不完整的查询', () => {
  const runtime = createRuntime({
    initial: () => ({ name: 'A' }),
    settingsOptions(state, query) { return { key: query.key, items: [state.name, query.values.screen] } }
  })
  const foreign = ask(3n, 'left')
  foreign.call.caller = ['@other/demo']
  const broken = ask(4n, 'left')
  delete broken.call.body.options_from
  const result = runtime.turn([start('windows'), ask(2n, 'right'), foreign, broken])
  assert.deepEqual(result[0].done.body.serves, [])
  assert.deepEqual(result[1], { done: { id: 2n, body: { key: 'layout', items: ['A', 'right'] } } })
  assert.equal(result[2].failed.failure.code, 'not-ready')
  assert.equal(result[3].failed.failure.code, 'bad-params')
  assert.equal(result.length, 4)
  runtime.dispose()
})

test('切屏取消旧请求，拔屏临时选主屏，空列表不写回', { timeout: 3000 }, async () => {
  const wide = display('wide', 1920, 1080, true)
  const tall = display('tall', 1080, 1920, false)
  for (const system of ['windows', 'macos']) {
    let next
    const runtime = demo.createRuntime({ push: batch => next.resolve(batch) })
    try {
      runtime.turn([start(system)])
      const [first] = runtime.turn([ask(2n, 'wide')])
      assert.deepEqual(runtime.turn([{ cancel: { id: 2n } }]), [{ cancel: { id: first.call.id } }])
      runtime.turn([{ done: { id: first.call.id, body: { displays: [wide] } } }])
      async function request(id, screen, displays) {
        next = Promise.withResolvers()
        const calls = runtime.turn([ask(id, screen)])
        assert.equal(calls.length, 1)
        const [request] = calls
        assert.equal(request.call.service, 'screen/v1')
        assert.equal(request.call.method, 'displays')
        assert.deepEqual(runtime.turn([{ done: { id: request.call.id, body: { displays } } }]), [])
        const batch = await next.promise
        assert.equal(batch.length, 1)
        assert.equal(batch[0].done.id, id)
        assert.equal(batch[0].done.body.key, screen === undefined ? 'screen' : 'layout')
        return batch[0].done.body.items
      }
      const rows = ['1 × 1', '1 × 2', '1 × 3']
      const columns = ['1 × 1', '2 × 1', '3 × 1']
      assert.deepEqual(await request(3n, 'tall', [wide, tall]), rows)
      assert.deepEqual(await request(4n, 'tall', [wide]), columns)
      assert.deepEqual(await request(5n, 'tall', []), [])
      const reserved = display('primary', 900, 1600, false)
      const duplicate = display('tall', 1280, 720, false)
      const follow = { value: 'primary', zh: '跟随主屏', en: 'Follow primary' }
      const unit = system === 'macos' ? 'pt' : 'px'
      const portrait = 'tall · 1080×1920 ' + unit
      const landscape = 'wide · 1920×1080 ' + unit
      assert.deepEqual(await request(6n, undefined, [tall, reserved, wide, duplicate]), [
        follow,
        { value: 'tall', zh: portrait, en: portrait },
        { value: 'wide', zh: landscape, en: landscape }
      ])
      assert.deepEqual(await request(7n, undefined, [wide]), [follow, { value: 'wide', zh: landscape, en: landscape }])
      assert.deepEqual(await request(8n, undefined, []), [follow])
      const screens = [reserved, wide, tall, duplicate]
      assert.deepEqual(await request(9n, 'tall', screens), rows)
      assert.deepEqual(await request(10n, 'primary', screens), columns)
      const secondary = { ...wide, primary: false }
      const swapped = [reserved, secondary, { ...tall, primary: true }, duplicate]
      assert.deepEqual(await request(11n, 'primary', swapped), rows)
      assert.deepEqual(await request(12n, 'wide', swapped), columns)
      assert.deepEqual(await request(13n, 'primary', [reserved, secondary]), rows)
      assert.deepEqual(await request(14n, 'primary', [secondary]), columns)
      assert.deepEqual(await request(15n, 'primary', []), [])
    } finally {
      runtime.dispose()
    }
  }
})

test('预览从副屏切回跟随主屏，临时回退不覆盖屏幕和布局', () => {
  const texts = { zh: { disconnected: '所选屏幕已断开', none: '没有可用屏幕' }, en: {} }
  const host = fake(demo, { texts }).setting('screen', 'tall').setting('layout', '1 × 2').start()
  const page = surface(points.Settings, 'current')
  const preview = () => host.texts(page).join('\n')
  const update = displays => host.emit(ScreenV1.states.displays, { displays })
  const reserved = display('primary', 900, 1600, false)
  const wide = display('wide', 1920, 1080, true)
  const tall = display('tall', 1080, 1920, false)
  try {
    update([reserved, wide, tall])
    assert.match(preview(), /^tall · 1080×1920 px/)
    update([reserved, wide])
    assert.match(preview(), /^wide · 1920×1080 px.*所选屏幕已断开/s)
    update([reserved, wide, tall])
    assert.match(preview(), /1 × 2/)
    host.changeSettings({ screen: 'primary' })
    assert.match(preview(), /^wide · 1920×1080 px.*1 × 1/s)
    assert.doesNotMatch(preview(), /已断开/)
    const secondary = { ...wide, primary: false }
    update([reserved, secondary, { ...tall, primary: true }])
    assert.match(preview(), /^tall · 1080×1920 px.*1 × 2/s)
    update([reserved, secondary])
    assert.match(preview(), /^primary · 900×1600 px/)
    update([])
    assert.deepEqual(host.texts(page), ['没有可用屏幕'])
    assert.deepEqual(host.calls(), [])
    assert.equal(host.saved(), undefined)
  } finally {
    host.stop()
  }
})
