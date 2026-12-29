import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import {
  CommandsV1, DbV1, HistoryV1, HttpServerV1, IslandV1, ProcessV1, BlobV1,
  definePlugin, readSettings, view, stringifyWire
} from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const plugin = start => definePlugin({
  initial: () => ({}),
  view: () => view.text(''),
  act() {},
  start
})

test('the object entry for the Node host preserves SQL real identity alongside i64', () => {
  let row
  const app = plugin((_, cx) => {
    cx.provide(DbV1, {
      query(request, context) {
        row = request.params
        context.part({ columns: ['i', 'f', 'min', 'max'], rows: [row] })
      }
    })
  })
  app.turn([{ start: { id: 1, protocol: 1, settings: {}, locale: 'en', utc_offset_min: 0, data_dir: '' } }])
  const params = [1, { f: '1e0' }, -9223372036854775808n, 9223372036854775807n]
  const batch = app.turn([{ call: {
    id: 2, service: 'db/v1', method: 'query', caller: [], body: { db: 1, sql: 'select ?', params }
  } }])
  assert.deepEqual(row, [1n, 1, -9223372036854775808n, 9223372036854775807n])
  assert.equal(stringifyWire(batch[0].part.body.rows[0]), '[1,{"f":"1e0"},-9223372036854775808,9223372036854775807]')
})

test('generated split contracts join complete answers and reject missing pieces', async () => {
  let process, requests, missing
  const host = fake(plugin((_, cx) => {
    process = cx.service(ProcessV1).methods.run({ program: 'example' })
    requests = cx.service(HttpServerV1).methods.pending()
    missing = cx.service(HttpServerV1).methods.pending()
  })).start()
  assert.equal(host.calls()[0].budget_ms, 3600000)
  host.part(1n, { stdout: 'one', stderr: '', code: 0, truncated: false })
  host.part(1n, { stdout: 'two', stderr: '!', code: 0, truncated: true })
  host.reply(1n, 2)
  host.part(2n, [{ id: 5 }])
  host.part(2n, [{ id: 6 }])
  host.reply(2n, 2)
  host.part(3n, [{ id: 7 }])
  host.reply(3n, 2)
  await assert.rejects(missing, { code: 'bad-result' })
  assert.deepEqual(await process, { stdout: 'onetwo', stderr: '!', code: 0, truncated: true })
  assert.deepEqual(await requests, [{ id: 5n }, { id: 6n }])
})

test('owned blobs are released exactly once even when inline data is too large', async () => {
  const seen = []
  let work
  const host = fake(plugin((_, cx) => {
    work = cx.blobs.withOwned([7n, 8n, 7n], () => cx.blobs.read({ inline: new Uint8Array(2) }, { limit: 1n }))
  })).serve(BlobV1, { release({ id }) { seen.push(id); return true } }).start()
  await assert.rejects(work, { code: 'too-large' })
  assert.deepEqual(seen, [7n, 8n])
  assert.deepEqual(host.problems, [])
})

test('permission details survive a service failure', async () => {
  let answer
  fake(plugin((_, cx) => { answer = cx.service(CommandsV1).methods.list() }))
    .serve(CommandsV1, { list() { throw Object.assign(Error('denied'), { code: 'os-permission', permission: 'screen' }) } })
    .start()
  await assert.rejects(answer, { code: 'os-permission', permission: 'screen', message: 'denied' })
})

test('the capability table names callable services in both runtimes', () => {
  const guide = readFileSync(new URL('../../GUIDE.md', import.meta.url), 'utf8')
  const rows = guide.split(/\r?\n/).filter(line => line.startsWith('| ')).map(line => line.split('|').slice(1, -1).map(v => v.trim()))
  for (const [contract, method] of [[IslandV1, 'open'], [CommandsV1, 'run'], [ProcessV1, 'run'], [HistoryV1, 'get_part']]) {
    const row = rows.find(([name]) => name === '\x60' + contract.name + '\x60')
    assert.ok(row, contract.name)
    assert.equal(typeof contract.methods[method]?.budget_ms, 'number')
    assert.deepEqual(row.slice(1, 3), ['支持', '支持'])
    assert.ok(row[3].includes('0.1.0'))
    assert.ok(row[4].includes('\x60' + method + '\x60'))
  }
})

test('typed settings keep zero and convert numeric strings only for numeric fields', () => {
  const fields = [
    { key: 'months', kind: 'choice', default: 3 },
    { key: 'enabled', kind: 'toggle', default: true },
    { key: 'unit', kind: 'select', default: '24' }
  ]
  assert.deepEqual(readSettings({ settings: { months: ' 0 ', enabled: false, unit: 12 } }, fields),
    { months: 0, enabled: false, unit: '12' })
  assert.equal(readSettings({ settings: {} }, fields).months, 3)
  assert.throws(() => readSettings({ settings: { months: '' } }, fields), { code: 'bad-params' })
  assert.throws(() => readSettings({ settings: {} }, [{ key: 'days', kind: 'number' }]), { code: 'not-found' })
})
