import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { FsV1, page, TRANSFER_MAX_BYTES } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import plugin from '../src/index.ts'

const sample = readFileSync(new URL('../../sample.json', import.meta.url))
const back = readFileSync(new URL('../../return.json', import.meta.url))
const local = 'list-v1.json'

function open(files, system, failWrite = false) {
  return fake(plugin).system(system).at(42n).serve(FsV1, {
    read({ path, length }) {
      if (!files.has(path)) throw Object.assign(Error('missing'), { code: 'not-found' })
      const data = files.get(path)
      return { content: { bytes: data.subarray(0, Number(length)) }, size: BigInt(data.length) }
    },
    write({ path, content }) {
      if (failWrite) throw Error('write failed')
      files.set(path, content.bytes)
    },
    rename({ from, to, replace }) {
      if (!files.has(from) || (!replace && files.has(to))) throw Error('cannot rename')
      files.set(to, files.get(from))
      files.delete(from)
    }
  }).start()
}

test('两个系统上选文件只预览，取消不写，确认保存预览时那一份', async () => {
  for (const [system, picked, folder, path] of [
    ['windows', 'C:\\共享 空间\\清单.json', 'C:\\共享 空间', 'C:/共享 空间'],
    ['macos', '/共享 空间/清单.json', '/共享 空间/', '/共享 空间']
  ]) {
    const input = path + '/清单.json', output = path + '/todos-42.json'
    const files = new Map([[input, readFileSync(new URL('../../bad-version.json', import.meta.url))]])
    const app = open(files, system)
    await app.settle()
    app.fill(page(), 'file', '')
    app.fill(page(), 'file', picked)
    await app.settle()
    assert.ok(app.texts().includes('version'))
    files.set(input, new Uint8Array(TRANSFER_MAX_BYTES + 1))
    app.fill(page(), 'file', picked)
    await app.settle()
    assert.ok(app.texts().includes('large'))
    files.set(input, sample)
    app.fill(page(), 'file', picked)
    await app.settle()
    app.click(page(), 'cancel')
    assert.equal(files.has(local), false)
    app.fill(page(), 'file', picked)
    await app.settle()
    assert.equal(files.has(local), false)
    files.set(input, back)
    app.click(page(), 'confirm')
    await app.settle()
    assert.equal(files.get(input), back)
    assert.equal(JSON.parse(new TextDecoder().decode(files.get(local))).records.length, 2)
    app.stop()
    const reopened = open(files, system)
    await reopened.settle()
    reopened.fill(page(), 'folder', folder)
    await reopened.settle()
    const file = JSON.parse(new TextDecoder().decode(files.get(output)))
    assert.equal(file.source, '@cedar/node-list')
    assert.deepEqual(file.records, JSON.parse(sample.toString()).records)
    files.set(output, back)
    reopened.fill(page(), 'folder', folder)
    await reopened.settle()
    assert.equal(files.get(output), back)
    assert.ok(reopened.texts().includes('failed'))
    assert.deepEqual(reopened.problems, [])
    reopened.stop()
  }
})

test('未确认写入时保留旧清单，重新读取前不报成功', async () => {
  const files = new Map([[local, sample], ['/交接.json', back]])
  const app = open(files, 'macos', true)
  await app.settle()
  app.fill(page(), 'file', '/交接.json')
  await app.settle()
  app.click(page(), 'confirm')
  await app.settle()
  assert.equal(files.get(local), sample)
  assert.ok(app.texts().includes('blocked'))
  assert.ok(!app.texts().includes('saved'))
  app.click(page(), 'retry')
  await app.settle()
  assert.ok(app.texts().includes('整理书架'))
  app.stop()
})
