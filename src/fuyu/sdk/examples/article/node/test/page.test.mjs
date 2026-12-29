import assert from 'node:assert/strict'
import test from 'node:test'
import { ShellIntegrationV1, TextV1, page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import article from '../target/fuyu/article-node/plugin.mjs'

test('按 text/v1 传递原文，只有点击按钮才请求打开网址', async () => {
  const target = 'https://example.org/coast/tides'
  const opened = []
  const host = fake(article).serve(ShellIntegrationV1, { open: request => { opened.push(request) } }).start()
  const [call] = host.calls()
  assert.equal(call.service, TextV1.name)
  assert.equal(call.method, 'html')
  assert.equal(call.body.baseUrl, 'https://example.org/coast/letters/today')
  assert.ok(call.body.html.includes('../tides'))
  assert.equal(Object.hasOwn(call.body, 'plain'), false)
  host.reply(call.id, {
    blocks: [
      { kind: 'heading', text: '标题', links: [] },
      { kind: 'paragraph', text: '[文字](https://example.org/) 查看潮汐表',
        links: [{ label: 'broken' }, { label: '潮汐表', url: target }] },
      null,
      { kind: 'list-item', text: '北风', links: [] },
      { kind: 'list-item', text: '小浪', links: [] }
    ],
    truncated: true
  })
  await host.settle()
  const nodes = host.render().stack.children
  assert.ok(nodes.some(n => n.text?.bold && n.text.spans[0].text === '标题'))
  assert.ok(nodes.some(n => n.text?.spans[0].text.startsWith('[文字]')))
  assert.ok(nodes.some(n => n.list?.total === 2))
  assert.ok(host.texts().includes('只显示了部分正文'))
  assert.deepEqual(opened, [])
  host.click(page(), '潮汐表')
  await host.settle()
  assert.deepEqual(opened, [{ target }])
  host.stop()
})

test('空正文和老宿主显示不同内容', async () => {
  const empty = fake(article).serve(TextV1, { html: () => ({ blocks: [], truncated: false }) }).start()
  await empty.settle()
  assert.deepEqual(empty.texts(), ['没有可显示的正文'])
  empty.stop()
  const previous = fake(article).serve(TextV1, {}).start()
  await previous.settle()
  const fallback = previous.render().text
  assert.ok(fallback.spans[0].text.includes('风与潮 · Wind & tide'))
  assert.ok(fallback.spans.every(span => !span.link))
  assert.deepEqual(previous.calls(), [])
  previous.stop()
})
