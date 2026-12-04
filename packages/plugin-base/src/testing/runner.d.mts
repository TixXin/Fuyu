/** What a test function gets: Node's `TestContext`, the parts most tests use. */
export interface TestContext {
  readonly name: string;
  /** Runs `fn` after this test, passed or failed: the place for `host.stop()`. */
  after(fn: () => unknown): void;
  before(fn: () => unknown): void;
  beforeEach(fn: () => unknown): void;
  afterEach(fn: () => unknown): void;
  diagnostic(message: string): void;
  plan(count: number): void;
  skip(message?: string): void;
  todo(message?: string): void;
  test(name: string, fn?: TestFn): Promise<void>;
  test(name: string, options: TestOptions, fn?: TestFn): Promise<void>;
}

export type TestFn = (t: TestContext) => unknown;

export interface TestOptions {
  skip?: boolean | string;
  todo?: boolean | string;
  only?: boolean;
  timeout?: number;
  concurrency?: number | boolean;
}

export interface TestFunction {
  (name: string, fn?: TestFn): Promise<void>;
  (name: string, options: TestOptions, fn?: TestFn): Promise<void>;
  skip(name: string, fn?: TestFn): Promise<void>;
  todo(name: string, fn?: TestFn): Promise<void>;
  only(name: string, fn?: TestFn): Promise<void>;
}

export interface SuiteFunction {
  (name: string, fn: () => unknown): Promise<void>;
  (name: string, options: TestOptions, fn: () => unknown): Promise<void>;
  skip(name: string, fn: () => unknown): Promise<void>;
  only(name: string, fn: () => unknown): Promise<void>;
}

/** `test` from `node:test`, re-exported so tests need no Node types. */
export declare const test: TestFunction;
export declare const it: TestFunction;
export declare const describe: SuiteFunction;
export declare function before(fn: () => unknown): void;
export declare function after(fn: () => unknown): void;
export declare function beforeEach(fn: () => unknown): void;
export declare function afterEach(fn: () => unknown): void;

type Expected = RegExp | ((...args: any[]) => unknown) | object;

/** `node:assert/strict`, the assertions most tests use. */
export interface Assert {
  (value: unknown, message?: string | Error): asserts value;
  ok(value: unknown, message?: string | Error): asserts value;
  equal<T>(actual: unknown, expected: T, message?: string | Error): asserts actual is T;
  notEqual(actual: unknown, expected: unknown, message?: string | Error): void;
  deepEqual<T>(actual: unknown, expected: T, message?: string | Error): asserts actual is T;
  notDeepEqual(actual: unknown, expected: unknown, message?: string | Error): void;
  match(value: string, pattern: RegExp, message?: string | Error): void;
  doesNotMatch(value: string, pattern: RegExp, message?: string | Error): void;
  throws(fn: () => unknown, expected?: Expected, message?: string | Error): void;
  doesNotThrow(fn: () => unknown, message?: string | Error): void;
  rejects(promise: Promise<unknown> | (() => Promise<unknown>), expected?: Expected, message?: string | Error): Promise<void>;
  doesNotReject(promise: Promise<unknown> | (() => Promise<unknown>), message?: string | Error): Promise<void>;
  fail(message?: string | Error): never;
}

export declare const assert: Assert;
