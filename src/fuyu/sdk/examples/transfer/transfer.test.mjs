import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import {
  decodeTransfer, encodeTransfer, previewTransfer, TRANSFER_MAX_BYTES, TRANSFER_MAX_RECORDS
} from '../../node/index.mjs'

const list = { service: 'todos/v1', dataVersion: 1, fields: { title: 'text', completed: 'boolean' } }
const fixture = name => readFileSync(new URL(name, import.meta.url))
const sample = fixture('sample.json')
const back = fixture('return.json')
const json = text => new TextEncoder().encode(text)
const pack = value => json(JSON.stringify(value))

test('两位作者保留大编号、中文键和勾选状态，重复导入没有新增', () => {
  const local = []
  const first = previewTransfer(sample, [list], local)
  assert.deepEqual(local, [])
  assert.equal(first.source, '@birch/rust-list')
  assert.equal(first.newCount, 2)
  assert.equal(first.additions[0].key, '9007199254740993')
  assert.deepEqual(first.additions[1], { key: '花园-2', body: { title: '给绿植浇水', completed: true } })
  local.push(...first.additions)
  const plan = previewTransfer(back, [list], local)
  assert.equal(plan.source, '@cedar/node-list')
  assert.deepEqual([plan.newCount, plan.unchanged, plan.conflicts], [1, 2, []])
  local.push(...plan.additions)
  const encoded = encodeTransfer(list, '@cedar/node-list', local)
  assert.deepEqual(JSON.parse(new TextDecoder().decode(encoded)), JSON.parse(back.toString()))
  const again = previewTransfer(encoded, [list], local)
  assert.equal(again.unchanged, 3)
  assert.deepEqual(again.additions, [])
})

test('只要一条冲突就不给出可写入的记录', () => {
  const local = decodeTransfer(sample, [list]).records
  const before = structuredClone(local)
  const plan = previewTransfer(fixture('conflict.json'), [list], local)
  assert.deepEqual([plan.newCount, plan.unchanged, plan.conflicts], [1, 0, ['9007199254740993']])
  assert.deepEqual(plan.additions, [])
  assert.deepEqual(local, before)
  const duplicate = [local[0], local[0]]
  assert.throws(() => previewTransfer(sample, [list], duplicate))
  assert.throws(() => encodeTransfer(list, '@a/list', duplicate))
})

test('格式、服务和数据版本必须全部匹配', () => {
  const future = fixture('bad-version.json')
  assert.throws(() => decodeTransfer(future, [list]), { code: 'unsupported' })
  assert.equal(decodeTransfer(future, [list, { ...list, dataVersion: 2 }]).dataVersion, 2)
  assert.throws(() => decodeTransfer(sample, [{ ...list, service: 'todos/v2' }]))
  assert.throws(() => decodeTransfer(sample, [list, list]))
  const file = JSON.parse(sample.toString())
  for (const key of ['format', 'service', 'dataVersion', 'source', 'records']) {
    const missing = { ...file }
    delete missing[key]
    assert.throws(() => decodeTransfer(pack(missing), [list]))
  }
  assert.throws(() => decodeTransfer(pack({ ...file, format: 2 }), [list]), { code: 'unsupported' })
})

test('最后一条出错也整批拒绝，转义过的重复字段也算重复', () => {
  const header = '{"format":1,"service":"todos/v1","dataVersion":1,"source":"@a/list","records":['
  const first = '{"key":"existing","body":{"title":"A","completed":false}}'
  for (const row of JSON.parse(fixture('invalid-records.json').toString())) {
    const input = json(header + first + ',' + row + ']}')
    assert.throws(() => previewTransfer(input, [list], []), { code: 'bad-params' }, row)
  }
  assert.throws(() => decodeTransfer(json(header + '],"sour\\u0063e":"@b/list"}'), [list]))
  const extra = { key: 'a', body: { title: 'A', completed: false, other: 1 } }
  assert.throws(() => encodeTransfer(list, '@a/list', [extra]))
})

test('拒绝会被取整的数字，包括解析后看似整数的小数', () => {
  const schema = { service: 'counts/v1', dataVersion: 1, fields: { n: 'integer' } }
  for (const n of [Number.MIN_SAFE_INTEGER, 0, Number.MAX_SAFE_INTEGER]) {
    const records = [{ key: 'a', body: { n } }]
    const bytes = encodeTransfer(schema, '@a/counts', records)
    assert.deepEqual(decodeTransfer(bytes, [schema]).records, records)
  }
  const file = '{"format":1,"service":"counts/v1","dataVersion":1,"source":"@a/counts","records":[{"key":"a","body":{"n":N}}]}'
  for (const token of ['1e0', '1.00000000000000001', '-0', '9007199254740992', '-9007199254740993']) {
    assert.throws(() => decodeTransfer(json(file.replace('N', token)), [schema]), { code: 'bad-params' })
  }
  for (const n of [NaN, -0, Infinity, 9007199254740993n, 9007199254740992]) {
    assert.throws(() => encodeTransfer(schema, '@a/counts', [{ key: 'a', body: { n } }]))
  }
})

test('按字节和条数限长，拒绝坏编码和多余内容', () => {
  const bytes = new Uint8Array(TRANSFER_MAX_BYTES + 1).fill(32)
  bytes.set(sample)
  assert.equal(decodeTransfer(bytes.subarray(0, -1), [list]).records.length, 2)
  assert.throws(() => decodeTransfer(bytes, [list]), { code: 'too-large' })
  for (const suffix of [0xff, 123]) assert.throws(() => decodeTransfer(Uint8Array.of(...sample, suffix), [list]))
  const file = JSON.parse(sample.toString())
  file.records = Array(TRANSFER_MAX_RECORDS + 1).fill(null)
  assert.throws(() => decodeTransfer(pack(file), [list]), { code: 'too-large' })
  const item = { key: 'a', body: { title: '花'.repeat(1366), completed: true } }
  assert.throws(() => encodeTransfer(list, '@a/list', [item]))
})
