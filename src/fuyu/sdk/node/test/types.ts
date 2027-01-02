import { action, definePlugin, IslandV1, TimerV1, view } from '@fuyu-app/plugin'
import type { Client, Context, Plugin } from '@fuyu-app/plugin'

type Reject<T extends false> = T
type Async = () => Promise<void>
type Hooks = Plugin<{ id: string }, string>

export type SynchronousHooks = [
  Reject<Async extends Hooks['act'] ? true : false>,
  Reject<Async extends Hooks['start'] ? true : false>,
  Reject<Async extends Hooks['stop'] ? true : false>,
  Reject<Async extends Parameters<Context<string>['onDispose']>[0] ? true : false>
]

export type StoredActions = [
  Reject<{ id: bigint } extends Parameters<typeof action>[0] ? true : false>,
  Reject<{ id: bigint } extends Parameters<typeof view.button>[1] ? true : false>
]

type IslandClient = Client<typeof IslandV1>
export type RequiredWindowFields = [
  Reject<Record<string, never> extends Parameters<IslandClient['open_window']>[0] ? true : false>,
  Reject<Record<string, never> extends Parameters<IslandClient['update_window']>[0] ? true : false>
]

export default definePlugin<{ id: string }, string>({
  initial: () => ({ id: '' }),
  start(_, cx) {
    const off = cx.watch(TimerV1.events.clock, null, t => String(t.unixMs))
    cx.onDispose(off)
    cx.onDispose(() => {})
    cx.run(cx.service(TimerV1).now(), t => String(t.unixMs))
  },
  act(state, id) { state.id = id },
  view: state => view.button('打开', state.id),
  stop() {}
})
