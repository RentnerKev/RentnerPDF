import { Glob, fileURLToPath } from 'bun'
import { relative, resolve } from 'node:path'

export const root = fileURLToPath(new URL('../../', import.meta.url))

/** A path relative to the repository, with `/` on every platform. */
export function repositoryPath(path: string): string {
    return relative(root, resolve(root, path)).replaceAll('\\', '/')
}

function list(pattern: string): string[] {
    return Array.from(
        new Glob(pattern).scanSync(root),
        repositoryPath,
    ).toSorted()
}

export function rustSources(): string[] {
    return list('core/src/**/*.rs')
}

/**
 * The TypeScript package without its tests, the WebAssembly build output and
 * declaration files, which hold no code.
 */
export function typeScriptSources(): string[] {
    return list('web/src/**/*.{ts,tsx,cjs,mjs}').filter(
        (file) =>
            !/^web\/src\/(?:tests|wasm\/pkg)\//.test(file) &&
            !/\.d\.c?ts$/.test(file),
    )
}
