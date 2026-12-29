import assert from 'node:assert/strict'
import test from 'node:test'
import { CommandsV1, page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import toolbar from '../target/fuyu/node-bar/plugin.mjs'

test('工具条按双键调用，旧清单和迟到的答复不会留下按钮', async () => {
  const slot = { owner: '@demo/node-bar', name: 'toolbar', version: 1 }
  const rustCommand = { plugin: '@demo/rust-counter', pluginTitle: 'Rust', id: 'add', title: 'Add' }
  const items = [
    { ...rustCommand, actionSlots: [{ name: 'broken' }, slot] },
    { ...rustCommand, plugin: '@demo/node-counter', pluginTitle: 'Node', actionSlots: [slot] },
    { ...rustCommand, plugin: '@other/version', actionSlots: [{ ...slot, version: 2 }] },
    { ...rustCommand, plugin: '@other/bar', actionSlots: [{ ...slot, owner: '@demo/rust-bar' }] }
  ]
  const host = fake(toolbar).locale('en').start()
  const first = host.calls()[0]
  assert.equal(first.service, 'commands/v1')
  assert.equal(first.method, 'list')
  host.reply(first.id, items)
  await host.settle()
  assert.deepEqual(host.texts(), ['Rust · Add', 'Node · Add', 'Refresh'])
  host.click(page(), 'Rust · Add')
  host.reply(host.calls()[0].id, items)
  await host.settle()
  const run = host.calls()[0]
  assert.equal(run.method, 'run')
  assert.deepEqual(run.body, { plugin: '@demo/rust-counter', id: 'add' })
  host.reply(run.id, null)
  await host.settle()
  host.click(page(), 'Node · Add')
  const pending = host.calls()[0]
  assert.equal(host.emit(CommandsV1.events.changed, null), 1)
  const current = host.calls().find(call => call.id !== pending.id)
  host.reply(current.id, [rustCommand])
  await host.settle()
  host.reply(pending.id, items)
  await host.settle()
  assert.deepEqual(host.texts(), ['No actions available', 'Refresh'])
  assert.deepEqual(host.calls(), [])
  assert.deepEqual(host.problems, [])
  host.stop()
})
