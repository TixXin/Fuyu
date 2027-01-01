import assert from 'node:assert/strict'
import { readFileSync, existsSync } from 'node:fs'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const manifest = JSON.parse(readFileSync(new URL('package.json', root), 'utf8')).fuyu

test('清单里的网页在包里，页面引用的文件也都在', () => {
  const { page } = manifest.points.find(point => point.page)
  const html = readFileSync(new URL(page, root), 'utf8')
  const links = [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map(([, link]) => link)
  assert.ok(links.length)
  for (const link of links) assert.ok(existsSync(new URL(link, new URL(page, root))), link)
})

test('页面不从外网载入东西', () => {
  for (const file of ['index.html', 'page.css', 'page.js']) {
    assert.doesNotMatch(readFileSync(new URL('assets/page/' + file, root), 'utf8'), /https?:\/\//)
  }
})
