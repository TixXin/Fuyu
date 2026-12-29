import assert from 'node:assert/strict'
import test from 'node:test'
import { action, definePlugin, points, surface, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const a = surface(points.Widget, 'apps', 'desktop/1')
const b = surface(points.Widget, 'apps', 'desktop/2')
const row = id => ({ id, title: [{ text: id }] })

function start(t) {
  const seen = []
  const host = fake(definePlugin({
    initial: () => ({}),
    view(_, current) {
      const files = { takes: true, on_files: action('files') }
      const apps = [row('editor')]
      if (current.instance === a.instance) apps.push(row('photos'))
      const field = { key: 'editor', title: '编辑器', control: { list: { items: [], max: 10 } } }
      return view.column([
        view.list({ ...files, id: 'pinned', total: apps.length, rows: apps }),
        view.list({ ...files, id: 'running', total: 1, rows: [row('editor')], cells: { columns: { count: 2 } } }),
        view.list({ ...files, id: 'paged', total: 1 }),
        view.list({ ...files, id: 'empty', total: 0 }),
        view.list({ ...files, takes: false, id: 'off', total: 1, rows: [row('editor')] }),
        view.list({ takes: true, id: 'silent', total: 1, rows: [row('editor')] }),
        view.list({ ...files, id: 'unnamed', total: 1, rows: [{ id: '', title: [{ text: '没有行号' }] }] }),
        view.form({ sections: [{ rows: [field] }], on: action('form') })
      ])
    },
    rows() { return [row('later')] },
    act(_, name, cx) {
      seen.push([name, cx.surface, cx.list, cx.row, cx.value])
      if (name === 'form') cx.post('posted')
    }
  })).start()
  t.after(() => {
    host.stop()
    assert.deepEqual(host.problems, [])
  })
  return { host, seen }
}

test('列表和宫格独立定位，保留实例和路径，普通表单和后续动作没有列表', t => {
  const { host, seen } = start(t)
  const windows = Object.freeze(['D:\\z.txt', 'D:\\甲 图.png', 'D:\\a.txt', 'D:\\z.txt'])
  const mac = Object.freeze(['/tmp/z.txt', '/tmp/a.txt', '/tmp/z.txt'])
  host.dropFilesOn(a, 'pinned', 'editor', windows)
  host.dropFilesOn(a, 'running', 'editor', mac)
  host.dropFilesOn(b, 'running', 'editor', windows)
  host.dropFiles(b, 'running', mac)
  host.dropFiles(a, 'empty', windows)
  host.fill(a, 'editor', mac)
  assert.deepEqual(seen, [
    ['files', a, 'pinned', 'editor', windows],
    ['files', a, 'running', 'editor', mac],
    ['files', b, 'running', 'editor', windows],
    ['files', b, 'running', undefined, mac],
    ['files', a, 'empty', undefined, windows],
    ['form', a, undefined, 'editor', mac],
    ['posted', undefined, undefined, undefined, undefined]
  ])
})

test('目标无效时不分发，不借用别的列表、实例或分页的行', t => {
  const { host, seen } = start(t)
  const paths = ['/tmp/z.txt']
  host.dropFilesOn(a, 'pinned', 'photos', paths)
  assert.equal(host.rows(a, 'paged', 0, 1)[0].id, 'later')
  for (const [s, list, id] of [
    [a, 'missing', 'editor'], [a, 'running', 'photos'], [b, 'pinned', 'photos'],
    [a, 'paged', 'later'], [a, 'empty', 'editor'], [a, 'off', 'editor'], [a, 'silent', 'editor'],
    [a, 'unnamed', ''], [a, 'pinned', undefined], [a, 'pinned', null]
  ]) {
    assert.throws(() => host.dropFilesOn(s, list, id, paths))
  }
  assert.throws(() => host.dropFiles(a, 'missing', paths))
  assert.throws(() => host.dropFiles(a, 'off', paths))
  assert.throws(() => host.dropFilesOn(a, 'pinned', 'editor', [...paths, false]))
  assert.deepEqual(seen, [['files', a, 'pinned', 'photos', paths]])
})

test('双击一行先发 on 再发 on_double，没有双击动作的行会抛错', t => {
  const seen = []
  const host = fake(definePlugin({
    initial: () => ({}),
    view: () => view.list({
      id: 'files', total: 2, rows: [
        { id: 'a', title: [{ text: 'a' }], on: action('tick'), on_double: action('open') },
        { id: 'b', title: [{ text: 'b' }] }
      ]
    }),
    act(_, name, cx) { seen.push([name, cx.row]) }
  })).start()
  t.after(() => host.stop())
  host.doubleTap(a, 'a')
  assert.deepEqual(seen, [['tick', 'a'], ['open', 'a']])
  assert.throws(() => host.doubleTap(a, 'b'), /no double action/)
})
