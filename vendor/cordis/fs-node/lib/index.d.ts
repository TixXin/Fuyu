import { AccessMode, BaseFs, EntryType, FsProvider, Stats as FsStats, ReadlinkResult, ReadOptions, ReadResult, RealpathResult, Watcher, WriteOptions, WriteResult } from '@cordisjs/fs';
import { Context } from 'cordis';
/** The local file system of Node.js. */
declare class NodeFs extends BaseFs {
    readonly capabilities: FsProvider.Capabilities;
    constructor(ctx: Context, config?: NodeFs.Config);
    read(url: URL, { start, end, ifMatch }?: ReadOptions): Promise<ReadResult>;
    write(url: URL, body: ReadableStream<Uint8Array>, { mode, exclusive, ifMatch }: WriteOptions): Promise<WriteResult>;
    access(url: URL, mode: AccessMode): Promise<void>;
    rename(src: URL, dest: URL): Promise<void>;
    remove(url: URL, options: {
        recursive: boolean;
    }): Promise<void>;
    stat(url: URL, options: {
        follow: boolean;
    }): Promise<FsStats>;
    readdir(url: URL): AsyncGenerator<{
        name: string;
        type: EntryType;
    }, void, unknown>;
    mkdir(url: URL, options: {
        recursive: boolean;
    }): Promise<void>;
    copy(src: URL, dest: URL, options: {
        exclusive: boolean;
    }): Promise<void>;
    symlink(target: string, url: URL): Promise<void>;
    readlink(url: URL): Promise<ReadlinkResult>;
    realpath(url: URL): Promise<RealpathResult>;
    watch(watcher: Watcher): () => Promise<void>;
}
declare namespace NodeFs {
    interface Config {
        /** a scheme or a `file:` URL ending with `/`, `file:` by default */
        mount?: string;
    }
}
export default NodeFs;
