import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const read = path => readFileSync(new URL(path, root), 'utf8')

test('清单写的是 TSX 源码，页面只引用 NSH 和自己的文件', () => {
  const { native_page: page } = JSON.parse(read('package.json')).fuyu.points.find(point => point.native_page)
  assert.match(page, /^page\/.+\.tsx$/)
  const modules = [page, 'page/fuyu.ts'].flatMap(file => [...read(file).matchAll(/from\s*["']([^"']+)["']/g)].map(([, name]) => name))
  assert.ok(modules.includes('nsh') && modules.includes('./fuyu'))
  for (const name of modules) assert.match(name, /^(nsh|nsh\/base|\.\/.+)$/)
})

test('页面发得出的消息都在 nsh.json 里', () => {
  const { entry, capabilities } = JSON.parse(read('page/nsh.json'))
  assert.equal(entry, 'main.tsx')
  const posted = [...read('page/fuyu.ts').matchAll(/host\.post\('([^']+)'/g)].map(([, name]) => name)
  assert.deepEqual([...new Set(posted)].sort(), [...capabilities.host].sort())
})

test('撕掉便签按稳定 id 删除，连点两项或重复点击同一项不会删错', () => {
  const plugin = read('src/index.ts')
  const page = read('page/main.tsx')
  assert.match(plugin, /note\.id === id/)
  assert.match(plugin, /migrateNotes/)
  assert.match(page, /remove:\s*props\.id/)
  assert.doesNotMatch(page, /\(note,\s*at\)/)

  const state = { next: 1, notes: [] }
  const add = text => state.notes.push({ id: state.next++, text })
  const remove = id => {
    const at = state.notes.findIndex(note => note.id === id)
    if (at >= 0) state.notes.splice(at, 1)
  }
  for (const text of ['A', 'B', 'C']) add(text)
  const snapshot = state.notes.map(note => ({ ...note }))
  remove(snapshot[0].id)
  remove(snapshot[0].id)
  remove(snapshot[1].id)
  assert.deepEqual(state.notes.map(note => note.text), ['C'])
})

test('原生页示例在视图内读取语言而不是在顶层缓存', () => {
  const page = read('page/main.tsx')
  assert.doesNotMatch(page, /const\s+words\s*=\s*fuyu\.look\.language/)
  assert.match(page, /const\s+words\s*=\s*\(\)\s*=>\s*fuyu\.look\.language/)
  assert.match(page, /words\(\)\.add/)
  assert.match(page, /words\(\)\.remove/)
})
