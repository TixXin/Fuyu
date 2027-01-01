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
