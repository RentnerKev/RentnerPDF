import { Glob, fileURLToPath } from 'bun'
import { relative, resolve } from 'node:path'

export const root = fileURLToPath(new URL('../../', import.meta.url))

/** A path relative to the repository, with `/` on every platform. */
export const repositoryPath = (path: string): string =>
    relative(root, resolve(root, path)).replaceAll('\\', '/')

const list = (pattern: string): string[] =>
    Array.from(new Glob(pattern).scanSync(root), repositoryPath).toSorted()

export const rustSources = (): string[] => list('core/src/**/*.rs')

/**
 * The TypeScript package without its tests, the WebAssembly build output and
 * declaration files, which hold no code.
 */
export const typeScriptSources = (): string[] =>
    list('web/src/**/*.{ts,tsx,cjs,mjs}').filter(
        (file) =>
            !/^web\/src\/(?:tests|wasm\/pkg)\//.test(file) &&
            !/\.d\.c?ts$/.test(file),
    )
