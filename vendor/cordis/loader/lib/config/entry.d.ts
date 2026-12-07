import { Context, Fiber, Inject, ValidationError } from 'cordis';
import { Dict } from 'cosmokit';
import { Loader } from '../index.ts';
import { EntryGroup } from './group.ts';
import { EntryTree } from './tree.ts';
import './isolate.ts';
import { ExprTrace, JsExpr } from './utils.ts';
export interface EntryOptions {
    id: string;
    name: string;
    config?: any;
    group?: boolean | null;
    disabled?: boolean | JsExpr | null;
    inject?: Inject | null;
    intercept?: Dict | null;
}
export declare class Entry {
    loader: Loader;
    static readonly key: unique symbol;
    static isOuter(fiber: Fiber): boolean;
    ctx: Context;
    outerFiber?: Fiber;
    innerFiber?: Fiber;
    parent: EntryGroup;
    options: EntryOptions;
    subgroup?: EntryGroup;
    subtree?: EntryTree;
    inject: Dict;
    private _initTask?;
    private _disposing;
    private _verdict?;
    private _intercept;
    /**
     * The registration of the outermost fiber of the entry on the fiber that
     * disposes it with its own unload, i.e. the fiber of the group that holds
     * the entry.
     */
    private _holder?;
    constructor(loader: Loader);
    static merge(target: Partial<EntryOptions>, options: Partial<EntryOptions>): Partial<EntryOptions>;
    get context(): Context;
    get id(): string;
    private _evaluationContext;
    private _resolveDisabled;
    get disabled(): boolean;
    /**
     * Whether the verdict enables the entry. A verdict evaluated with the services
     * of the outer fiber does not hold once the fiber starts to unload, e.g. on
     * a dependency loss; the verdict itself is cleared when the unload finishes.
     */
    private _enabled;
    private _parentDisabled;
    private _blocked;
    evaluate(expr: string): any;
    private _hasOuter;
    private _resolveInject;
    private _applyIntercept;
    private _patchContext;
    private _reconcile;
    refresh(): Promise<void>;
    update(options: Partial<EntryOptions>, create?: boolean, force?: boolean): Promise<void>;
    dispose(): Promise<void> | undefined;
    private _dispose;
    /**
     * Register the outermost fiber of the entry on the fiber of the group that
     * holds the entry, which then disposes the entry with its own unload. Called
     * when the fiber is created, and when the entry is transferred to another group.
     */
    private _hold;
    /** Called when a fiber of the entry starts to be disposed, for whatever reason. */
    private _release;
    getLocation(path?: PropertyKey[]): import("./utils.ts").SourceLocation | undefined;
    locateExpr(path: PropertyKey[], expr: string, offset: number): import("./utils.ts").SourceLocation | undefined;
    getStack: () => string[];
    trace: (path: PropertyKey[]) => ExprTrace;
    traceValidation(error: ValidationError): void;
    private _reportImport;
    init(disposeTask?: Promise<void>): Promise<void>;
    private _import;
    private _init;
    private _registered;
    private _start;
    /** Called when the inner fiber starts to be disposed. */
    private _onDispose;
}
