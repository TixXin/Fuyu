export type Operation = 'read' | 'write' | 'access' | 'rename' | 'remove' | 'stat' | 'readdir' | 'mkdir' | 'copy' | 'symlink' | 'readlink' | 'realpath';
/** An error of `node:fs` with a POSIX code becomes an `FsError`; any other error is kept. */
export declare function toFsError(error: unknown, url: URL, operation: Operation): unknown;
