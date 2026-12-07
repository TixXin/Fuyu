import { Awaitable, Dict } from 'cosmokit';
import { Context } from './context.ts';
import { Component } from './registry.ts';
import { Impl } from './reflect.ts';
import { StandardSchemaV1 } from '@standard-schema/spec';
declare module './context.ts' {
    interface Context extends Pick<Fiber, 'effect'> {
        fiber: Fiber;
    }
}
export declare class ValidationError extends TypeError {
    issues: readonly StandardSchemaV1.Issue[];
    name: string;
    constructor(issues: readonly StandardSchemaV1.Issue[]);
    static is(error: unknown): error is ValidationError;
    static normalizePath(path?: StandardSchemaV1.Issue['path']): PropertyKey[];
    static formatPath(path: StandardSchemaV1.Issue['path']): string;
}
export declare function resolveConfig(runtime: Component.Runtime, config: any): any;
interface AsyncDisposable<T extends Awaitable<void> = Awaitable<void>> extends PromiseLike<() => T> {
    (): T;
}
export type Disposable<T = any> = () => T;
export type Effect<T = any> = SyncEffect<T> | AsyncEffect<T>;
type SyncEffect<T = any> = Disposable<T> | Iterable<Disposable<T>, void, void>;
type AsyncEffect<T = any> = Promise<Disposable<T>> | AsyncIterable<Disposable<T>, void, void>;
export interface EffectMeta {
    label: string;
    children: EffectMeta[];
}
export declare const enum FiberState {
    PENDING = 0,
    LOADING = 1,
    ACTIVE = 2,
    FAILED = 3,
    DISPOSED = 4,
    UNLOADING = 5
}
export declare class CordisError extends Error {
    code: CordisError.Code;
    constructor(code: CordisError.Code, message?: string);
}
export declare namespace CordisError {
    type Code = keyof typeof Code;
    const Code: {
        readonly INACTIVE_EFFECT: "cannot create effect on inactive context";
    };
}
export declare namespace Fiber {
    interface Options {
        getStack?: (this: void) => string[];
        config?: (this: Fiber, config: any, resolve: (config: any) => any) => any;
        commit?: (this: Fiber, config: any) => void;
        dispose?: (this: Fiber) => void;
    }
}
export declare class Fiber {
    parent: Context;
    config: any;
    inject: Dict<any>;
    runtime: Component.Runtime | null;
    private readonly options;
    uid: number | null;
    readonly ctx: Context;
    state: FiberState;
    readonly dispose: () => Promise<void>;
    committed: Readonly<Dict<Impl>> | undefined;
    readonly provisions: Set<Impl>;
    inertia: Promise<void> | undefined;
    private readonly _hooks;
    private readonly _disposables;
    protected context: Context;
    private _error;
    private _revision;
    private _runner;
    private _store;
    private _release;
    private _remove;
    constructor(parent: Context, config: any, inject: Dict<any>, runtime: Component.Runtime | null, options?: Fiber.Options);
    /**
     * Stop disposing `dispose` with this fiber, so that the caller becomes
     * responsible for calling it.
     * @returns whether `dispose` was registered on this fiber
     */
    leak(dispose: Disposable): boolean;
    get name(): string;
    assertActive(): void;
    private _resolve;
    private _execute;
    effect(execute: () => SyncEffect, label?: string): Disposable<Promise<void>>;
    effect(execute: () => Effect, label?: string): AsyncDisposable<Promise<void>>;
    getEffects(): EffectMeta[];
    private _getState;
    private _updateState;
    private _checkImpl;
    private _replace;
    private _refresh;
    private _setEpoch;
    private _reload;
    private _unload;
    await(): Promise<this>;
    restart(): Promise<void>;
    update(config: any, noSave?: boolean): Awaitable<void>;
}
export {};
