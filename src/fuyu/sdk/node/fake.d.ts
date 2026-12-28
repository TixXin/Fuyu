import type { WingAction } from './generated/api.js'
import type {
  Answer, Banner, Closed, DeliveryState, Failure, Hover, Inbound, Json, Line, Method, Node, Outbound,
  Plugin, Request, Row, RuntimeOptions, Service, Signal, SignalValue, Stored, Surface, Trail, UserAct, ViewFrame, WatchParam
} from './index.js'

type Item<K extends string> = Extract<Outbound, Record<K, unknown>> extends Record<K, infer V> ? V : never
type Returns<M extends Method> = M['stream'] extends true ? void : Answer<M> extends null ? void | null : Answer<M>
type Handler<M extends Method> = (input: Request<M>, cx: {
  now(): bigint
  signal: AbortSignal
  caller: string[]
  part: M['stream'] extends true ? (body: Answer<M>) => void : never
}) => Returns<M> | Promise<Returns<M>>
type Options = Pick<RuntimeOptions, 'texts'>

export declare class Fake<S, A> {
  constructor(plugin: Plugin<S, A>, options?: Options)
  readonly messages: Outbound[]
  readonly problems: Failure[]
  memory: Stored
  manifest(packageJson: { fuyu?: unknown; points?: unknown[]; provides?: string[]; settings?: unknown[] }): this
  locale(value: string): this
  system(value: string): this
  setting(key: string, value: Json): this
  state(value: S): this
  at(ms: bigint): this
  utcOffset(minutes: number): this
  serve<C extends Service>(contract: C, impl: { [K in keyof C['methods']]?: Handler<C['methods'][K]> }): this
  start(): this
  send(message: Inbound): Outbound[]
  settle(): Promise<void>
  now(): bigint
  pass(ms: bigint): void
  plugin(): Readonly<S>
  saved(): S | undefined
  serves(): string[]
  calls(): Item<'call'>[]
  watches(): Item<'watch'>[]
  wantsAfresh(): boolean
  takeChanged(): Item<'changed'>[]
  takeEdits(): Item<'edit'>[]
  takeWidgetUpdates(): Item<'widget.update'>[]
  trail(id: string, instance?: string | null): Trail | undefined
  banner(id: string, instance?: string | null): Banner | undefined
  line(id: string, instance?: string | null): Line | undefined
  hover(id: string, instance?: string | null): Hover | undefined
  wingAction(id: string): WingAction | undefined
  pressWing(id: string, edge: 'left' | 'right'): void
  reply(id: bigint, body: unknown): void
  part(id: bigint, body: unknown): void
  fail(id: bigint, code: string, message: string): void
  emit<T extends Signal>(spec: T, value: SignalValue<T>, ...args: [WatchParam<T>] extends [null] ? [param?: null] : [param: WatchParam<T>]): number
  render(surface?: Surface, frame?: ViewFrame): Node
  rows(surface: Surface, list: string, from: number, to: number): Row[]
  show(surface?: Surface): void
  hide(surface?: Surface): void
  act(surface: Surface, act: UserAct): void
  dropFiles(surface: Surface, list: string, paths: readonly string[]): void
  dropFilesOn(surface: Surface, list: string, row: string, paths: readonly string[]): void
  command(command: string, input?: Json): void
  /** 按一下会回文字的命令，等它用 `cx.answer` 给出结果。 */
  commandAnswer(command: string, input?: Json): Promise<string>
  changeSettings(values: Record<string, Json>): void
  applySettings(patch: import('./generated/contracts.js').PluginsOwnSettingsPatch): void
  deliverBanner(id: string, revision: bigint, state: DeliveryState, instance?: string | null): void
  closeBanner(id: string, why: Closed, instance?: string | null): void
  click(surface: Surface, label: string): void
  tap(surface: Surface, id: string): void
  /** 双击列表或宫格的一行：有 `on` 先发 `on`，再发 `on_double`。没有 `on_double` 会抛错。 */
  doubleTap(surface: Surface, id: string): void
  toggle(surface: Surface, label: string, value: boolean): void
  slide(surface: Surface, name: string, value: number): void
  fill(surface: Surface, row: string, value: Json): void
  submit(surface: Surface, key: string, value: string): void
  typeInto(surface: Surface, key: string, value: string): void
  texts(surface?: Surface): string[]
  stop(): S
}
export declare function fake<S, A>(plugin: Plugin<S, A>, options?: Options): Fake<S, A>

type Contracts = typeof import('./generated/services.js')
type Target = import('./generated/contracts.js').PluginsIntentsTarget
type IntentCaller = string | readonly string[]
export type FakeIntentTarget = Omit<Target, 'ticket'> & { kind: import('./generated/contracts.js').PluginsIntentsKind }
export declare class FakeBus<S, A> {
  constructor(host: Fake<S, A>, caller?: IntentCaller)
  targets: FakeIntentTarget[]
  sent: Array<Request<Contracts['IntentsV1']['methods']['dispatch']>>
  delivery: DeliveryState
  /** Pretends the screen is locked: notifications still go out, and `press` takes no button. */
  locked: boolean
  set(targets: FakeIntentTarget[]): void
  /** 会回文字的接收列表。`answer` 是 `call` 拿到的结果，给 `Error` 模拟失败。 */
  setAnswering(targets: Array<FakeIntentTarget & { answer: string | Error }>): void
  reinstall(plugin: string): void
  setEnabled(plugin: string, enabled: boolean): void
  serveIntents<State, Action>(host: Fake<State, Action>, caller?: IntentCaller): void
  setService(name: string, provider: string | null, phase: import('./generated/contracts.js').PluginsServicesPhase): void
  press(id: string, seq: bigint, action?: string | null): boolean
}
