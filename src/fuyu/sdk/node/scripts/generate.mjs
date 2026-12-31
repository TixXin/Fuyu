import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import { contracts, features, points, protocol, schemas } from './read-rust.mjs'

const dir = fileURLToPath(new URL('../generated/', import.meta.url))
const files = new Map()
const quote = JSON.stringify
const camel = s => s.replace(/-(\w)/g, (_, c) => c.toUpperCase())
const nameOf = id => id.split('.').slice(1).map(s => camel(s.replaceAll('_', '-'))).map(s => s[0].toUpperCase() + s.slice(1)).join('')
const group = id => id.split('.')[0]
const types = {
  String: 'string', bool: 'boolean', '()': 'null', bytes: 'Uint8Array', json: "import('../service.js').Json",
  RawValue: 'unknown', sql: 'null | bigint | number | string | Uint8Array', i64: 'bigint', u64: 'bigint'
}

function ts(t, current = '') {
  if (typeof t === 'string') {
    if (Object.hasOwn(types, t)) return types[t]
    if (/^[iuf]\d+$/.test(t)) return 'number'
    if (!Object.hasOwn(schemas, t)) throw Error('No schema: ' + t)
    return (group(t) === current ? '' : "import('./" + group(t) + ".js').") + nameOf(t)
  }
  const [kind, inner, tag] = t
  const show = type => ts(type, current)
  switch (kind) {
    case 'option': return show(inner) + ' | null'
    case 'array': case 'known': return 'Array<' + show(inner) + '>'
    case 'tuple': return '[' + t.slice(1).map(show).join(', ') + ']'
    case 'map': return 'Record<string, ' + show(inner) + '>'
    case 'union': return inner.map(show).join(' | ')
    case 'object': return '{ ' + Object.entries(inner).map(([key, value]) =>
      key === '*' ? '[key: string]: unknown' : key + ': ' + show(value)).join('; ') + ' }'
    case 'enum': return Object.entries(inner).map(([key, value]) => {
      if (tag) return '{ ' + tag + ': ' + quote(key) + ' }' + (value ? ' & ' + show(value) : '')
      return value ? '{ ' + quote(key) + ': ' + show(value) + ' }' : quote(key)
    }).join(' | ')
    default: throw Error('Unknown type: ' + kind)
  }
}

function file(path, lines) {
  if (lines.length > 400) throw Error('Split ' + path)
  files.set(path, lines.join('\n') + '\n')
}

for (const category of ['api', 'view', 'contracts', 'system']) {
  const entries = Object.entries(schemas).filter(([key]) => group(key) === category)
  file(category + '.d.ts', entries.map(([key, type]) => 'export type ' + nameOf(key) + ' = ' + ts(type, category)))
  file(category + '.mjs', ['export default {', ...entries.map(([key, type]) => '  ' + quote(key) + ': ' + quote(type) + ','), '}'])
}

const nodes = Object.fromEntries(Object.keys(schemas['view.Node'][1]).map(key => [camel(key), key]))
const constants = { points, nodes, features, protocol }
file('names.json', [quote(Object.fromEntries(Object.entries(contracts).map(([key, service]) => [key, service.name])))])
file('services.mjs', [
  ...Object.entries(constants).map(([key, value]) => 'export const ' + key + ' = ' + quote(value)),
  ...Object.entries(contracts).map(([key, value]) => 'export const ' + key + ' = ' + quote(value))
])
function members(entries, type) {
  return '{ ' + Object.entries(entries).map(([key, spec]) =>
    key + ': ' + type + '<' + ts(spec.input) + ', ' + ts(spec.output) +
    (type === 'Method' ? ', ' + spec.stream : ', ' + quote(spec.kind)) + '>' +
    (spec.split ? ' & { readonly split: ' + quote(spec.split) + ' }' : '')
  ).join('; ') + ' }'
}
file('services.d.ts', [
  "import type { Service, Method, Signal } from '../service.js'",
  ...Object.entries(constants).map(([key, value]) => 'export declare const ' + key + ': ' + quote(value)),
  ...Object.entries(contracts).flatMap(([symbol, c]) => [
    'export declare const ' + symbol + ': Service<' + quote(c.name) + ',',
    '  ' + members(c.methods, 'Method') + ',',
    '  ' + members(c.states, 'Signal') + ',',
    '  ' + members(c.events, 'Signal') + '>'
  ])
])
if (process.argv.includes('--check')) {
  const current = new Set(readdirSync(dir))
  for (const [name, contents] of files) {
    if (!current.delete(name) || readFileSync(join(dir, name), 'utf8').replaceAll('\r\n', '\n') !== contents) {
      throw Error('请重新生成 / stale: ' + name)
    }
  }
  if (current.size) throw Error('多余的生成文件 / unexpected: ' + [...current].join(', '))
} else {
  mkdirSync(dir, { recursive: true })
  for (const [name, contents] of files) writeFileSync(join(dir, name), contents)
}
