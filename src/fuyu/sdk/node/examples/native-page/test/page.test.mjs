import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const manifest = JSON.parse(readFileSync(new URL('package.json', root), 'utf8')).fuyu

test('清单里的脚本在包里，只引用 NSH 自己的模块', () => {
  const { native_page: page } = manifest.points.find(point => point.native_page)
  const script = readFileSync(new URL(page, root), 'utf8')
  const modules = [...script.matchAll(/from\s*["']([^"']+)["']/g)].map(([, name]) => name)
  assert.ok(modules.length)
  for (const name of modules) assert.match(name, /^nsh([:/]|$)/)
  assert.doesNotMatch(script, /https?:\/\//)
})
