import type { Closed, DeliveryState, Edit, Failure, Inbound, Outbound, Point, Surface, UserAct } from './generated/api.js'
import type { Action, Banner, Button, Hover, Line, Node, Row, Stack, Text, Trail } from './generated/view.js'
import type { nodes, points } from './generated/services.js'
import type { Blobs, Json, ServiceContext, Stored } from './service.js'
import type { WidgetControls, WidgetFrame } from './widgets.js'
import type { SettingsOptions, SettingsQuery } from './generated/api.js'

export * from './generated/services.js'
export type * from './generated/api.js'
export type * from './generated/view.js'
export type * from './service.js'
export type * from './widgets.js'
export type * as Contracts from './generated/contracts.js'
export type * as System from './generated/system.js'
export * from './transfer.js'

export declare function action(value: Stored): Action
export declare function surface<P extends Point>(point: P, id: string, instance: string): { point: P; id: string; instance: string }
export declare function surface<P extends Point>(point: P, id: string, instance?: string | null): { point: P; id: string; instance?: string }
export declare function page(id?: string): { point: typeof points.IslandPage; id: string }
export declare function checkView(node: Node): Node
export declare function base64(value: Uint8Array): string
export declare function bytes(text: string): Uint8Array
export declare function parseWire(text: string): unknown
export declare function stringifyWire(value: unknown): string

type Kind = typeof nodes
type Tree<K extends keyof Kind> = Extract<Node, Record<Kind[K], unknown>>
type Props<K extends keyof Kind> = Tree<K> extends Record<Kind[K], infer P> ? P : never
type Builders = { [K in keyof Kind]: (props: Props<K>) => Tree<K> }
export declare const view: Builders & {
  qr(text: string, name: string, props?: Omit<Tree<'image'>['image'], 'asset' | 'name' | 'fit' | 'ratio' | 'radius'>): Tree<'image'>
  action: typeof action
  row(children: Node[], props?: Omit<Stack, 'children' | 'across'>): { stack: Stack }
  column(children: Node[], props?: Omit<Stack, 'children'>): { stack: Stack }
  button(label: string, act: Stored, props?: Omit<Button, 'label' | 'on'>): { button: Button }
  text(text: string, props?: Omit<Text, 'spans'>): { text: Text }
}

export type Texts = Record<'zh' | 'en', Record<string, string>>
export interface Time {
  readonly unixMs: bigint
  readonly localMs: bigint
  readonly utcOffsetMinutes: number
}
export interface Env {
  readonly locale: string
  readonly system: string
  readonly dataDir: string
  readonly settings: Readonly<Record<string, Json>>
  readonly frame: WidgetFrame
  readonly widgetInstance?: string
  readonly utcOffsetMinutes: number
  time(): Time
  text(key: string): string
  isVisible(surface: Surface): boolean
}
declare const syncOnly: unique symbol
type SyncResult = void | { readonly [syncOnly]: never }
type Contents = Record<typeof points.Collapsed, Trail> & Record<typeof points.Line, Line> &
  Record<typeof points.Hover, Hover> & Record<typeof points.Banner, Banner>
export interface Context<A> extends ServiceContext<A>, WidgetControls, Omit<UserAct, 'action'> {
  readonly env: Env
  readonly signal: AbortSignal
  readonly deliveryRevision?: bigint
  readonly surface?: Surface
  readonly memory: Stored
  readonly blobs: Blobs
  post(action: A): void
  run<T>(task: PromiseLike<T>, then: (value: T) => A | undefined, failed?: (error: unknown) => A | undefined): void
  onDispose(cleanup: () => SyncResult): void
  remember(memory: Stored): void
  rowsChanged(surface: Surface, list: string): void
  edit(surface: Surface, key: string, edit: Edit): void
  startAfresh(wanted: boolean): void
  put<P extends keyof Contents>(surface: Surface & { point: P }, content: Contents[NoInfer<P>]): void
  remove(surface: Surface): void
  banner(id: string, content: Banner): void
  hideBanner(id: string): void
  hover(id: string, content: Hover): void
  line(id: string, content: Line): void
  trail(id: string, content: Trail): void
}
export interface Plugin<S, A> {
  initial(): S
  view(state: Readonly<S>, surface: Surface, env: Env): Node
  act(state: S, action: A, cx: Context<A>): SyncResult
  texts?: Texts
  start?(state: S, cx: Context<A>): SyncResult
  rows?(state: Readonly<S>, surface: Surface, list: string, from: number, to: number, env: Env): Row[]
  visible?(state: S, surface: Surface, visible: boolean, cx: Context<A>): SyncResult
  bannerDelivery?(state: S, id: string, delivery: DeliveryState, cx: Context<A>): SyncResult
  bannerClosed?(state: S, id: string, why: Closed, cx: Context<A>): SyncResult
  command?(state: S, command: string, cx: Context<A>): SyncResult
  eventsMissed?(state: S, watch: bigint, from: bigint, to: bigint, cx: Context<A>): SyncResult
  settingsChanged?(state: S, cx: Context<A>): SyncResult
  settingsOptions?(state: Readonly<S>, query: SettingsQuery, cx: Pick<Context<A>, 'service' | 'signal'>): SettingsOptions | Promise<SettingsOptions>
  stateSaved?(state: S, saved: boolean, cx: Context<A>): SyncResult
  stop?(state: S, cx: Context<A>): SyncResult
}
export interface RuntimeOptions {
  push?(batch: Outbound[]): void
  diagnostic?(problem: Failure): void
  now?(): bigint
  texts?: Texts
}
export interface Runtime<S> {
  readonly state: Readonly<S> | undefined
  turn(batch: Inbound[]): Outbound[]
  turnJson(text: string, piece?: (text: string) => void, count?: number): string
  stringifyWire: typeof stringifyWire
  dispose(): void
}
export interface Definition<S, A> extends Plugin<S, A> {
  createRuntime(options?: RuntimeOptions): Runtime<S>
  turn(batch: Inbound[], push?: RuntimeOptions['push']): Outbound[]
}
export declare function definePlugin<S, A>(plugin: Plugin<S, A>): Definition<S, A>
export declare function createRuntime<S, A>(plugin: Plugin<S, A>, options?: RuntimeOptions): Runtime<S>

type SettingField = {
  readonly key: string
  readonly kind: string
  readonly default?: unknown
  readonly options?: readonly unknown[]
}
type Scalar<T> = T extends boolean ? boolean : T extends number ? number : string
type Sample<T> = T extends readonly (infer I)[] ? I : T
type OptionValue<T> = T extends { value: infer V } ? V : T
type ChoiceType<F> = F extends { options: readonly (infer O)[] } ? Scalar<OptionValue<O>> : string
type Selected<F> = F extends { default: infer D } ?
  [Sample<D>] extends [never] ? ChoiceType<F> : Scalar<Sample<D>> : ChoiceType<F>
type SettingValue<F extends SettingField> =
  F['kind'] extends 'toggle' ? boolean :
  F['kind'] extends 'number' | 'slider' ? number :
  F['kind'] extends 'choice' | 'select' ? Selected<F> :
  F['kind'] extends 'multi' ? Selected<F>[] :
  F['kind'] extends 'weekday' ? number[] :
  F['kind'] extends 'list' ? string[] :
  string extends F['kind'] ? Json : string
export declare function readSettings<const Fields extends readonly SettingField[]>(
  env: Pick<Env, 'settings'>, fields: Fields
): { [F in Fields[number] as F['key']]: SettingValue<F> }
