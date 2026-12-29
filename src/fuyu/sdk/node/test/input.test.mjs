import assert from 'node:assert/strict'
import test from 'node:test'
import { KeyboardV1, PasteV1, action, definePlugin, page, view } from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

test('keyboard/v1 and paste/v1 send window ids and camelCase options and hear every outcome', async () => {
  const outcomes = []
  const host = new Fake(definePlugin({
    initial: () => ({}),
    view: () => view.text(''),
    act(_, act, cx) {
      if (act !== 'send') return
      const keyboard = cx.service(KeyboardV1)
      const paste = cx.service(PasteV1)
      cx.run(keyboard.type_text({ text: 'hello', enter: true }), () => { outcomes.push('typed') })
      cx.run(keyboard.key_tap({ key: 'Enter', modifiers: ['meta', 'shift'] }), () => { outcomes.push('tapped') })
      cx.run(paste.paste_to({ window: 42n, text: 'ship it', submit: 'command-enter' }), out => { outcomes.push(out) })
      cx.run(paste.send_key({ window: 42n }), out => { outcomes.push(out) })
    }
  })).start()
  host.send({ act: { seq: 3n, surface: page(), act: { action: action('send') } } })
  const calls = host.calls()
  assert.deepEqual(calls.map(c => [c.service, c.method, c.body]), [
    ['keyboard/v1', 'type_text', { text: 'hello', enter: true }],
    ['keyboard/v1', 'key_tap', { key: 'Enter', modifiers: ['meta', 'shift'] }],
    ['paste/v1', 'paste_to', { window: 42n, text: 'ship it', submit: 'command-enter' }],
    ['paste/v1', 'send_key', { window: 42n }]
  ])
  host.reply(calls[0].id, null)
  host.reply(calls[1].id, null)
  host.reply(calls[2].id, 'protected')
  host.reply(calls[3].id, 'no-target')
  await host.settle()
  assert.deepEqual(outcomes, ['typed', 'tapped', 'protected', 'no-target'])
})
