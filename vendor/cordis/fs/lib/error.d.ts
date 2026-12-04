declare const kFsError: unique symbol;
/**
 * A failure of a file system operation. The set of codes will grow, so a
 * caller keeps a default branch.
 */
export declare class FsError extends Error {
    code: FsError.Code;
    url: URL | undefined;
    static [Symbol.hasInstance](value: unknown): boolean;
    name: string;
    [kFsError]: true;
    constructor(code: FsError.Code, url: URL | undefined, message: string, options?: ErrorOptions);
}
export declare namespace FsError {
    type Code = 
    /** No provider is mounted for the location. */
    'NoProvider'
    /** The provider of the location does not implement the operation, or the storage does not support it. */
     | 'NotSupported'
    /** The location or one of its parent directories does not exist. */
     | 'NotFound'
    /** The operation requires the location not to exist, and it exists. */
     | 'AlreadyExists'
    /** A component of the path is not a directory, or a directory operation is applied to a non-directory. */
     | 'NotADirectory'
    /** A file operation is applied to a directory. */
     | 'IsADirectory'
    /** An operation on a symbolic link is applied to an entry that is not one. */
     | 'NotALink'
    /** The operation requires an empty directory, and the directory is not empty. */
     | 'DirectoryNotEmpty'
    /** The storage denies the operation. */
     | 'PermissionDenied'
    /** The entry is in use; the operation may succeed later. */
     | 'Busy'
    /** The two locations are not in the same provider or device, so the operation cannot be performed as one. */
     | 'CrossesDevices'
    /** The entry is not a file of the version that a conditional operation requires, or is missing. */
     | 'VersionMismatch'
    /** The input is not a valid location. */
     | 'InvalidPath'
    /** The storage reports a failure of no other category. */
     | 'Unknown';
}
export {};
