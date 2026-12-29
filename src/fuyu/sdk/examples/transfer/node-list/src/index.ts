import {
  definePlugin, view, FsV1, encodeTransfer, decodeTransfer, previewTransfer, TRANSFER_MAX_BYTES,
  type Client, type Context, type Node, type TransferRecord
} from '@fuyu-app/plugin'

const source = '@cedar/node-list'
const local = 'list-v1.json'
const temp = 'list-export.tmp'
const schema = { service: 'todos/v1', dataVersion: 1, fields: { title: 'text', completed: 'boolean' } } as const

type Fs = Client<typeof FsV1>
type Item = { uid: string; label: string; checked: boolean }
type Pending = { items: Item[]; bytes: Uint8Array }
type Session = {
  items: Item[]
  pending?: Pending
  ticket: number
  busy: boolean
  blocked: boolean
  message: string
}
type Act = 'pick' | 'cancel' | 'reload' | { confirm: number } | { finished: Partial<Session> }
const sessions = new WeakMap<object, Session>()

function project(items: Item[]) {
  return items.map(({ uid, label, checked }) => ({ key: uid, body: { title: label, completed: checked } }))
}

function restore(records: readonly TransferRecord[]): Item[] {
  return records.map(({ key, body: { title, completed } }) => {
    if (typeof title !== 'string' || typeof completed !== 'boolean') throw TypeError('Invalid todo')
    return { uid: key, label: title, checked: completed }
  })
}

async function read(fs: Fs, path: string) {
  const limit = BigInt(TRANSFER_MAX_BYTES)
  const { size, content } = await fs.read({ path, length: limit + 1n, blob: false })
  if (size > limit) throw Object.assign(Error('List exceeds size limit'), { code: 'too-large' })
  if (!('bytes' in content) || size !== BigInt(content.bytes.length)) throw Error('Incomplete file')
  return content.bytes
}

async function load(fs: Fs) {
  try {
    return restore(decodeTransfer(await read(fs, local), [schema]).records)
  } catch (e) {
    if (e instanceof Error && 'code' in e && e.code === 'not-found') return []
    throw e
  }
}

async function publish(fs: Fs, folder: string, name: string, items: Item[]) {
  const bytes = encodeTransfer(schema, source, project(items))
  await fs.write({ path: temp, content: { bytes } })
  await fs.rename({ from: temp, to: folder.replace(/\/+$/, '') + '/' + name, replace: false })
}

async function stage(fs: Fs, path: string, ui: Session, t: (key: string) => string): Promise<Partial<Session>> {
  const bytes = await read(fs, path)
  const plan = previewTransfer(bytes, [schema], project(ui.items))
  const message = t('summary').replace('{source}', plan.source).replace('{new}', String(plan.newCount))
    .replace('{same}', String(plan.unchanged)).replace('{conflicts}', String(plan.conflicts.length))
  if (plan.conflicts.length) return { message: message + '\n' + t('conflict') }
  if (!plan.additions.length) return { message }
  const items = [...ui.items, ...restore(plan.additions)]
  const pending = { items, bytes: encodeTransfer(schema, source, project(items)) }
  return { message, pending, ticket: ui.ticket + 1 }
}

function reload(ui: Session, cx: Context<Act>) {
  ui.busy = true
  cx.run(load(cx.service(FsV1)),
    items => ({ finished: { items, blocked: false, message: '' } }),
    () => ({ finished: { blocked: true } }))
}

export default definePlugin<object, Act>({
  initial: () => ({}),
  start(state, cx) {
    const ui = { items: [], ticket: 0, busy: false, blocked: false, message: '' }
    sessions.set(state, ui)
    reload(ui, cx)
  },
  view(state, _, env) {
    const ui = sessions.get(state)!
    const t = env.text
    if (ui.busy) return view.text(t('busy'))
    if (ui.blocked) return view.column([view.text(t('blocked')), view.button(t('retry'), 'reload')])
    const nodes: Node[] = [view.text(t('count').replace('{n}', String(ui.items.length)))]
    if (ui.items.length) nodes.push(view.text(ui.items[0].label, { lines: 1 }))
    if (ui.message) nodes.push(view.text(ui.message))
    if (ui.pending) {
      const first = ui.pending.items[ui.items.length]
      nodes.push(view.text(t('first').replace('{title}', () => first.label), { lines: 2 }))
      nodes.push(view.button(t('confirm'), { confirm: ui.ticket }), view.button(t('cancel'), 'cancel'))
    } else {
      nodes.push(view.form({
        on: view.action('pick'),
        sections: [{ rows: [
          { key: 'file', title: t('preview'), control: { path: { value: '', folder: false } } },
          { key: 'folder', title: t('export'), control: { path: { value: '', folder: true } } }
        ] }]
      }))
    }
    return view.column(nodes)
  },
  act(state, act, cx) {
    const ui = sessions.get(state)!
    const t = cx.env.text
    if (act && typeof act === 'object' && 'finished' in act && !cx.surface && ui.busy) {
      Object.assign(ui, act.finished, { busy: false })
    } else if (ui.busy) {
      return
    } else if (ui.blocked) {
      if (act === 'reload') reload(ui, cx)
    } else if (ui.pending) {
      if (act === 'cancel') {
        ui.pending = undefined
        ui.message = ''
      } else if (act && typeof act === 'object' && 'confirm' in act && act.confirm === ui.ticket) {
        const { bytes, items } = ui.pending
        ui.pending = undefined
        ui.busy = true
        cx.run(cx.service(FsV1).write({ path: local, content: { bytes } }),
          () => ({ finished: { items, message: t('saved') } }),
          () => ({ finished: { blocked: true } }))
      }
    } else if (act === 'pick' && typeof cx.value === 'string' && cx.value) {
      const fs = cx.service(FsV1)
      const path = cx.env.system === 'windows' ? cx.value.replaceAll('\\', '/') : cx.value
      if (cx.row === 'file') {
        ui.busy = true
        cx.run(stage(fs, path, ui, t), finished => ({ finished }), error => {
          const code = error instanceof Error && 'code' in error ? error.code : undefined
          const key = code === 'unsupported' ? 'version' : code === 'too-large' ? 'large' : 'invalid'
          return { finished: { message: t(key) } }
        })
      } else if (cx.row === 'folder') {
        ui.busy = true
        const name = 'todos-' + cx.env.time().unixMs + '.json'
        cx.run(publish(fs, path, name, ui.items),
          () => ({ finished: { message: t('exported').replace('{name}', name) } }),
          () => ({ finished: { message: t('failed') } }))
      }
    }
  }
})
