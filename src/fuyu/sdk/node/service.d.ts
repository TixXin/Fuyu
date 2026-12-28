import type { Failure, Inbound } from './generated/api.js'
import type { Context } from './index.js'

export type Json = null | boolean | number | bigint | string | Json[] | { [key: string]: Json }
export type Stored = null | boolean | number | string | Stored[] | { [key: string]: Stored }
export type ByteSource = Uint8Array | { bytes: Uint8Array } | { inline: Uint8Array } | { blob: bigint }
export interface Blobs {
  read(source: ByteSource, options?: { release?: boolean; limit?: bigint; signal?: AbortSignal }): Promise<Uint8Array>
  release(id: bigint): Promise<boolean>
  withOwned<T>(ids: Iterable<bigint>, work: () => T | Promise<T>): Promise<T>
}
declare const payload: unique symbol
export interface Method<I = unknown, O = unknown, Stream extends boolean = boolean> {
  readonly [payload]?: [I, O]
  readonly input: unknown
  readonly output: unknown
  readonly stream: Stream
  readonly split?: string
  readonly budget_ms: number
}
export interface Signal<I = unknown, O = unknown, Kind extends 'event' | 'state' = 'event' | 'state'> {
  readonly [payload]?: [I, O]
  readonly input: unknown
  readonly output: unknown
  readonly kind: Kind
  readonly signal: string
  readonly service: string
}
export interface Service<
  Name extends string = string,
  Methods extends Record<string, Method> = Record<string, Method>,
  States extends Record<string, Signal> = Record<string, Signal>,
  Events extends Record<string, Signal> = Record<string, Signal>
> {
  readonly name: Name
  readonly methods: Methods
  readonly states: States
  readonly events: Events
}
type Part<T, K> = K extends keyof T ? NonNullable<T[K]> : {}
type Ask<E> = E extends readonly [infer I, unknown, ...unknown[]] ? I : never
type Reply<E> = E extends readonly [unknown, infer O, ...unknown[]] ? O : never
type Streamed<E> = E extends readonly [unknown, unknown, true] ? true : false
export type ServiceSpec<T> = {
  [S in keyof T]: {
    [K in keyof T[S]]: S extends 'methods'
      ? { budgetMs?: number } & (Streamed<T[S][K]> extends true ? { stream: true } : { stream?: false })
      : Ask<T[S][K]> extends null ? { param?: false } : { param: true }
  }
}
export type CustomService<T> = Service<
  string,
  { [K in keyof Part<T, 'methods'>]: Method<Ask<Part<T, 'methods'>[K]>, Reply<Part<T, 'methods'>[K]>, Streamed<Part<T, 'methods'>[K]>> },
  { [K in keyof Part<T, 'states'>]: Signal<Ask<Part<T, 'states'>[K]>, Reply<Part<T, 'states'>[K]>, 'state'> },
  { [K in keyof Part<T, 'events'>]: Signal<Ask<Part<T, 'events'>[K]>, Reply<Part<T, 'events'>[K]>, 'event'> }
>
export type Request<M> = M extends Method<infer I> ? I : never
export type Answer<M> = M extends Method<unknown, infer O> ? O : never
export type WatchParam<S> = S extends Signal<infer I> ? I : never
export type SignalValue<S> = S extends Signal<unknown, infer O> ? O : never
export type CallOptions<M extends Method> = { signal?: AbortSignal } &
  (M['stream'] extends true ? { onPart: (part: Answer<M>) => void } : {})
export type Call<M extends Method> = (...args:
  M['stream'] extends true ? [body: Request<M>, options: CallOptions<M>] :
  [Request<M>] extends [null] ? [body?: null, options?: CallOptions<M>] :
  [body: Request<M>, options?: CallOptions<M>]
) => Promise<M['stream'] extends true ? null : Answer<M>>
export type Methods<C extends Service> = { [K in keyof C['methods']]: Call<C['methods'][K]> }
export type Client<C extends Service> = Methods<C> & { methods: Methods<C> }
export type ProviderContext<M extends Method, A> = Context<A> & {
  readonly caller: readonly string[]
  readonly signal: AbortSignal
  part: M['stream'] extends true ? (value: Answer<M>) => void : never
}
type Result<M extends Method> = M['stream'] extends true ? void :
  [Answer<M>] extends [null] ? void | null : Answer<M>
export type Provider<C extends Service, A> = {
  [K in keyof C['methods']]?: (input: Request<C['methods'][K]>, cx: ProviderContext<C['methods'][K], A>) =>
    Result<C['methods'][K]> | Promise<Result<C['methods'][K]>>
}
export interface ServiceContext<A> {
  service<C extends Service>(contract: C): Client<C>
  provide<C extends Service>(contract: C, implementation: Provider<NoInfer<C>, A>): void
  watch<S extends Signal>(spec: S, param: WatchParam<S>,
    then: (value: SignalValue<S>, meta: { watch: bigint; seq: bigint }) => A | undefined,
    failed?: (failure: Failure, meta: { watch: bigint; retrying?: boolean }) => A | undefined,
    gap?: (gap: Extract<Inbound, { gap: unknown }>['gap']) => A | undefined): () => void
  publish<S extends Signal<null>>(spec: S & { readonly param?: never }, value: SignalValue<NoInfer<S>>): void
  publish<S extends Signal>(target: readonly [spec: S, param: WatchParam<NoInfer<S>>], value: SignalValue<NoInfer<S>>): void
  publish<S extends Signal>(target: S & { readonly param: WatchParam<NoInfer<S>> }, value: SignalValue<NoInfer<S>>): void
}
