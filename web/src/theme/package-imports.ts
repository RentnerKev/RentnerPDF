import { readFile, realpath } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, join } from 'node:path'
import { isInside } from './paths.ts'
import type {
    PackageImport,
    ResolvedImport,
} from './Types/css-imports.types.ts'

/** `@rentnerkev/<name>/<path>`; the name as npm allows it. */
const PACKAGE_SPECIFIER = /^@rentnerkev\/([a-z0-9][a-z0-9._-]*)\/(.+)$/i

/** How far up from an imported file its `package.json` may be. */
const MAX_PACKAGE_LEVELS = 8

/** Bytes of a `package.json` that are read to check its name. */
const MAX_MANIFEST_BYTES = 256 * 1024

/**
 * The package and file of an `@rentnerkev/*` import; `undefined` for
 * specifiers with empty, `.` or `..` segments or backslashes, which could
 * leave the package (Node's resolver normalizes them against
 * `node_modules`).
 */
function parsePackageImport(specifier: string): PackageImport | undefined {
    const match = PACKAGE_SPECIFIER.exec(specifier)
    const name = match?.[1]
    const path = match?.[2]
    if (name === undefined || path === undefined || path.includes('\\')) {
        return undefined
    }
    const segments = path.split('/')
    if (
        segments.some(
            (segment) => segment === '' || segment === '.' || segment === '..',
        )
    ) {
        return undefined
    }
    return { name: `@rentnerkev/${name}`, path }
}

/** The name in a `package.json`, or `undefined` if it cannot be read. */
const manifestName = async (directory: string): Promise<string | undefined> => {
    try {
        const text = await readFile(join(directory, 'package.json'), 'utf8')
        if (text.length > MAX_MANIFEST_BYTES) return undefined
        const manifest: unknown = JSON.parse(text)
        if (typeof manifest !== 'object' || manifest === null) return undefined
        const name: unknown = Reflect.get(manifest, 'name')
        return typeof name === 'string' ? name : undefined
    } catch {
        return undefined
    }
}

/** Reuses Node resolvers and manifest names for one theme load. */
export function packageImportResolver() {
    const requires = new Map<string, ReturnType<typeof createRequire>>()
    const names = new Map<string, Promise<string | undefined>>()
    const getName = (directory: string) => {
        let name = names.get(directory)
        if (name === undefined) {
            name = manifestName(directory)
            if (names.size < 512) names.set(directory, name)
        }
        return name
    }

    return async (specifier: string, importer: string) =>
        resolvePackageImport(specifier, importer, requires, getName)
}

/**
 * Resolves an `@rentnerkev/*` CSS import like Node from the importing file
 * and confines it to that package: the resolved real path must be a `.css`
 * file inside the directory of the nearest `package.json` that names the
 * package. Returns the file and that directory, or why it is refused.
 */
async function resolvePackageImport(
    specifier: string,
    importer: string,
    requires: Map<string, ReturnType<typeof createRequire>>,
    getName: (directory: string) => Promise<string | undefined>,
): Promise<ResolvedImport | string> {
    const parsed = parsePackageImport(specifier)
    if (parsed === undefined || !parsed.path.toLowerCase().endsWith('.css')) {
        return 'only .css files of @rentnerkev packages are read'
    }
    let file: string
    try {
        let require = requires.get(importer)
        if (require === undefined) {
            require = createRequire(importer)
            requires.set(importer, require)
        }
        file = await realpath(require.resolve(specifier))
    } catch {
        return 'the package or file is not installed'
    }
    if (!file.toLowerCase().endsWith('.css')) {
        return 'only .css files of @rentnerkev packages are read'
    }
    let directory = dirname(file)
    for (let level = 0; level < MAX_PACKAGE_LEVELS; level += 1) {
        // eslint-disable-next-line no-await-in-loop -- each level is checked only when the one below has no matching package.json
        const name = await getName(directory)
        if (name !== undefined) {
            return name === parsed.name && isInside(directory, file, 'portable')
                ? { file, root: directory }
                : `it resolves outside the package ${parsed.name}`
        }
        const parent = dirname(directory)
        if (parent === directory) break
        directory = parent
    }
    return `it resolves outside the package ${parsed.name}`
}
