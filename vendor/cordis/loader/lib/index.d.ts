import { Context, Service } from 'cordis';
import { Entry } from './config/entry.ts';
import { EntryChange, EntryTree } from './config/tree.ts';
export * from './config/entry.ts';
export * from './config/group.ts';
export * from './config/isolate.ts';
export * from './config/tree.ts';
export * from './config/utils.ts';
declare module 'cordis' {
    interface Events {
        'exit'(signal: NodeJS.Signals): Promise<void>;
        'loader/config-update'(): void;
    }
    interface Context {
        loader: Loader;
        [Entry.key]?: Entry;
    }
    interface EnvData {
        startTime?: number;
    }
}
export declare namespace Loader {
    interface Intercept {
        await?: boolean;
    }
}
export declare class Loader extends EntryTree {
    [Service.metadata]: Loader.Intercept;
    envData: any;
    name: string;
    internal: import("./internal.ts").InternalLoader | undefined;
    constructor(ctx: Context);
    commit(_change: EntryChange): void;
    [Service.check](): boolean;
    showLog(entry: Entry, type: string): void;
    locate(fiber?: import("cordis").Fiber): string | undefined;
    unwrapExports(exports: any): any;
}
export default Loader;
