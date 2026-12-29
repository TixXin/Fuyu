import assert from 'node:assert/strict'
import test from 'node:test'
import { definePlugin, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const host = () => fake(definePlugin({
  initial: () => ({}),
  view: () => view.text('ok'),
  act() {},
  command(_, name, cx) {
    if (name === 'upper') cx.answer(Promise.resolve(cx.value.text.toUpperCase()))
    if (name === 'broken') cx.answer(Promise.reject(new Error('no')))
  }
})).start()

test('a command answers with text once its work is done', async () => {
  assert.equal(await host().commandAnswer('upper', { text: 'abc' }), 'ABC')
})

test('a failed answer reaches the caller and a silent command answers nothing', async () => {
  await assert.rejects(host().commandAnswer('broken', { text: 'abc' }))
  assert.equal(await host().commandAnswer('silent', { text: 'abc' }), null)
})
