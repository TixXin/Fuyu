import assert from 'node:assert/strict'
import test from 'node:test'
import { AudioRecordV1, AudioV1 } from '@fuyu-app/plugin'
import { decode, encode } from '../codec.mjs'

test('AudioV1 play accepts an optional fade on one sound', () => {
  const { input } = AudioV1.methods.play
  const plain = { id: 'tea', path: 'fuyu:complete' }
  const rising = { ...plain, volume: 0.35, fadeInMs: 20000, looping: true }
  assert.deepEqual(encode(input, plain), plain)
  assert.deepEqual(encode(input, rising), rising)
  assert.throws(() => encode(input, { ...rising, volume: NaN }), TypeError)
  assert.throws(() => encode(input, { ...rising, fadeInMs: 1.5 }), TypeError)
})

test('AudioRecordV1 encodes requests and decodes level and ended payloads', () => {
  assert.equal(AudioRecordV1.name, 'audio-record/v1')
  assert.deepEqual(encode(AudioRecordV1.methods.start.input, {}), {})
  assert.deepEqual(encode(AudioRecordV1.methods.start.input, { maxSeconds: 120 }), { maxSeconds: 120 })
  assert.deepEqual(encode(AudioRecordV1.methods.stop.input, { id: 3n }), { id: 3n })
  assert.deepEqual(encode(AudioRecordV1.methods.cancel.input, { id: 3n }), { id: 3n })
  assert.deepEqual(
    decode(AudioRecordV1.states.level.output, { id: 3n, level: 0.4, peak: 0.8, elapsedMs: 500n }),
    { id: 3n, level: 0.4, peak: 0.8, elapsedMs: 500n }
  )
  assert.equal(decode(AudioRecordV1.states.level.output, null), null)
  assert.equal(
    decode(AudioRecordV1.events.ended.output, { id: 3n, reason: 'future-reason' }).reason,
    'unknown'
  )
})
