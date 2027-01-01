import assert from 'node:assert/strict'
import test from 'node:test'
import { AudioV1 } from '@fuyu-app/plugin'
import { encode } from '../codec.mjs'

test('AudioV1 play accepts an optional fade on one sound', () => {
  const { input } = AudioV1.methods.play
  const plain = { id: 'tea', path: 'fuyu:complete' }
  const rising = { ...plain, volume: 0.35, fadeInMs: 20000, looping: true }
  assert.deepEqual(encode(input, plain), plain)
  assert.deepEqual(encode(input, rising), rising)
  assert.throws(() => encode(input, { ...rising, volume: NaN }), TypeError)
  assert.throws(() => encode(input, { ...rising, fadeInMs: 1.5 }), TypeError)
})
