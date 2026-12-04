import { Context, Service } from 'cordis';
import { Awaitable } from 'cosmokit';
import { CopyOptions, DirEntry, MkdirOptions, ReadlinkResult, RealpathResult, RemoveOptions, StatOptions, Stats, WriteOptions, WriteResult } from './entry.ts';
import { DirEntryRef, DirRef, FileRef, ReadOptions, ReadResult } from './ref.ts';
import { Path } from './path.ts';
import { Watcher, WatchOptions } from './watcher.ts';
export type * from './entry.ts';
export * from './error.ts';
export * from './ref.ts';
export * from './filter.ts';
export type * from './path.ts';
export * from './watcher.ts';
declare module 'cordis' {
    interface Context {
        'std:fs': Fs;
    }
}
export type AccessMode = 'write';
/**
 * The file system service, which forwards each operation to the provider
 * mounted at its location.
 */
export declare class Fs extends Service<Fs.Intercept> {
    private _mounts;
    /** the connection that serves each watch, if any */
    private _watchers;
    config: Fs.Config;
    constructor(ctx: Context, config?: Fs.Config);
    /**
     * The base URL of paths, which names a directory: its path ends with `/`,
     * and it has no query or fragment. The `baseUrl` of the config is followed
     * by that of each intercept, from the outermost to the innermost, which is
     * resolved against the result of the preceding ones. Without a base URL,
     * only absolute URLs are locations.
     */
    get baseUrl(): URL | undefined;
    [Service.mergeIntercept](...values: Fs.Intercept[]): Fs.Intercept;
    /**
     * Mount a provider at a scheme, such as `s3:`, at a URL, such as
     * `file:///`, or at the empty string, which contains every location. A
     * location goes to the provider of the longest prefix that contains it, so a
     * provider at the empty string serves the locations of no other mount, and
     * no location fails with `NoProvider` while it is mounted. The mount ends
     * with the calling fiber.
     *
     * Every watch follows the routing: a change of the mounts moves it to the
     * provider its location goes to, and a watch without a provider is resumed
     * once one is mounted. Changes while a watch has no provider are not reported.
     */
    mount(prefix: string | URL, provider: FsProvider): import("cordis").Disposable<Promise<void>>;
    /**
     * Resolve a location, as `Path` describes it, against `base`, which names a
     * directory and defaults to `baseUrl`. A location that cannot be resolved,
     * such as a path without a base URL, or a URL with a hierarchical path and a
     * query, a fragment, an encoded `/` or an invalid percent-encoding, throws an
     * `FsError` with the code `InvalidPath`. A URL with an opaque path, such as a
     * `data:` URL, is left to its provider.
     */
    resolve(path: Path, base?: URL | undefined): URL;
    private _match;
    private _route;
    private _provider;
    private _connect;
    private _disconnect;
    private _reroute;
    /** Create a reference to a file. The location is resolved now, and routed at each operation. */
    file(path: Path): FileRef;
    /**
     * Create a reference to a directory. The location is resolved now, with a
     * trailing `/`, and routed at each operation. A URL with an opaque path
     * fails with `InvalidPath`.
     */
    dir(path: Path): DirRef;
    private _read;
    private _write;
    private _writeFile;
    /**
     * Resolve unless the operation is known to be denied: a missing location
     * rejects with `NotFound`, and a denial by the storage with `PermissionDenied`.
     */
    access(path: Path, mode: AccessMode): Promise<void>;
    /**
     * Rename an entry. An existing file at `dest` is atomically replaced; a non-empty
     * directory fails with `DirectoryNotEmpty`. Locations of two different
     * mounts fail with `CrossesDevices`.
     */
    rename(src: Path, dest: Path): Promise<void>;
    /**
     * Remove a file or an empty directory, or with `recursive` a directory with
     * every entry below it. A symbolic link is removed itself, also when named
     * with a trailing separator or with `recursive`, and its target is not
     * touched. With `force`, a missing location is not an error.
     */
    remove(path: Path, options?: RemoveOptions): Promise<void>;
    /**
     * Report the metadata of an entry. A symbolic link is followed unless
     * `follow` is `false`, which reports the link itself. A trailing separator
     * requires a directory, and follows a link in the last component also with
     * `follow: false`. A missing location fails with `NotFound`.
     */
    stat(path: Path, options?: StatOptions): Promise<Stats>;
    /**
     * Resolve to `false` where `stat()` fails with `NotFound` or
     * `NotADirectory`, to `true` where it succeeds, and reject with any other
     * error of `stat()`.
     */
    exists(path: Path): Promise<boolean>;
    /**
     * List the entries of a directory, as `ctx.std.fs.dir(path).list()` does. A
     * failure, including an invalid path, is thrown from the iteration.
     */
    readdir(path: Path): AsyncIterable<DirEntryRef>;
    private _list;
    /**
     * Create a directory whose parent exists. An existing entry fails with
     * `AlreadyExists`, and a missing parent with `NotFound`. With `recursive`,
     * missing parents are created and an existing directory, also through a
     * link, is not an error; an existing non-directory still fails with
     * `AlreadyExists`.
     */
    mkdir(path: Path, options?: MkdirOptions): Promise<void>;
    /**
     * Create a symbolic link at `path` that stores `target` as given. A relative
     * target is relative to the directory of the link. An existing entry at
     * `path` fails with `AlreadyExists`.
     */
    symlink(target: string, path: Path): Promise<void>;
    /** Return the target of a symbolic link as stored. An entry of another type fails with `NotALink`. */
    readlink(path: Path): Promise<string>;
    /**
     * Copy a file, or with `recursive` a directory with every entry below it,
     * also between two mounts. The parent of `dest` is not created. The
     * permission bits of a file are copied where both providers have them;
     * times and other metadata are not copied.
     *
     * - An existing file at `dest` is replaced. A link at `dest` is followed,
     *   including a dangling link.
     * - A file onto an existing directory fails with `IsADirectory`, a
     *   directory onto an existing file with `NotADirectory`, and a directory
     *   onto an existing directory merges the entries.
     * - A symbolic link is copied as a link with the same target.
     * - A `dest` at or below `src` fails with `InvalidPath` before any I/O.
     *
     * Options:
     *
     * - `dereference`: a link is copied as what it points to.
     * - `exclusive`, `atomic`: a file is copied as `FileRef.write()` writes with
     *   them. With `atomic`, a directory, or a link copied as a link, fails with
     *   `NotSupported` before any change.
     *
     * A failure stops the copy, and keeps what has been copied before it.
     */
    copy(src: Path, dest: Path, options?: CopyOptions): Promise<void>;
    private _copy;
    private _copyDirectory;
    private _copyLink;
    private _statIfExists;
    /** Watch a file or a directory. The watch ends with the calling fiber. */
    watch(path: Path, options?: WatchOptions): Watcher;
}
export declare namespace Fs {
    interface Intercept {
        /**
         * The directory against which paths are resolved, as a path or an
         * absolute URL in a string of `Path`. A path is resolved against the base
         * URL of the outer context.
         */
        baseUrl?: string;
    }
    interface Config {
        /**
         * The directory against which paths are resolved, as a path or an
         * absolute URL in a string of `Path`. A path is resolved against the
         * working directory, which is also the default. On a runtime without
         * one, it is an absolute URL or absent, and without it only absolute URLs
         * are locations.
         */
        baseUrl?: string;
    }
}
/**
 * A provider of the locations below its mount. An operation fails with an
 * `FsError`; a missing method makes it fail with `NotSupported`.
 */
