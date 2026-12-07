/**
 * A location given to `@cordisjs/fs`. A `URL` is taken as it is. A string
 * with a scheme of at least two characters, such as `memory:`, is an absolute
 * URL. Any other string is a path, and an array is a list of names; both are
 * resolved against a base URL, which names a directory.
 *
 * In a path, `/` and `\` separate the names, `.` and `..` name the directory
 * and its parent, a leading separator starts at the root of the base URL, and
 * a trailing separator names a directory. Two leading separators followed by
 * a host, such as `\\server\share`, start a path on that host with the scheme
 * of the base URL. A drive letter followed by a separator, such as `C:\app`,
 * starts an absolute path whose first name is the drive, on the local host
 * for a file URL. Every other character is a literal part of a name, `%`,
 * `#`, `?` and spaces included.
 *
 * In an array, every element is a literal name, `\` included. An empty
 * element, `.`, `..`, or an element with `/` cannot name an entry, and fails
 * with `InvalidPath`.
 */
export type Path = string | readonly string[] | URL;
/** Whether a string of `Path` is an absolute URL, which needs no base URL. */
export declare function isUrl(path: string): boolean;
export declare function resolvePath(path: Path, base: URL | undefined): URL;
export declare function assertLocation(url: URL): void;
export declare function isHierarchical(url: URL): boolean;
