import assert from 'node:assert/strict'
import test from 'node:test'
import { definePlugin, TimerV1, view } from '../../../index.mjs'
import { fake } from '../../../fake.mjs'

const from = 9007199254740993n
const to = 18446744073709551615n
const missed = watch => ({ gap: { watch, from, to } })
const failure = { code: 'peer-gone', message: 'offline' }
const problem = (watch, retrying) => ({ 'watch-failed': { watch, failure, retrying } })
const plugin = {
  initial: () => null,
  view: () => view.text('clock'),
  act() {}
}

test('先通知对应订阅，再通知全局，返回的动作只处理一次', () => {
  const seen = []
  let cancel
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) {
      cancel = cx.watch(TimerV1.events.clock, null, () => {}, undefined, gap => {
        seen.push(['local', gap])
        return 'reload'
      })
      cx.watch(TimerV1.events.clock, null, () => {})
    },
    eventsMissed(_, watch, first, last) { seen.push(['global', watch, first, last]) },
    act(_, action) { seen.push(action) }
  })).start()
  const [a, b] = host.watches()
  host.send(missed(a.id))
  host.send(missed(b.id))
  cancel()
  host.send(missed(a.id))
  host.send(problem(a.id, true))
  assert.deepEqual(seen, [
    ['local', { watch: a.id, from, to }], ['global', a.id, from, to], 'reload', ['global', b.id, from, to]
  ])
  assert.deepEqual(host.watches(), [b])
  assert.deepEqual(host.problems, [])
  host.stop()
})

test('只有无人处理的缺口才告警，重连保留订阅，最终失败后不接收迟到消息', () => {
  const seen = []
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) {
      cx.watch(TimerV1.events.clock, null, () => 'signal', (error, meta) => {
        seen.push([error.code, meta.retrying])
      }, ({ watch }) => { seen.push(watch) })
      cx.watch(TimerV1.events.clock, null, () => {})
    },
    act(_, action) { seen.push(action) }
  })).start()
  const [a, b] = host.watches()
  host.send(problem(a.id, true))
  host.send(missed(a.id))
  host.send(missed(b.id))
  host.send(problem(a.id, false))
  host.send(missed(a.id))
  host.send(problem(a.id, false))
  host.send({ signal: { watch: a.id, seq: 5n, body: {} } })
  host.fail(b.id, failure.code, failure.message)
  host.send(missed(b.id))
  assert.deepEqual(seen, [['peer-gone', true], a.id, ['peer-gone', false]])
  assert.deepEqual(host.watches(), [])
  assert.deepEqual(host.problems.map(p => p.code), ['gap', 'peer-gone'])
  host.stop()
})

test('单个缺口回调抛错也不会吞掉旧插件的通知', () => {
  const seen = []
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) {
      cx.watch(TimerV1.events.clock, null, () => {}, undefined, () => { throw Error('broken handler') })
    },
    eventsMissed(_, watch) { seen.push(watch) }
  })).start()
  const [{ id }] = host.watches()
  host.send(missed(id))
  assert.deepEqual(seen, [id])
  assert.deepEqual(host.problems.map(p => p.message), ['broken handler'])
  host.stop()
})
