import { error } from './codec.mjs'

function scalar(key, kind, value) {
  if (kind === 'string' && ['number', 'bigint'].includes(typeof value)) return String(value)
  if (kind === 'number') {
    if (typeof value === 'string' && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value.trim())) {
      value = Number(value.trim())
    }
    if (typeof value !== 'number' || !Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))) {
      throw error('bad-params', 'Invalid numeric setting ' + key)
    }
  }
  if (typeof value !== kind) throw error('bad-params', 'Invalid setting ' + key)
  return value
}

function choice(field) {
  const option = field.options?.[0]
  const sample = Array.isArray(field.default) ? field.default[0] : field.default
  const kind = typeof (sample ?? option?.value ?? option)
  return ['boolean', 'number'].includes(kind) ? kind : 'string'
}

function read(settings, field) {
  const { key, kind } = field
  const value = Object.hasOwn(settings, key) ? settings[key] : field.default
  if (value === undefined) throw error('not-found', 'Missing setting ' + key)
  switch (kind) {
    case 'toggle': return scalar(key, 'boolean', value)
    case 'number': case 'slider': return scalar(key, 'number', value)
    case 'choice': case 'select': return scalar(key, choice(field), value)
    case 'list': case 'weekday': case 'multi': {
      if (!Array.isArray(value)) throw error('bad-params', 'Expected list setting ' + key)
      const type = kind === 'multi' ? choice(field) : kind === 'weekday' ? 'number' : 'string'
      return value.map(item => scalar(key, type, item))
    }
    case 'text': case 'multiline': case 'password': case 'color': case 'hotkey':
    case 'file': case 'folder': case 'time': case 'date': return scalar(key, 'string', value)
    default: throw error('unsupported', 'Unknown setting kind ' + kind)
  }
}

export function readSettings(env, fields) {
  return Object.fromEntries(fields.map(field => [field.key, read(env.settings, field)]))
}
