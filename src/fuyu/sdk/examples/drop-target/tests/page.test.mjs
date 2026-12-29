import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { createRuntime, points, protocol, surface } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import dock from '../target/fuyu/drop-target/plugin.mjs'

test('两个宫格直接接收和 Rust 示例相同的消息', async () => {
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
    const running = '正在运行 · 编辑器 · 3 个文件'
    const expected = [
      ['dock', 'editor', ['C:/z.txt', 'C:/甲 图.png', 'C:/z.txt'], '固定 · 编辑器 · 3 个文件'],
      ['dock', 'photos', ['/tmp/z.txt', '/tmp/甲 图.png', '/tmp/z.txt'], '固定 · 相册 · 3 个文件'],
      ['dock', undefined, ['/tmp/z.txt'], '固定 · 无目标 · 1 个文件'],
      ['running', 'editor', ['D:\\z.txt', 'D:\\a.txt', 'D:\\z.txt'], running],
      ['missing', 'editor', ['/tmp/a.txt'], running],
      [undefined, 'editor', ['/tmp/a.txt'], running],
      ['running', '', ['/tmp/a.txt'], running],
      ['running', 'photos', ['/tmp/a.txt'], running],
      ['dock', 'editor', ['/tmp/a.txt', false], running],
      ['running', null, ['/tmp/a.txt'], '正在运行 · 无目标 · 1 个文件']
    ]
    assert.equal(drops.length, expected.length)
    for (const [i, message] of drops.entries()) {
      const [list, row, paths, label] = expected[i]
      const render = { id: 12n, surface: message.act.surface, frame: { width: 560, height: 200, dark: false } }
      const replies = runtime.turn([message, { render }])
      assert.deepEqual(received.splice(0), [[list, row, paths]])
      const [{ stack }, { text }] = replies.find(reply => reply.done?.id === 12n).done.body.stack.children
      const grids = stack.children.map(group => group.stack.children[0].list)
      assert.deepEqual(grids.map(grid => [grid.id, grid.rows.map(item => item.id)]), [
        ['dock', ['editor', 'photos']], ['running', ['editor']]
      ])
      for (const grid of grids) {
        assert.ok(grid.cells)
        assert.equal(grid.takes, true)
        assert.equal(grid.on_files, message.act.act.action)
      }
      assert.equal(text.spans[0].text, label)
    }
  } finally {
    runtime.dispose()
  }
})

test('同一个编辑器可以在两个宫格分别收文件', t => {
  const host = fake(dock).start()
  t.after(() => host.stop())
  const bar = surface(points.Window, 'bar')
  const paths = ['/tmp/z.txt', '/tmp/a.txt']
  host.dropFilesOn(bar, 'dock', 'editor', paths)
  assert.ok(host.texts(bar).includes('固定 · 编辑器 · 2 个文件'))
  host.dropFilesOn(bar, 'running', 'editor', paths)
  assert.ok(host.texts(bar).includes('正在运行 · 编辑器 · 2 个文件'))
  host.dropFiles(bar, 'running', paths)
  assert.ok(host.texts(bar).includes('正在运行 · 无目标 · 2 个文件'))
})
