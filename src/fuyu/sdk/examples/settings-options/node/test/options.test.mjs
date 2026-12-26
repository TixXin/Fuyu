import assert from 'node:assert/strict'
import test from 'node:test'
import { createRuntime } from '@fuyu/plugin'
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
        const [request] = runtime.turn([ask(id, screen)])
        assert.equal(request.call.service, 'screen/v1')
        assert.equal(request.call.method, 'displays')
        runtime.turn([{ done: { id: request.call.id, body: { displays } } }])
        const batch = await next.promise
        assert.equal(batch.length, 1)
        assert.equal(batch[0].done.id, id)
        return batch[0].done.body.items
      }
      assert.deepEqual(await request(3n, 'tall', [wide, tall]), ['1 × 1', '1 × 2', '1 × 3'])
      assert.deepEqual(await request(4n, 'tall', [wide]), ['1 × 1', '2 × 1', '3 × 1'])
      assert.deepEqual(await request(5n, 'tall', []), [])
      const [option] = await request(6n, undefined, [wide])
      assert.equal(option.value, 'wide')
      assert.equal(option.zh, 'wide · 1920×1080 ' + (system === 'macos' ? 'pt' : 'px'))
    } finally {
      runtime.dispose()
    }
  }
})
