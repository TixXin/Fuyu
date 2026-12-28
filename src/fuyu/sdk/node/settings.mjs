import { error } from './codec.mjs'

const nestedKinds = new Set([
  'toggle', 'number', 'slider', 'choice', 'select', 'multi',
  'text', 'multiline', 'color', 'hotkey', 'time', 'weekday', 'date'
])
const forbiddenNestedKinds = new Set(['password', 'list', 'file', 'folder'])
const knownKinds = new Set([...nestedKinds, ...forbiddenNestedKinds])

function isPlainObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    && [Object.prototype, null].includes(Object.getPrototypeOf(value))
    && !JSON.isRawJSON(value)
    && !Object.getOwnPropertySymbols(value).length
}

function isFiniteJsonNumber(value) {
  return typeof value === 'number' && Number.isFinite(value)
    && (!Number.isInteger(value) || Number.isSafeInteger(value))
}

function validKeyName(id) {
  return typeof id === 'string' && id.length > 0 && !/[\s\p{Cc}]/u.test(id)
}

function cloneJson(key, value) {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return value
  if (isFiniteJsonNumber(value)) return value
  if (typeof value === 'bigint' && value >= -(1n << 63n) && value <= (1n << 64n) - 1n) return value
  if (Array.isArray(value)) return Array.from(value, item => cloneJson(key, item))
  if (isPlainObject(value)) {
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, cloneJson(key, v)]))
  }
  throw error('bad-params', 'Invalid setting ' + key)
}

function scalarKey(value) {
  if (typeof value === 'boolean') return 'b:' + value
  if (typeof value === 'string') return 's:' + value
  if (isFiniteJsonNumber(value)) return 'n:' + (Object.is(value, -0) ? 0 : value)
  return undefined
}

