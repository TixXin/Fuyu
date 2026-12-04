import { EntryChange, EntryTree, SourceLocation } from '@cordisjs/loader';
import { Context, Service } from 'cordis';
import { PatchOptions } from './patch.ts';
type ConfigStage = 'read' | 'parse' | 'validate';
export interface ConfigIssue {
    message: string;
    location: SourceLocation;
}
export declare class ConfigFileError extends Error {
    stage: ConfigStage;
    issues: ConfigIssue[];
    name: string;
    constructor(stage: ConfigStage, path: string, cause: unknown, issues?: ConfigIssue[]);
}
export declare namespace Include {
    interface Config {
        path: string;
        initial?: any[];
        patches?: PatchOptions[];
        enableLogs?: boolean;
        watch?: boolean;
    }
}
export declare class Include extends EntryTree {
    config: Include.Config;
    static inject: string[];
    filename: string;
    private url;
    private type;
    /** The last file state we read or wrote. */
    private cache?;
    /** Tree-side changes that have not reached the file yet. */
    private journal;
    /** Where the entries of the applied tree come from. */
    private index?;
    /** Ids we assigned to entries the file leaves anonymous. */
    private anonymous;
    private dirtyRead;
    private dirtyWrite;
    private _draining?;
    /** Only the latest intended tree is ever applied; older ones are skipped. */
    private _pendingTree?;
    private _applyTask?;
    private _disposed;
    private _seq;
    constructor(ctx: Context, config: Include.Config);
    private warn;
    [Service.init](): AsyncGenerator<() => Promise<void>, void, unknown>;
    stop(): Promise<void>;
    /**
     * Resolves once every pending read and write has been processed and the
     * tree reflects the outcome. Unlike `refresh()`, this does wait for writes.
     */
    flush(): Promise<void>;
    /** Re-read the file and reconcile the tree with it. */
    refresh(): Promise<void>;
    /** Called synchronously by the loader once a tree-side change is in place. */
    commit(change: EntryChange): void;
    private _drain;
    private _loop;
    private _read;
    private _write;
    /**
     * Write through a temp file and a rename, so that no reader ever sees a
     * truncated file. When `expected` is given, the rename (and every retry of
     * it) only goes ahead while the file still holds that content.
     */
    private _writeText;
    private dump;
    getLocation(id: string, path: PropertyKey[]): SourceLocation | undefined;
    locateExpr(id: string, path: PropertyKey[], expr: string, offset: number): SourceLocation | undefined;
    private _route;
    private _locate;
    /**
     * Entries the file leaves anonymous get an id here, before the loader sees
     * them. One that looks exactly like an entry we named on the previous read
     * keeps that id, unless it is already explicitly owned, so editing a
     * neighbor does not restart it; anything else gets a fresh id. Assigned
     * ids stay in memory until the next write.
     */
    private _assignIds;
    private _scheduleApply;
}
export default Include;
