import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const sdk = fileURLToPath(new URL('../../', import.meta.url))
const roots = ['api', 'view', ...['contracts', 'system'].flatMap(parent =>
  readdirSync(join(sdk, parent), { withFileTypes: true }).filter(d => d.isDirectory()).map(d => parent + '/' + d.name)
)].sort()

function split(source, separator = ',') {
  const parts = []
  let level = 0, start = 0
  for (let i = 0; i < source.length; i++) {
    if ('({[<'.includes(source[i])) level++
    if (')}]>'.includes(source[i])) level--
    if (level === 0 && source[i] === separator) {
      parts.push(source.slice(start, i).trim())
      start = i + 1
    }
  }
  return [...parts, source.slice(start).trim()].filter(Boolean)
}

function block(text, start) {
  let depth = 1
  for (let i = start; i < text.length; i++) {
    if (text[i] === '{') depth++
    if (text[i] === '}' && --depth === 0) return text.slice(start, i)
  }
  throw Error('Unclosed Rust item')
}

function attributes(source) {
  const attrs = {}
  for (const [, list] of source.matchAll(/#\[serde\(([^)]*)\)\]/g)) {
    for (const item of split(list)) {
      const [, key, value] = item.match(/^(\w+)(?:\s*=\s*"([^"]+)")?$/) ?? []
      if (!['rename_all', 'rename', 'default', 'tag', 'skip_serializing_if', 'flatten',
        'deserialize_with', 'alias', 'try_from', 'other', 'untagged', 'deny_unknown_fields'].includes(key)) {
        throw Error('Unknown serde attribute: ' + item)
      }
      attrs[key] = value ?? true
    }
  }
  return attrs
}

function rename(name, rule, variant = false) {
  if (!rule) return name
  if (rule === 'camelCase') return variant ? name[0].toLowerCase() + name.slice(1) : name.replace(/_(\w)/g, (_, c) => c.toUpperCase())
  if (rule === 'kebab-case') return variant ? name.replace(/[A-Z]/g, (c, i) => (i ? '-' : '') + c.toLowerCase()) : name.replaceAll('_', '-')
  if (rule === 'lowercase') return name.toLowerCase()
  throw Error('Unknown rename_all: ' + rule)
}

const items = new Map()
const services = new Map()
export const points = {}
export let protocol
export const features = Array.from(readFileSync(join(sdk, 'view/src/lib.rs'), 'utf8').match(/const FEATURES: &\[&str\] = &\[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g), ([, name]) => name)
const primitive = /^(?:[iu](?:8|16|32|64)|f(?:32|64)|String|bool|RawValue|\(\))$/

for (const root of roots) {
  const dir = join(sdk, root, 'src')
  for (const path of readdirSync(dir, { recursive: true }).map(p => p.replaceAll('\\', '/')).sort()) {
    if (!path.endsWith('.rs') || /(^|\/)(fake|tests)([./])/.test(path)) continue
    if (root === 'api' && !['contract.rs', 'message.rs', 'surface.rs', 'manifest.rs', 'settings_blocks.rs'].includes(path)) continue
    const crate = root.replace('/', '.')
    const module = path.replace(/\.rs$/, '').replace(/(^|\/)(lib|mod)$/, '').replaceAll('/', '.')
    const prefix = ['view', 'api'].includes(crate) || !module ? crate : crate + '.' + module
    const text = readFileSync(join(dir, path), 'utf8').replace(/^\s*\/\/.*$/gm, '')
    if (prefix === 'api' && path === 'surface.rs') {
      for (const [, name, value] of text.matchAll(/^\s*(\w+) = "([^"]+)",/gm)) points[name] = value
    }
    if (prefix === 'api' && path === 'message.rs') protocol = Number(text.match(/const PROTOCOL: u32 = (\d+);/)[1])
    for (const m of text.matchAll(/((?:#\[[^\]]+\]\s*)*)pub (struct|enum) (\w+)\s*([({])/g)) {
      const [, annotations, kind, name, open] = m
      const id = prefix + '.' + name
      if (!/\bSerialize\b/.test(annotations) && !['system.base.content.Bytes', 'system.data.db.Value'].includes(id)) continue
      if (id === 'api.Point') continue
      if (items.has(id)) throw Error('Duplicate Rust type: ' + id)
      const at = m.index + m[0].length
      const body = open === '{' ? block(text, at) : text.slice(at, text.indexOf(')', at))
      const attrs = attributes(annotations)
      if (attrs.try_from && !(id === 'api.Edit' && attrs.try_from === 'Value')) throw Error('Custom serde: ' + id)
      items.set(id, { id, crate, prefix, kind, open, body, attrs })
    }
    for (const m of text.matchAll(/\b(compatible_)?service!\s*\{/g)) {
      const body = block(text, m.index + m[0].length)
      if (prefix === 'system.base.compatible' && body.includes('= $name')) continue
      const [, wire, name, members] = body.match(/^\s*pub trait \w+ as (\w+)\s*=\s*"([^"]+)"\s*\{([\s\S]*)\}\s*$/) ?? []
      const symbol = name === 'island/v1' && wire === 'Messages' ? 'IslandV1' : wire
      if (!symbol || services.has(symbol)) throw Error('Unknown service: ' + body)
      const methods = m[1] ? members.replace(/\b(?:calls|streams)\s*\{([^{}]*)\}/g, '$1').replace(/\s*=>\s*optional/g, '') : members
      services.set(symbol, { prefix, crate, name, members: methods })
    }
  }
}

const keys = [...items.keys()]
function resolve(ctx, source) {
  const t = source.replace(/\s/g, '').replace(/^std::collections::/, '')
  if (t === 'serde_json::Value' || t === 'fuyu_api::Json') return 'json'
  if (t === 'PathBuf') return 'String'
  if (t === 'BlobId' && ctx.prefix === 'contracts.plugins.intents') return 'u64'
  if (t === 'DeliveryState') return 'api.DeliveryState'
  if (t === 'usize') return 'u32'
  if (primitive.test(t)) return t
  if (t === 'Bytes') return 'bytes'
  if (t === 'Value') return ctx.prefix === 'system.data.db' ? 'sql' : 'json'
  if (t === 'Point' && ctx.crate === 'api') return 'api.Point'
  if (t === 'Action' && ctx.crate === 'api') return 'view.Action'
  if (t === 'Tone' && ctx.crate === 'api') return 'view.Tone'
  if (t === 'App' && ['system.input.paste', 'system.input.selection'].includes(ctx.prefix)) return 'system.desktop.apps.App'
  if (t === 'Bounds' && ctx.prefix === 'system.input.selection') return 'system.desktop.windows.Bounds'
  if (t === 'Content' && (ctx.prefix.startsWith('system.data.fs') || ctx.prefix === 'system.net.http_server')) return 'system.base.content.Content'
  if (t === 'Point' && ctx.crate === 'contracts.capture') return 'system.capture.screen.Point'
  const generic = t.match(/^(\w+)<(.*)>$/)
  if (generic) {
    const [, kind, inner] = generic
    const args = split(inner).map(arg => resolve(ctx, arg))
    if (kind === 'Box') return args[0]
    if (kind === 'BTreeMap' && args[0] === 'String') return ['map', args[1]]
    if (kind === 'Vec' || kind === 'Option') return [kind === 'Vec' ? 'array' : 'option', args[0]]
  }
  if (t.startsWith('(')) return ['tuple', ...split(t.slice(1, -1)).map(arg => resolve(ctx, arg))]
  const name = t.replace(/^crate::/, '').replaceAll('::', '.')
  if (items.has(ctx.prefix + '.' + name)) return ctx.prefix + '.' + name
  const candidates = keys.filter(key => key.startsWith(ctx.crate + '.') && key.endsWith('.' + name))
  if (candidates.length === 1) return candidates[0]
  throw Error('Unknown or ambiguous: ' + ctx.prefix + ' ' + source + ' ' + candidates.join(','))
}

function fields(ctx, body, attrs, variant = '') {
  const result = {}
  for (const field of split(body)) {
    const [, annotations, key, rust] = field.match(/^((?:#\[[^\]]+\]\s*)*)(?:pub )?(?:r#)?(\w+)\s*:\s*([\s\S]+)$/) ?? []
    if (!key) throw Error('Unknown field: ' + ctx.id + ' ' + field)
    const attr = attributes(annotations)
    const name = attr.rename ?? rename(key, attrs.rename_all)
    let type = resolve(ctx, rust)
    if (attr.flatten) {
      if (type[0] === 'map') result['*'] = type[1]
      else Object.assign(result, describe(type)[1])
      continue
    }
    if (ctx.id === 'system.input.clipboard.Content' && key === 'image') type = ['option', 'system.input.clipboard.ImageData']
    if (ctx.id === 'system.net.net.Chunk' && variant === 'bytes' && key === 'data') type = 'bytes'
    if (attr.deserialize_with) {
      if (!['known', 'fuyu_api::read_items'].includes(attr.deserialize_with) || type[0] !== 'array') throw Error('Custom serde: ' + ctx.id)
      type[0] = 'known'
    }
    const strict = [
      'contracts.clipboard.SetNote',
      'contracts.clipboard.SetFavorite',
      'contracts.clipboard.EditText',
      'contracts.island.windows.OpenInstance',
      'contracts.island.windows.UpdateWindow'
    ].includes(ctx.id)
    const optional = (!strict && attrs.default) || attr.default || type[0] === 'option'
    result[name + (optional ? '?' : '')] = type
  }
  return attrs.deny_unknown_fields ? ['object', result, 'strict'] : ['object', result]
}

function describe(id) {
  const ctx = items.get(id)
  const { attrs, open, body, kind } = ctx
  if (id === 'system.base.content.Bytes') return 'bytes'
  if (id === 'system.data.db.Value') return 'sql'
  if (id === 'view.Node') {
    const text = readFileSync(join(sdk, 'view/src/lib.rs'), 'utf8')
    const nodes = text.matchAll(/^\s*\w+\(([\w<>]+)\) = "([^"]+)",/gm)
    return ['enum', Object.fromEntries(Array.from(nodes, ([, type, tag]) => [tag, resolve(ctx, type)])), null]
  }
  if (open === '(') return resolve(ctx, body.replace(/^pub /, ''))
  if (kind === 'struct') return fields(ctx, body, attrs)
  const variants = {}
  let fallback
  for (const v of split(body)) {
    const [, annotations, name, tail] = v.match(/^((?:#\[[^\]]+\]\s*)*)(\w+)\s*(?:=\s*\d+\s*)?([\s\S]*)$/) ?? []
    if (!name || (tail && !/^[({]/.test(tail))) throw Error('Unknown variant: ' + id + ' ' + v)
    const attr = attributes(annotations)
    if (name === 'Unknown' && attr.untagged) continue
    const label = attr.rename ?? rename(name, attrs.rename_all, true)
    if (attr.other) {
      if (tail || attrs.untagged || fallback) throw Error('Unsupported fallback: ' + id)
      fallback = label
    }
    variants[label] = !tail ? null : tail[0] === '{'
      ? fields(ctx, tail.slice(1, -1), attr, label)
      : resolve(ctx, tail.slice(1, -1))
  }
  if (attrs.untagged) return ['union', Object.values(variants).map(type => type ?? '()')]
  if (attrs.try_from) return ['enum', variants, null, 'unknown', 'edit']
  const schema = ['enum', variants, attrs.tag ?? null]
  if (fallback) schema.push(fallback)
  return schema
}

export const schemas = Object.fromEntries(keys.filter(id => /^(api|view)\./.test(id)).map(id => [id, describe(id)]))
schemas['api.Point'] = ['enum', { ...Object.fromEntries(Object.values(points).map(point => [point, null])), unknown: null }, null, 'unknown']
const data = describe('system.input.clipboard.Data')
schemas['system.input.clipboard.ImageData'] = ['enum', { ...data[1], inline: 'bytes' }, null]

export const contracts = {}
for (const [symbol, ctx] of services) {
  const contract = { name: ctx.name, methods: {}, states: {}, events: {} }
  for (const raw of ctx.members.split(';').map(s => s.trim()).filter(Boolean)) {
    const member = raw.replace(/\s+/g, ' ').replace(/, items$/, '')
    const result = output => {
      const type = resolve(ctx, output)
      if (/,\s*items$/.test(raw)) {
        if (type[0] !== 'array') throw Error('Expected items in a list: ' + member)
        type[0] = 'known'
      }
      return type
    }
    const call = member.match(/^(async|stream) fn (\w+)\((.*)\) -> (.*?)(?:, within ([\d_]+))?(?:, split (\w+))?$/)
    if (call) {
      const [, kind, name, input, output, seconds = '30', codec] = call
      if (codec && (kind !== 'async' || !['output_parts', 'pending_parts'].includes(codec))) {
        throw Error('Unsupported split answer: ' + symbol + '.' + name + ' ' + codec)
      }
      contract.methods[name] = {
        input: resolve(ctx, input), output: result(output), stream: kind === 'stream', ...(codec && { split: codec }),
        budget_ms: Math.min(4294967295, Number(seconds.replaceAll('_', '')) * 1000)
      }
      continue
    }
    const signal = member.match(/^(state|event) (\w+)(?:\((.*)\))? -> (.+)$/)
    if (!signal) throw Error('Unknown service member: ' + member)
    const [, kind, name, input = '()', output] = signal
    contract[kind + 's'][name] = { service: ctx.name, signal: name, kind, input: resolve(ctx, input), output: result(output) }
  }
  contracts[symbol] = contract
}

function include(type) {
  if (typeof type === 'string') {
    if (items.has(type) && !Object.hasOwn(schemas, type)) {
      schemas[type] = describe(type)
      include(schemas[type])
    }
  } else if (type) Object.values(type).forEach(include)
}
include(contracts)
include(keys.filter(key => key.startsWith('contracts.')))
