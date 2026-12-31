import type { Closed, DeliveryState, Edit, Failure, Inbound, Outbound, Point, Surface, UserAct } from './generated/api.js'
import type { LiveValue, WingAction } from './generated/api.js'
import type { Action, Banner, Button, Color, Hover, Line, Node, Row, Stack, Text, Trail } from './generated/view.js'
import type { nodes, points } from './generated/services.js'
import type { Blobs, CustomService, Json, ServiceContext, ServiceSpec, Stored } from './service.js'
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
/**
 * Declare a service of your own that other plugins, written in Rust or Node, can provide or call.
 * Name it `@author/name/v1` and list it in `fuyu.provides` or `fuyu.uses`.
 *
 * `T` types the service. Each entry is `[request, answer]` for a method (add a third `true` for a
 * streaming one) and `[param, value]` for a state or event, with `null` where there is nothing to send.
 * Keys and field names go over the wire as written, so match the Rust side, usually snake_case.
 * The second argument repeats the names for the runtime: `{ stream: true, budgetMs }` for methods,
 * `{ param: true }` for filtered signals.
 */
export declare function defineService<T extends object>(name: `@${string}/${string}/v${number}`, spec: ServiceSpec<NoInfer<T>>): CustomService<T>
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
  /** `#rrggbb` or `0xrrggbb`. The second one is for the dark look; leave it out to use the first for both. */
  color(light: string | number, dark?: string | number): Color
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
  /** Whether this Fuyu knows a view feature such as `color`. Older ones ignore the fields. */
  supports(feature: string): boolean
  isVisible(surface: Surface): boolean
}
declare const syncOnly: unique symbol
type SyncResult = void | { readonly [syncOnly]: never }
type Contents = Record<typeof points.Collapsed, Trail> & Record<typeof points.Line, Line> &
  Record<typeof points.Hover, Hover> & Record<typeof points.Banner, Banner> & Record<typeof points.SideDock, WingAction>
