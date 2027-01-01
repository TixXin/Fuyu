import assert from 'node:assert/strict'
import test from 'node:test'
import { TimerV1, stringifyWire } from '@fuyu-app/plugin'
import { Services } from '../service.mjs'

test('TimerV1 carries a looping fade, explicit zero, or an unchanged legacy notice', async () => {
  const calls = []
  const services = new Services(message => calls.push(message.call), null, null, null, () => {})
  const timer = services.client(TimerV1)
  const notice = { title: 'node', sound: 'complete', volume: 0.35, fadeInMs: 20000, repeat: 0, expiresAfterMs: 1000n }
  const started = timer.after({ id: 'tea', millis: 0n, notice })
  const [call] = calls
  assert.equal(call.service, 'timer/v1')
  assert.equal(call.method, 'after')
  assert.deepEqual(JSON.parse(stringifyWire(call.body)), {
    id: 'tea', millis: 0,
    notice: { title: 'node', sound: 'complete', volume: 0.35, fadeInMs: 20000, repeat: 0, expiresAfterMs: 1000 }
  })
  services.answer('done', { id: call.id, body: null })
  await started
  const zero = timer.at({ id: 'zero', atMs: 1n, notice: { title: 'tea', sound: 'ack', volume: 0 } })
  const legacy = timer.ensure({ id: 'old', millis: 1n, notice: { title: 'tea' } })
  assert.deepEqual(calls[1].body.notice, { title: 'tea', sound: 'ack', volume: 0 })
  assert.deepEqual(calls[2].body.notice, { title: 'tea' })
  services.answer('done', { id: calls[1].id, body: null })
  services.answer('done', { id: calls[2].id, body: true })
  assert.deepEqual(await Promise.all([zero, legacy]), [null, true])
  for (const bad of [{ volume: NaN }, { volume: Infinity }, { fadeInMs: -1 }, { fadeInMs: 2 ** 32 }]) {
    await assert.rejects(timer.after({ id: 'tea', millis: 0n, notice: { ...notice, ...bad } }), { code: 'bad-params' })
  }
  assert.equal(calls.length, 3)
})