function scalar(key, kind, value) {
  if (kind === 'string' && ['number', 'bigint'].includes(typeof value)) return String(value)
  if (kind === 'number') {
    if (typeof value === 'string' && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value.trim())) {
      value = Number(value.trim())
    }
    if (!isFiniteJsonNumber(value)) {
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

function sameScalarKind(sample, value) {
  if (typeof sample === 'boolean') return typeof value === 'boolean'
  if (typeof sample === 'number') return isFiniteJsonNumber(value)
  if (typeof sample === 'string') return typeof value === 'string'
  return false
}

function checkChoiceScalar(spec, value) {
  if (scalarKey(value) === undefined) return false
  if (spec.options !== undefined) return spec.options.some(opt => opt === value)
  if (!spec.hasDefault) return true
  if (spec.kind === 'multi') {
    return Array.isArray(spec.default) && (spec.default.length === 0 || sameScalarKind(spec.default[0], value))
  }
  return sameScalarKind(spec.default, value)
}

function checkColumnValue(settingKey, spec, value) {
  const bad = () => { throw error('bad-params', 'Invalid setting ' + settingKey) }
  switch (spec.kind) {
    case 'toggle':
      if (typeof value !== 'boolean') bad()
      return value
    case 'number': case 'slider':
      if (!isFiniteJsonNumber(value)) bad()
      return value
    case 'text': case 'multiline': case 'color': case 'hotkey': case 'time': case 'date':
      if (typeof value !== 'string') bad()
      return value
    case 'weekday':
      if (!Array.isArray(value)) bad()
      return Array.from(value, d => {
        if (!Number.isInteger(d) || d < 1 || d > 7) bad()
        return d
      })
    case 'choice': case 'select':
      if (!checkChoiceScalar(spec, value)) bad()
      return value
    case 'multi':
      if (!Array.isArray(value)) bad()
      return Array.from(value, item => {
        if (!checkChoiceScalar(spec, item)) bad()
        return item
      })
    default:
      return bad()
  }
}

function parseRecordSpec(key, field) {
  if (!Array.isArray(field.item_fields) || field.item_fields.length === 0) {
    throw error('bad-params', 'Invalid item_fields in setting ' + key)
  }
  const seen = new Set()
  const columns = []
  for (const col of field.item_fields) {
    if (!isPlainObject(col) || !validKeyName(col.key) || seen.has(col.key) || typeof col.kind !== 'string') {
      throw error('bad-params', 'Invalid column in setting ' + key)
    }
    seen.add(col.key)
    if (forbiddenNestedKinds.has(col.kind)) {
      throw error('bad-params', 'Invalid column kind ' + col.kind + ' in setting ' + key)
    }
    if (!nestedKinds.has(col.kind)) {
      throw error('unsupported', 'Unknown setting kind ' + col.kind + ' in ' + key)
    }
    if (col.item_fields !== undefined || col.secret_id !== undefined || col.multiple !== undefined
      || (col.options_from !== undefined && col.options_from !== '')
      || (col.command !== undefined && col.command !== '')) {
      throw error('bad-params', 'Invalid column attributes in setting ' + key)
    }
    let options
    if (col.options !== undefined) {
      if (!Array.isArray(col.options)) throw error('bad-params', 'Invalid options in setting ' + key)
      if (col.options.length > 0) {
        if (!['choice', 'select', 'multi'].includes(col.kind)) {
          throw error('bad-params', 'Invalid options in setting ' + key)
        }
        const optKeys = new Set()
        options = Array.from(col.options, item => {
          const val = isPlainObject(item) ? (Object.hasOwn(item, 'value') ? item.value : undefined) : item
          const token = scalarKey(val)
          if (token === undefined || optKeys.has(token)) {
            throw error('bad-params', 'Invalid options in setting ' + key)
          }
          optKeys.add(token)
          return val
        })
      }
    }
    const hasDefault = Object.hasOwn(col, 'default') && col.default !== undefined && col.default !== null
    const spec = { key: col.key, kind: col.kind, options, hasDefault, default: hasDefault ? cloneJson(key, col.default) : undefined }
    if (hasDefault) checkColumnValue(key, spec, spec.default)
    columns.push(spec)
  }
  if (typeof field.id_key !== 'string' || field.id_key.length === 0
    || !columns.some(col => col.key === field.id_key && col.kind === 'text')) {
    throw error('bad-params', 'Invalid id_key in setting ' + key)
  }
  let uniqueBy = ''
  if (field.unique_by !== undefined && field.unique_by !== '') {
    if (typeof field.unique_by !== 'string'
      || !columns.some(col => col.key === field.unique_by && col.kind !== 'multi' && col.kind !== 'weekday')) {
      throw error('bad-params', 'Invalid unique_by in setting ' + key)
    }
    uniqueBy = field.unique_by
  }
  return { idKey: field.id_key, uniqueBy, columns }
}

function readRecords(key, spec, value) {
  if (!Array.isArray(value)) throw error('bad-params', 'Expected list setting ' + key)
  const ids = new Set()
  const unique = new Set()
  return Array.from(value, row => {
    if (!isPlainObject(row)) throw error('bad-params', 'Invalid record setting ' + key)
    if (!Object.hasOwn(row, spec.idKey)) throw error('bad-params', 'Missing id in setting ' + key)
    const id = row[spec.idKey]
    if (typeof id !== 'string' || id.trim().length === 0 || ids.has(id)) {
      throw error('bad-params', 'Invalid or duplicate id in setting ' + key)
    }
    ids.add(id)
    const pairs = new Map(Object.entries(row).map(([k, v]) => [k, cloneJson(key, v)]))
    for (const col of spec.columns) {
      if (Object.hasOwn(row, col.key)) {
        pairs.set(col.key, checkColumnValue(key, col, row[col.key]))
      } else if (col.hasDefault) {
        pairs.set(col.key, cloneJson(key, col.default))
      } else {
        throw error('bad-params', 'Missing field ' + col.key + ' in setting ' + key)
      }
    }
    if (spec.uniqueBy) {
      const token = scalarKey(pairs.get(spec.uniqueBy))
      if (token === undefined || unique.has(token)) {
        throw error('bad-params', 'Duplicate unique_by in setting ' + key)
      }
      unique.add(token)
    }
    return Object.fromEntries(pairs)
  })
}

function readPaths(key, value) {
  if (!Array.isArray(value)) throw error('bad-params', 'Expected path list setting ' + key)
  return Array.from(value, item => {
    if (typeof item !== 'string' || item.length === 0 || item.includes('\0')) {
      throw error('bad-params', 'Invalid path setting ' + key)
    }
    return item
  })
}

function read(settings, field) {
  if (!isPlainObject(field) || !validKeyName(field.key) || typeof field.kind !== 'string') {
    throw error('bad-params', 'Invalid setting declaration')
  }
  const { key, kind } = field
  if (!knownKinds.has(kind)) {
    throw error('unsupported', 'Unknown setting kind ' + kind + ' in ' + key)
  }
  if (field.multiple !== undefined) {
    if ((kind !== 'file' && kind !== 'folder') || typeof field.multiple !== 'boolean'
      || (field.multiple && field.mode === 'save')) {
      throw error('bad-params', 'Invalid setting ' + key)
    }
  }
  const hasRecordMeta = field.item_fields !== undefined
    || (field.id_key !== undefined && field.id_key !== '')
    || (field.unique_by !== undefined && field.unique_by !== '')
  if (hasRecordMeta && kind !== 'list') {
    throw error('bad-params', 'Invalid setting ' + key)
  }
  const recordSpec = kind === 'list' && hasRecordMeta ? parseRecordSpec(key, field) : undefined
  const has = Object.hasOwn(settings, key)
  if (!has && (field.default === undefined || field.default === null)) {
    throw error('not-found', 'Missing setting ' + key)
  }
  const value = has ? settings[key] : field.default
  switch (kind) {
    case 'toggle': return scalar(key, 'boolean', value)
    case 'number': case 'slider': return scalar(key, 'number', value)
    case 'choice': case 'select': return scalar(key, choice(field), value)
    case 'list':
      if (recordSpec) return readRecords(key, recordSpec, value)
      if (!Array.isArray(value)) throw error('bad-params', 'Expected list setting ' + key)
      return Array.from(value, item => scalar(key, 'string', item))
    case 'weekday': case 'multi': {
      if (!Array.isArray(value)) throw error('bad-params', 'Expected list setting ' + key)
      const type = kind === 'multi' ? choice(field) : 'number'
      return Array.from(value, item => scalar(key, type, item))
    }
    case 'file': case 'folder':
      return field.multiple === true ? readPaths(key, value) : scalar(key, 'string', value)
    case 'text': case 'multiline': case 'password': case 'color': case 'hotkey':
    case 'time': case 'date': return scalar(key, 'string', value)
    default: throw error('unsupported', 'Unknown setting kind ' + kind + ' in ' + key)
  }
}

export function readSettings(env, fields) {
  const settings = env?.settings
  if (!settings || typeof settings !== 'object' || Array.isArray(settings)) {
    throw error('bad-params', 'Invalid settings')
  }
  if (!Array.isArray(fields)) {
    throw error('bad-params', 'Invalid setting fields')
  }
  return Object.fromEntries(Array.from(fields, field => [field?.key, read(settings, field)]))
}
