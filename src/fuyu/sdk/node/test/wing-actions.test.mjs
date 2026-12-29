import assert from 'node:assert/strict'
import test from 'node:test'
import { definePlugin, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const plugin = definePlugin({
  initial: () => ({ heard: null }),
  view: () => view.text(''),
  act: () => {},
  command: (state, command, cx) => {
    if (command === 'add') cx.wingAction('script', { name: 'Script', command: 'run' })
    if (command === 'drop') cx.removeWingAction('script')
    if (command === 'run') state.heard = cx.value
  }
})

test('a wing button can be added without a manifest point, pressed with its side, and removed', () => {
  const host = fake(plugin).manifest({ points: [] }).start()
  host.command('add')
  assert.equal(host.wingAction('script').command, 'run')
  host.pressWing('script', 'left')
  assert.deepEqual(host.plugin().heard, { edge: 'left', id: 'script' })
  host.command('drop')
  assert.equal(host.wingAction('script'), undefined)
  assert.throws(() => host.pressWing('script', 'left'))
})
