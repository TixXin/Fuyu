/**
 * True only when `target` is a DOM `Node`.
 *
 * `EventTarget` is wider than `Node`: a window-level listener can receive
 * `window` itself (or another non-`Node` target) as `event.target`.
 * Casting such a target to `Node` and passing it to `Node.contains` throws
 * in WebKit (`TypeError: Argument 1 ('other') to Node.contains must be an
 * instance of Node`), even though the value is truthy. Callers must use
 * this guard instead of a truthiness check before calling `.contains`.
 *
 * The `typeof Node` check keeps this safe in non-DOM runtimes (for
 * example the repo's `node --test` suite, where `Node` is undefined):
 * there it simply returns `false` instead of throwing a `ReferenceError`.
 */
export function isNodeTarget(target: unknown): target is Node {
  return typeof Node !== "undefined" && target instanceof Node;
}
