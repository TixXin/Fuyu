import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { createRuntime, protocol } from '@fuyu/plugin'
import dock from '../target/fuyu/drop-target/plugin.mjs'

test('the dock receives the same targets and paths as the Rust example', async () => {
  const drops = JSON.parse(await readFile(new URL('./drops.json', import.meta.url), 'utf8'))
  const received = []
  const runtime = createRuntime({
    ...dock,
    act(state, action, cx) {
      received.push([cx.list, cx.row, cx.value])
      dock.act(state, action, cx)
    }
  })
  try {
    runtime.turn([{ start: { id: 1n, protocol, settings: {}, locale: 'zh-CN', utc_offset_min: 0, data_dir: '' } }])
    const expected = [
      ['editor', ['C:/z.txt', 'C:/甲 图.png', 'C:/z.txt'], '编辑器 · 3 个文件'],
      ['photos', ['/tmp/z.txt', '/tmp/甲 图.png', '/tmp/z.txt'], '相册 · 3 个文件'],
      [undefined, ['/tmp/z.txt'], '无目标 · 1 个文件']
    ]
    assert.equal(drops.length, expected.length)
    for (const [i, message] of drops.entries()) {
      const [row, paths, label] = expected[i]
      const render = { id: 5n, surface: message.act.surface, frame: { width: 360, height: 160, dark: false } }
      const replies = runtime.turn([message, { render }])
      assert.deepEqual(received.splice(0), [['dock', row, paths]])
      const [{ list }, { text }] = replies.find(reply => reply.done?.id === 5n).done.body.stack.children
      assert.equal(list.id, 'dock')
      assert.equal(list.takes, true)
      assert.equal(list.on_files, message.act.act.action)
      assert.deepEqual(list.rows.map(item => item.id), ['editor', 'photos'])
      assert.equal(text.spans[0].text, label)
    }
  } finally {
    runtime.dispose()
  }
})
