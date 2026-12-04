import type { Stats } from './entry.ts';
import type { FsProvider } from './index.ts';
export declare function isTemporaryFile(name: string): boolean;
interface Attempts {
    retried?: boolean;
}
/**
 * Creates a temporary file beside `dest` by `create`, which creates the file
 * at the given location exclusively, and returns its location. An
 * `AlreadyExists` of that location is retried under another name, once for
 * all `attempts` of an operation; another failure is thrown as it is.
 */
export declare function createTemporary(dest: URL, owns: (url: URL) => boolean, create: (url: URL) => Promise<unknown>, attempts?: Attempts): Promise<URL>;
export declare function reserveFile(dest: URL, provider: FsProvider & Required<Pick<FsProvider, 'write' | 'remove'>>, owns: (url: URL) => boolean, mode?: number): Promise<{
    url: URL;
    mode: number | undefined;
}>;
/**
 * The file that a write to `url` gives content to, with its metadata if it
 * exists. With `realpath()`, the provider resolves the links, also a dangling
 * one in the last component; without it, `url` is the file. The file has to
 * be a location of the same mount. Unless the mount is the only one and at
 * the empty prefix, a link in a parent directory may lead out of it, so that
 * the whole location is resolved; otherwise, only the last component is.
 * A file to be `staged`, with a temporary file beside it, has to be at a
 * location with a hierarchical path.
 */
export declare function fileTarget(url: URL, { prefix, provider }: {
    prefix: string;
    provider: FsProvider;
}, mounts: number, owns: (url: URL) => boolean, staged: boolean): Promise<{
    url: URL;
    stats?: Stats;
}>;
export {};