export interface Context<A> extends ServiceContext<A>, WidgetControls, Omit<UserAct, 'action'> {
  readonly env: Env
  readonly signal: AbortSignal
  readonly deliveryRevision?: bigint
  readonly surface?: Surface
  readonly memory: Stored
  readonly blobs: Blobs
  post(action: A): void
  /**
   * 把改好的文字交给用 `IntentsV1.call` 找上门的一方。命令要在清单里写 `answers: true`。
   * 只能在 `command` 里叫一次，可以传字符串或 Promise。抛出的错误原样交给对方。
   * 从快捷键等别处按到这条命令时结果没人要，还最多等 10 秒，所以别给这种命令配快捷键。
   */
  answer(result: string | PromiseLike<string>): void
  run<T>(task: PromiseLike<T>, then: (value: T) => A | undefined, failed?: (error: unknown) => A | undefined): void
  onDispose(cleanup: () => SyncResult): void
  remember(memory: Stored): void
  rowsChanged(surface: Surface, list: string): void
  edit(surface: Surface, key: string, edit: Edit): void
  startAfresh(wanted: boolean): void
  /** 给本插件的实时通道 `name` 送值，`seq` 要递增。绑着这一路的滑条只有收到过值才能拖。 */
  livePut(name: string, seq: bigint, value: LiveValue): void
  /**
   * 改本插件自己的普通设置，`null` 是恢复默认值。以调用时 `env.settings` 里的值为准：
   * 这期间被别人改过就整批不写，拒绝原因是 `conflict`。密码项和没声明的键是 `bad-params`。
   */
  patchSettings(changes: Readonly<Record<string, Json | null>>): Promise<void>
  put<P extends keyof Contents>(surface: Surface & { point: P }, content: Contents[NoInfer<P>]): void
  remove(surface: Surface): void
  banner(id: string, content: Banner): void
  hideBanner(id: string): void
  hover(id: string, content: Hover): void
  line(id: string, content: Line): void
  trail(id: string, content: Trail): void
  /** 放上或改掉一个侧翼快捷按钮。每个插件最多 4 个 `id`，重启后要重新放。 */
  wingAction(id: string, content: WingAction): void
  /** 撤掉放上去的按钮；清单里同一个 `id` 的回到清单写的样子。 */
  removeWingAction(id: string): void
}
export interface Plugin<S, A> {
  initial(): S
  view(state: Readonly<S>, surface: Surface, env: Env): Node
  act(state: S, action: A, cx: Context<A>): SyncResult
  texts?: Texts
  start?(state: S, cx: Context<A>): SyncResult
  rows?(state: Readonly<S>, surface: Surface, list: string, from: number, to: number, env: Env): Row[]
  visible?(state: S, surface: Surface, visible: boolean, cx: Context<A>): SyncResult
  /**
   * 用户在拖绑着本插件实时通道 `name` 的滑条。拖动中 `finalValue` 是 `false`，松手那一次是 `true`。
   * 只有 `true` 那次做完会重画和存状态。
   */
  drive?(state: S, name: string, value: number, finalValue: boolean, cx: Context<A>): SyncResult
  bannerDelivery?(state: S, id: string, delivery: DeliveryState, cx: Context<A>): SyncResult
  bannerClosed?(state: S, id: string, why: Closed, cx: Context<A>): SyncResult
  command?(state: S, command: string, cx: Context<A>): SyncResult
  eventsMissed?(state: S, watch: bigint, from: bigint, to: bigint, cx: Context<A>): SyncResult
  settingsChanged?(state: S, cx: Context<A>): SyncResult
  settingsOptions?(state: Readonly<S>, query: SettingsQuery, cx: Pick<Context<A>, 'service' | 'signal' | 'env'>): SettingsOptions | Promise<SettingsOptions>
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

type ColumnField = {
  readonly key: string
  readonly kind: string
  readonly default?: unknown
  readonly options?: readonly unknown[]
}
type SettingField = ColumnField & {
  readonly multiple?: unknown
  readonly mode?: unknown
  readonly id_key?: unknown
  readonly unique_by?: unknown
  readonly item_fields?: unknown
}
type Scalar<T> = T extends boolean ? boolean : T extends number ? number : string
type Sample<T> = T extends readonly (infer I)[] ? I : T
type OptionValue<T> = T extends { readonly value: infer V } ? V : T
type Present<T> = Exclude<T, undefined | null>
type Prop<F, K extends string> = K extends keyof F ? F[K] : undefined
type ChoiceType<F> = [Present<Prop<F, 'options'>>] extends [never]
  ? string
  : Present<Prop<F, 'options'>> extends readonly (infer O)[]
    ? [O] extends [never] ? string : Scalar<OptionValue<O>>
    : string
type Selected<F> = [Present<Prop<F, 'default'>>] extends [never]
  ? ChoiceType<F>
  : [Sample<Present<Prop<F, 'default'>>>] extends [never]
    ? ChoiceType<F>
    : undefined extends Prop<F, 'default'>
      ? Scalar<Sample<Present<Prop<F, 'default'>>>> | ChoiceType<F>
      : Scalar<Sample<Present<Prop<F, 'default'>>>>
type ColumnDefaultScalar<F> = [Present<Prop<F, 'default'>>] extends [never]
  ? boolean | number | string
  : [Sample<Present<Prop<F, 'default'>>>] extends [never]
    ? boolean | number | string
    : undefined extends Prop<F, 'default'>
      ? boolean | number | string
      : Scalar<Sample<Present<Prop<F, 'default'>>>>
type ColumnSelected<F> = [Present<Prop<F, 'options'>>] extends [never]
  ? ColumnDefaultScalar<F>
  : [Present<Prop<F, 'options'>>] extends [readonly [infer First, ...(infer Rest)[]]]
    ? undefined extends Prop<F, 'options'>
      ? Scalar<OptionValue<First | Rest>> | ColumnDefaultScalar<F>
      : Scalar<OptionValue<First | Rest>>
    : [Present<Prop<F, 'options'>>] extends [readonly (infer O)[]]
      ? [O] extends [never]
        ? ColumnDefaultScalar<F>
        : undefined extends Prop<F, 'options'>
          ? Scalar<OptionValue<O>> | ColumnDefaultScalar<F>
          : [Present<Prop<F, 'default'>>] extends [never]
            ? Scalar<OptionValue<O>>
            : Scalar<OptionValue<O>> | ColumnDefaultScalar<F>
      : ColumnDefaultScalar<F>
type ColumnKindValue<F extends ColumnField, K extends string> =
  string extends K ? Json :
  K extends 'toggle' ? boolean :
  K extends 'number' | 'slider' ? number :
  K extends 'choice' | 'select' ? ColumnSelected<F> :
  K extends 'multi' ? ColumnSelected<F>[] :
  K extends 'weekday' ? number[] :
  K extends 'text' | 'multiline' | 'color' | 'hotkey' | 'time' | 'date' ? string :
  never
type ColumnValue<F extends ColumnField> = ColumnKindValue<F, F['kind']>
type HasInvalidColumn<Cols extends readonly ColumnField[]> =
  Cols extends readonly [infer Head extends ColumnField, ...infer Tail extends readonly ColumnField[]]
    ? [ColumnValue<Head>] extends [never] ? true : HasInvalidColumn<Tail>
    : false
type HasAnyInvalidColumn<C extends ColumnField> =
  true extends (C extends ColumnField ? ([ColumnValue<C>] extends [never] ? true : false) : true)
    ? true : false
type ValidRecordId<F, Cols extends readonly ColumnField[]> =
  'id_key' extends keyof F
    ? [F['id_key']] extends [never] ? false :
      F['id_key'] extends infer K extends string
        ? string extends K
          ? ('text' extends Cols[number]['kind'] ? true : false)
          : K extends ''
            ? false
            : [Extract<Cols[number], { readonly key: K }>] extends [never]
              ? (string extends Cols[number]['key'] ? ('text' extends Cols[number]['kind'] ? true : false) : false)
              : ('text' extends Extract<Cols[number], { readonly key: K }>['kind'] ? true : false)
        : (unknown extends F['id_key'] ? ('text' extends Cols[number]['kind'] ? true : false) : false)
    : false
type UniqueColumnKind<K extends string> = Exclude<K, 'multi' | 'weekday'>
type ValidUniqueBy<F, Cols extends readonly ColumnField[]> =
  'unique_by' extends keyof F
    ? [F['unique_by']] extends [never] ? false :
      [F['unique_by']] extends [undefined | ''] ? true :
      F['unique_by'] extends infer K extends string
        ? string extends K
          ? ([UniqueColumnKind<Cols[number]['kind']>] extends [never] ? false : true)
          : [Extract<Cols[number], { readonly key: K }>] extends [never]
            ? (string extends Cols[number]['key'] ? ([UniqueColumnKind<Cols[number]['kind']>] extends [never] ? false : true) : false)
            : ([UniqueColumnKind<Extract<Cols[number], { readonly key: K }>['kind']>] extends [never] ? false : true)
        : (unknown extends F['unique_by'] ? true : (undefined extends F['unique_by'] ? true : false))
    : true
type RecordObject<Cols extends readonly ColumnField[]> = {
  [C in Cols[number] as C['key']]: ColumnValue<C>
}
type PathValue<F> =
  'multiple' extends keyof F
    ? [F['multiple']] extends [never] ? never :
      [F['multiple']] extends [true] ? ([Prop<F, 'mode'>] extends ['save'] ? never : string[]) :
      [F['multiple']] extends [false | undefined] ? string :
      true extends F['multiple'] ? ([Prop<F, 'mode'>] extends ['save'] ? string : string | string[]) : never
    : string
type AllowsEmptyMeta<V> =
  [V] extends [never] ? false :
  [V] extends [undefined | ''] ? true :
  undefined extends V ? true :
  '' extends V ? true :
  false
type PlainListValue<F> =
  AllowsEmptyMeta<Prop<F, 'id_key'>> extends true
    ? (AllowsEmptyMeta<Prop<F, 'unique_by'>> extends true ? string[] : never)
    : never
type ListValue<F> =
  'item_fields' extends keyof F
    ? [F['item_fields']] extends [never] ? never :
      [F['item_fields']] extends [undefined]
        ? PlainListValue<F>
        : [F['item_fields']] extends [readonly []] ? never :
          [F['item_fields']] extends [readonly [infer First extends ColumnField, ...infer Rest extends readonly ColumnField[]]]
            ? (HasInvalidColumn<[First, ...Rest]> extends true ? never :
               ValidRecordId<F, [First, ...Rest]> extends true
                 ? (ValidUniqueBy<F, [First, ...Rest]> extends true ? RecordObject<[First, ...Rest]>[] : never)
                 : never)
            : [F['item_fields']] extends [readonly (infer C extends ColumnField)[]]
              ? (HasAnyInvalidColumn<C> extends true ? never :
                 ValidRecordId<F, readonly C[]> extends true
                   ? (ValidUniqueBy<F, readonly C[]> extends true ? RecordObject<readonly C[]>[] : never)
                   : never)
              : undefined extends F['item_fields']
                ? (F['item_fields'] extends readonly (infer C extends ColumnField)[] | undefined
                    ? (HasAnyInvalidColumn<C> extends true ? string[] :
                       ValidRecordId<F, readonly C[]> extends true
                         ? (ValidUniqueBy<F, readonly C[]> extends true ? string[] | RecordObject<readonly C[]>[] : string[])
                         : string[])
                    : string[] | Record<string, Json>[])
                : unknown extends F['item_fields']
                  ? string[] | Record<string, Json>[]
                  : never
    : PlainListValue<F>
type KindValue<F extends SettingField, K extends string> =
  string extends K ? Json :
  K extends 'toggle' ? boolean :
  K extends 'number' | 'slider' ? number :
  K extends 'choice' | 'select' ? Selected<F> :
  K extends 'multi' ? Selected<F>[] :
  K extends 'weekday' ? number[] :
  K extends 'file' | 'folder' ? PathValue<F> :
  K extends 'list' ? ListValue<F> :
  K extends 'text' | 'multiline' | 'password' | 'color' | 'hotkey' | 'time' | 'date' ? string :
  never
type SettingValue<F extends SettingField> = KindValue<F, F['kind']>
export declare function readSettings<const Fields extends readonly SettingField[]>(
  env: Pick<Env, 'settings'>, fields: Fields
): { [F in Fields[number] as F['key']]: SettingValue<F> }
