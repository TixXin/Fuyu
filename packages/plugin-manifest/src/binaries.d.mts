export type BinaryTarget = "win32-x64" | "win32-arm64" | "darwin-arm64" | "darwin-x64" | "linux-x64" | "linux-arm64";

export interface PluginBinaryTarget {
  file: string;
  sha256: string;
  path?: string;
}

export interface PluginBinary {
  source: string;
  license: string;
  targets: Partial<Record<BinaryTarget, PluginBinaryTarget>>;
}

export interface PluginPythonRuntime {
  version: string;
  requirements?: string;
}

export interface PluginRuntimes {
  python?: PluginPythonRuntime;
}

export declare const BINARY_TARGETS: readonly BinaryTarget[];
export declare const BINARY_NAME: RegExp;
export declare const MAX_BINARIES: number;
export declare const BINARY_MAX_BYTES: number;
export declare const BINARY_ARCHIVES: readonly string[];
export declare const RUNTIMES: readonly ["python"];
export declare const PYTHON_VERSION: RegExp;
export declare function binaryTarget(platform?: string, arch?: string): BinaryTarget | null;
export declare function archiveKind(file: string): "zip" | "tar.gz" | null;
export declare function parseBinarySource(source: unknown): { owner: string; repo: string; tag: string } | null;
export declare function binaryUrl(spec: PluginBinary, target: BinaryTarget): string | null;
export declare function requirementsProblems(text: string): Array<{ line: number; reason: string }>;
