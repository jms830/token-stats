interface AbortSignal {
  readonly aborted: boolean;
  readonly reason?: unknown;
  addEventListener?(type: string, listener: () => void): void;
  removeEventListener?(type: string, listener: () => void): void;
}

declare function setTimeout(
  handler: (...args: unknown[]) => void,
  timeout?: number,
): unknown;

declare const process: {
  env: Record<string, string | undefined>;
  platform: string;
  cwd(): string;
};

declare module "node:child_process" {
  export interface ExecFileOptions {
    timeout?: number;
    maxBuffer?: number;
    env?: Record<string, string | undefined>;
    encoding?: string;
    signal?: AbortSignal;
  }

  export type ExecFileCallback = (
    error: (Error & {
      code?: number | string | null;
      killed?: boolean;
      signal?: string | null;
      stdout?: string;
      stderr?: string;
    }) | null,
    stdout: string,
    stderr: string,
  ) => void;

  export function execFile(
    file: string,
    args: readonly string[],
    options: ExecFileOptions,
    callback: ExecFileCallback,
  ): void;
}

declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdtempSync(prefix: string): string;
  export function writeFileSync(path: string, data: string, encoding?: string): void;
  export function chmodSync(path: string, mode: number): void;
  export function rmSync(
    path: string,
    options?: { recursive?: boolean; force?: boolean },
  ): void;
}

declare module "node:os" {
  export function homedir(): string;
  export function tmpdir(): string;
}

declare module "node:path" {
  export const delimiter: string;
  export function join(...paths: string[]): string;
}

declare module "bun:test" {
  export function describe(name: string, fn: () => void | Promise<void>): void;
  export function test(name: string, fn: () => void | Promise<void>): void;
  export function expect<T>(actual: T): {
    toBe(expected: unknown): void;
    toEqual(expected: unknown): void;
    toMatch(pattern: RegExp | string): void;
    toContain(expected: unknown): void;
    toBeDefined(): void;
    toBeUndefined(): void;
    toBeNull(): void;
    toBeGreaterThanOrEqual(n: number): void;
    toHaveLength(len: number): void;
  };
}