export interface FsProvider {
    /** The behaviors that the provider implements itself, for every location of the mount. */
    readonly capabilities?: FsProvider.Capabilities;
    /**
     * Open the content of a file. A failure to open it, including a missing
     * file, rejects the result or errors its stream; a later failure errors the
     * stream. The consumer owns each chunk once it is enqueued, and the
     * provider does not modify it afterwards.
     *
     * - `start`, `end`: the range capability determines which bounds may occur.
     *   A provider without it receives neither.
     * - `ifMatch`: received only with the capability `conditional.read`. A
     *   location other than a file of this version fails with
     *   `VersionMismatch`, or with `NotFound` if it is missing, before any byte.
     *
     * `version`, if present, exactly identifies the version of the file whose
     * bytes the stream delivers.
     */
    read?(url: URL, options: ReadOptions): Promise<ReadResult>;
    /**
     * Replace the content of a file with the data of `body`, creating the file
     * but not its parent directory. An error of `body` rejects the write.
     * `version` of the result, if present, exactly identifies the written content.
     *
     * - `mode`: a provider with permissions gives the file these permission
     *   bits before its content.
     * - `exclusive`: `true` only with the capability `exclusive`. Create the
     *   file only where no entry exists, a dangling link included, and fail
     *   with `AlreadyExists` otherwise; remove the created file if the write
     *   then fails.
     * - `atomic`: `true` only with the capability `atomic`.
     * - `ifMatch`: received only with the capability `conditional.write`, and
     *   never with `exclusive`. A location other than a file of this version,
     *   a missing one included, fails with `VersionMismatch` before the file is
     *   created, truncated or changed. With `atomic`, the version is checked
     *   by the same commit that replaces the file.
     */
    write?(url: URL, body: ReadableStream<Uint8Array>, options: Required<Pick<WriteOptions, 'exclusive' | 'atomic'>> & Pick<WriteOptions, 'mode' | 'ifMatch'>): Promise<WriteResult>;
    /** Reject when the operation of `mode` is known to be denied. */
    access?(url: URL, mode: AccessMode): Promise<void>;
    /** Rename within a mount, atomically replacing an existing destination file. */
    rename?(src: URL, dest: URL): Promise<void>;
    /**
     * Remove a file, an empty directory, or with `recursive` a directory with
     * every entry below it, and fail with `NotFound` on a missing location. A
     * symbolic link in the last component is removed itself, also when named
     * with a trailing separator.
     */
    remove?(url: URL, options: Required<Omit<RemoveOptions, 'force'>>): Promise<void>;
    /** Report the metadata of an entry, with the semantics of `Fs.stat()`. */
    stat?(url: URL, options: Required<StatOptions>): Promise<Stats>;
    /**
     * List the names and the types of the entries of a directory, from which
     * `@cordisjs/fs` builds their locations. A failure is thrown from the iteration.
     */
    readdir?(url: URL): AsyncIterable<DirEntry>;
    /** Create a directory, with the semantics of `Fs.mkdir()`. */
    mkdir?(url: URL, options: Required<MkdirOptions>): Promise<void>;
    /**
     * Copy a file to a location of the same mount, with the semantics of
     * `Fs.copy()` for a file. `exclusive` and `atomic` are those of `write()`.
     */
    copy?(src: URL, dest: URL, options: Required<Pick<WriteOptions, 'exclusive' | 'atomic'>>): Promise<void>;
    /** Create a symbolic link at `url` that stores `target` as given. */
    symlink?(target: string, url: URL): Promise<void>;
    /** Return the target of a symbolic link as stored, and fail with `NotALink` on another entry. */
    readlink?(url: URL): Promise<ReadlinkResult>;
    /**
     * Return the location that `url` designates with every symbolic link
     * resolved by the rules of the storage, which may be one of another mount.
     *
     * - A link in the last component is resolved, also a dangling one.
     * - The last component may be missing; a missing parent fails with `NotFound`.
     *
     * `@cordisjs/fs` resolves through it the destination of an exclusive write,
     * and of an atomic write without the capability `atomic`. A provider
     * without it guarantees that no symbolic link, in a parent directory or in
     * the last component, changes the entry that a write gives content to.
     */
    realpath?(url: URL): Promise<RealpathResult>;
    /**
     * Start serving `watcher`, and return a function that disposes it. The
     * provider reports through `watcher.emit()`, with a `ready` once the initial
     * scan is done, and reports nothing once the returned function is called.
     */
    watch?(watcher: Watcher): () => Awaitable<void>;
}
export declare namespace FsProvider {
    /** The capabilities of a provider; an absent key is not declared. */
    interface Capabilities {
        /** `unsigned` accepts omitted or non-negative bounds, and `signed` every bound. */
        range?: 'unsigned' | 'signed';
        /** `write()` and `copy()` replace a file at once, and receive `atomic`. */
        atomic?: boolean;
        /** `write()` and `copy()` create a file exclusively, and receive `exclusive`. */
        exclusive?: boolean;
        /**
         * The versions of files. An absent key is `false`.
         *
         * - `stat`: `stat()` is implemented, and reports `version` for every file.
         *   `@cordisjs/fs` checks through it a version that the provider does not.
         *   Without it, `stat()` reports no version.
         * - `read`: `read()` receives and checks `ifMatch`.
         * - `write`: `write()` receives and checks `ifMatch`.
         *
         * A version may identify the content exactly, such as a revision, or
         * approximately, such as a fingerprint of metadata, which may be equal
         * for different contents. An exact version is equal for two observations
         * of a location only if the content is the same.
         */
        conditional?: {
            stat?: boolean;
            read?: boolean;
            write?: boolean;
        };
    }
}
export interface BaseFs extends FsProvider {
}
/** A provider that mounts itself at `config.mount`. */
export declare abstract class BaseFs {
    ctx: Context;
    static inject: string[];
    constructor(ctx: Context, config: BaseFs.Config);
}
export declare namespace BaseFs {
    interface Config {
        /** a scheme such as `s3:`, a URL such as `file:///`, or the empty string for every location */
        mount: string;
    }
}
export default Fs;
