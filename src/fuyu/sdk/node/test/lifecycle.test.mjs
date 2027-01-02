import assert from 'node:assert/strict'
import test from 'node:test'
import { TimerV1, definePlugin, view } from '@fuyu-app/plugin'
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
