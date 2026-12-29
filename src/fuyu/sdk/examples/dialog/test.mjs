import assert from 'node:assert/strict'
import { test } from 'node:test'
import { DialogV1, page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import plugin from './src/index.ts'

const zh = {
  files: '选文件', folder: '选目录', save: '选保存位置', suggested: '报告 1.txt',
  selected: '已选 {count} 项', cancelled: '已取消', busy: '请先关掉上一个选择框', failed: '无法选择路径'
}

test('每次点击只发一单，取消、忙和系统失败分别处理', async () => {
  const answers = [
    ['C:/照片/甲 图.png', '//nas/共享/乙 图.png'],
    '/Users/me/归档 目录',
    '/Users/me/报告 1.txt',
    null,
    Object.assign(new Error('busy'), { code: 'busy' }),
    Object.assign(new Error('failed'), { code: 'failed' })
  ]
  function next() {
    const answer = answers.shift()
    if (answer instanceof Error) throw answer
    return answer
  }
  const host = fake(plugin, { texts: { zh, en: {} } }).serve(DialogV1, {
    open_files: next, open_folder: next, save_file: next
  }).start()
  try {
    for (const [label, method, body, status] of [
      [zh.files, 'open_files', { multiple: true }, '已选 2 项'],
      [zh.folder, 'open_folder', null, '已选 1 项'],
      [zh.save, 'save_file', { name: '报告 1.txt' }, '已选 1 项'],
      [zh.files, 'open_files', { multiple: true }, zh.cancelled],
      [zh.folder, 'open_folder', null, zh.busy],
      [zh.files, 'open_files', { multiple: true }, zh.failed]
    ]) {
      const before = host.messages.length
      host.click(page('main'), label)
      await host.settle()
      const calls = host.messages.slice(before).filter(item => item.call).map(item => item.call)
      assert.equal(calls.length, 1)
      assert.equal(calls[0].service, 'dialog/v1')
      assert.equal(calls[0].method, method)
      assert.deepEqual(calls[0].body, body)
      assert.equal(typeof calls[0].during, 'bigint')
      assert.equal(host.plugin().status, status)
    }
    assert.equal(answers.length, 0)
    assert.deepEqual(host.problems, [])
  } finally {
    host.stop()
  }
})
