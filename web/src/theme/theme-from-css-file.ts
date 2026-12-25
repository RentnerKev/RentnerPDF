import { open, realpath } from 'node:fs/promises'
import { dirname, isAbsolute, relative, resolve, sep } from 'node:path'
import { appliesToPrint, cssImports, importKind } from './css-imports.ts'
import { packageImportResolver } from './package-imports.ts'
import { isInside } from './paths.ts'
import { themeScopes, themeStylesheet } from './theme-from-css.ts'
import type {
    CssImport,
    ImportKind,
    ResolvedImport,
} from './Types/css-imports.types.ts'
import type {
    Theme,
    ThemeFromCssFileOptions,
    ThemeStylesheet,
    ThemeWarningList,
} from './Types/theme.types.ts'
import { themeWarningList } from './warnings.ts'

/** Files one theme reads, the entry included (07 – Security). */
const MAX_THEME_FILES = 64
/** Nesting of `@import`s below the entry file. */
export const MAX_IMPORT_DEPTH = 16
/** Bytes of one file; the engine reads at most 4 MiB of a stylesheet anyway. */
export const MAX_THEME_FILE_BYTES = 4 * 1024 * 1024
/** Bytes of all files of one theme. */
export const MAX_THEME_BYTES = 16 * 1024 * 1024
/** `@import` rules of one file that are followed; the rest are not resolved. */
export const MAX_IMPORTS_PER_FILE = 256

interface Reader {
    readonly scopes: readonly string[]
    readonly stylesheets: ThemeStylesheet[]
    readonly warnings: ThemeWarningList
    /** Real paths already read: diamonds are read once, cycles are cut. */
    readonly visited: Set<string>
    /** Real paths of the files being read, for cycle detection. */
    readonly stack: string[]
    resolvePackage?: ReturnType<typeof packageImportResolver>
    bytes: number
}

/** A file path for warnings: relative to the working directory when inside it. */
function display(path: string): string {
    const local = relative(process.cwd(), path)
    const shown =
        local !== '' && !local.startsWith('..') && !isAbsolute(local)
            ? local
            : path
    return shown.split(sep).join('/')
}

/** A file's text and byte count, or why it is not read. */
type LimitedRead =
    | { readonly css: string; readonly bytes: number }
    | { readonly refused: string }

/**
 * Reads a regular file through one handle, so the size check and the read
 * see the same file: at most `limit` bytes, plus one to notice a file that
 * grew after its size was taken.
 */
async function readLimited(file: string, limit: number): Promise<LimitedRead> {
    const handle = await open(file, 'r')
    try {
        const stats = await handle.stat()
        if (!stats.isFile()) return { refused: 'it is not a regular file' }
        function tooLarge(size: string) {
            return {
                refused: `the file has ${size}; themes read at most ${MAX_THEME_FILE_BYTES} bytes per file and ${MAX_THEME_BYTES} in all, so it is skipped`,
            }
        }
        if (stats.size > limit) return tooLarge(`${stats.size} bytes`)
        let buffer = Buffer.allocUnsafe(stats.size + 1)
        let read = 0
        while (read <= limit) {
            if (read === buffer.length) {
                const next = Buffer.allocUnsafe(
                    Math.min(limit + 1, Math.max(4096, buffer.length * 2)),
                )
                buffer.copy(next)
                buffer = next
            }
            // eslint-disable-next-line no-await-in-loop -- each read continues where the previous one stopped
            const { bytesRead } = await handle.read(
                buffer,
                read,
                buffer.length - read,
                read,
            )
            if (bytesRead === 0) break
            read += bytesRead
        }
        if (read > limit) return tooLarge(`more than ${limit} bytes`)
        return { css: buffer.toString('utf8', 0, read), bytes: read }
    } finally {
        await handle.close()
    }
}

/** An error's code (`ENOENT`) without the paths its message contains. */
function errorCode(error: unknown): string {
    const code: unknown =
        typeof error === 'object' && error !== null
            ? Reflect.get(error, 'code')
            : undefined
    return typeof code === 'string' ? code : 'unknown error'
}

async function readImport(file: string, limit: number): Promise<LimitedRead> {
    try {
        return await readLimited(file, limit)
    } catch (error) {
        return { refused: `the file cannot be read (${errorCode(error)})` }
    }
}

/**
 * Resolves an import to a real file and the root its imports must stay in,
 * to the reason it is not followed, or to `null` for a bare name without a
 * file next to the importer: a package, skipped without a warning.
 */
async function resolveImport(
    reader: Reader,
    specifier: string,
    kind: Exclude<ImportKind, 'built-in' | 'skipped'>,
    importer: string,
    root: string,
): Promise<ResolvedImport | string | null> {
    function refused(reason: string) {
        return `\`@import '${specifier}'\` is not followed: ${reason}`
    }
    switch (kind) {
        case 'relative':
        case 'bare': {
            const target = specifier.split(/[?#]/, 1)[0] ?? specifier
            if (!target.toLowerCase().endsWith('.css')) {
                return refused('only .css files are read')
            }
            const leaves = refused(
                `it leaves ${display(root)} (set the \`root\` option to allow it)`,
            )
            // Checked before the file system is asked, so a refused path
            // does not reveal whether it exists; symlinks are checked below.
            const path = resolve(dirname(importer), target)
            if (!isInside(root, path)) return leaves
            let file: string
            try {
                file = await realpath(path)
            } catch (error) {
                const code = errorCode(error)
                if (
                    kind === 'bare' &&
                    (code === 'ENOENT' || code === 'ENOTDIR')
                )
                    return null
                return refused(`the file cannot be read (${code})`)
            }
            return isInside(root, file) ? { file, root } : leaves
        }
        case 'package': {
            reader.resolvePackage ??= packageImportResolver()
            const resolved = await reader.resolvePackage(specifier, importer)
            return typeof resolved === 'string' ? refused(resolved) : resolved
        }
        case 'refused':
            return refused(
                'absolute paths and file: URLs are never read; use a relative path',
            )
    }
}

interface TerminalImports {
    readonly resolved: ReadonlyMap<CssImport, ResolvedImport | string | null>
    readonly reads?: ReadonlyMap<string, LimitedRead>
}

/**
 * At the depth limit, each sibling can consume at most one file slot.
 * Resolve a small group together when every slot is available. If each
 * file has its full byte allowance, read them together too. Warnings and
 * stylesheets are applied in CSS order.
 */
async function prepareTerminalImports(
    reader: Reader,
    imports: readonly CssImport[],
    importer: string,
    root: string,
): Promise<TerminalImports | undefined> {
    const width = Math.min(
        3,
        MAX_IMPORTS_PER_FILE,
        MAX_THEME_FILES - reader.visited.size,
    )
    if (width < 2) return undefined

    const batch: {
        cssImport: CssImport
        kind: Exclude<ImportKind, 'built-in' | 'skipped'>
    }[] = []
    for (const cssImport of imports) {
        if (!appliesToPrint(cssImport.media)) continue
        const kind = importKind(cssImport)
        if (kind === 'built-in' || kind === 'skipped') continue
        batch.push({ cssImport, kind })
        if (batch.length === width) break
    }
    if (batch.length < 2) return undefined
    const resolved = new Map(
        await Promise.all(
            batch.map(
                async ({ cssImport, kind }) =>
                    [
                        cssImport,
                        await resolveImport(
                            reader,
                            cssImport.specifier,
                            kind,
                            importer,
                            root,
                        ),
                    ] as const,
            ),
        ),
    )
    const files = new Set<string>()
    for (const result of resolved.values()) {
        // visited includes the current import stack.
        if (
            result !== null &&
            typeof result !== 'string' &&
            !reader.visited.has(result.file)
        )
            files.add(result.file)
    }
    const available = MAX_THEME_BYTES - reader.bytes
    if (files.size < 2 || available < files.size * MAX_THEME_FILE_BYTES) {
        return { resolved }
    }
    const reads = new Map(
        await Promise.all(
            Array.from(
                files,
                async (file) =>
                    [
                        file,
                        await readImport(file, MAX_THEME_FILE_BYTES),
                    ] as const,
            ),
        ),
    )
    return { resolved, reads }
}

/** Reads one file and, before it, the files it imports (CSS order). */
async function readTheme(
    reader: Reader,
    file: string,
    root: string,
    depth: number,
    prepared?: LimitedRead,
): Promise<void> {
    reader.visited.add(file)
    reader.stack.push(file)
    try {
        await readFile(reader, file, root, depth, prepared)
    } finally {
        reader.stack.pop()
    }
}

async function readFile(
    reader: Reader,
    file: string,
    root: string,
    depth: number,
    prepared?: LimitedRead,
): Promise<void> {
    const path = display(file)
    const limit = Math.min(MAX_THEME_FILE_BYTES, MAX_THEME_BYTES - reader.bytes)
    const read =
        prepared ??
        (depth === 0
            ? await readLimited(file, limit)
            : await readImport(file, limit))
    if ('refused' in read) {
        reader.warnings.add(read.refused, path)
        return
    }
    const { css } = read
    reader.bytes += read.bytes
    const imports = cssImports(css)
    const terminal =
        depth + 1 === MAX_IMPORT_DEPTH && imports.length >= 2
            ? await prepareTerminalImports(reader, imports, file, root)
            : undefined
    let followed = 0
    for (const cssImport of imports) {
        if (!appliesToPrint(cssImport.media)) continue
        const kind = importKind(cssImport)
        if (kind === 'built-in' || kind === 'skipped') continue
        const { specifier } = cssImport
        followed += 1
        if (followed > MAX_IMPORTS_PER_FILE) {
            reader.warnings.add(
                `the file has more than ${MAX_IMPORTS_PER_FILE} @import rules; the rest are not followed`,
                path,
            )
            break
        }
        function notFollowed(reason: string) {
            reader.warnings.add(
                `\`@import '${specifier}'\` is not followed: ${reason}`,
                path,
            )
        }
        // The limits are checked before an import is resolved, so a file
        // with thousands of imports cannot make the file system work.
        if (depth + 1 > MAX_IMPORT_DEPTH) {
            notFollowed(`imports nest deeper than ${MAX_IMPORT_DEPTH} levels`)
            continue
        }
        if (reader.visited.size >= MAX_THEME_FILES) {
            notFollowed(`a theme reads at most ${MAX_THEME_FILES} files`)
            continue
        }
        let resolved = terminal?.resolved.get(cssImport)
        if (resolved === undefined) {
            // eslint-disable-next-line no-await-in-loop -- DFS determines admission for the next import
            resolved = await resolveImport(reader, specifier, kind, file, root)
        }
        if (resolved === null) continue
        if (typeof resolved === 'string') {
            reader.warnings.add(resolved, path)
            continue
        }
        if (reader.stack.includes(resolved.file)) {
            notFollowed(
                'it imports a file that is already being read (a cycle)',
            )
            continue
        }
        if (reader.visited.has(resolved.file)) continue
        // eslint-disable-next-line no-await-in-loop -- an import's files come before the next import's
        await readTheme(
            reader,
            resolved.file,
            resolved.root,
            depth + 1,
            terminal?.reads?.get(resolved.file),
        )
    }
    reader.stylesheets.push(themeStylesheet(css, reader.scopes, path))
}

/**
 * Reads design tokens from a CSS file and the files it imports, such as the
 * app's Tailwind CSS entry (D-22). Relative `@import`s (`./theme.css`, or
 * `theme.css` when that file exists) are followed inside `root` (default:
 * the entry's directory), and imports of `@rentnerkev/*` packages
 * (`@rentnerkev/table/theme.css`) are resolved like Node resolves modules
 * from the importing file and confined to that package. Tailwind itself and `@rentnerkev/pdf/tailwind.css` are built
 * into the engine; other packages and URLs are never read. Only regular
 * `.css` files are read, each file once, with limits on file count,
 * imports, depth and size.
 *
 * ```ts
 * import { themeFromCssFile } from '@rentnerkev/pdf/node'
 *
 * const engine = await createEngine({
 *     theme: await themeFromCssFile('src/styles.css'),
 * })
 * ```
 *
 * The entry file must exist; problems with imported files and the CSS are
 * warnings (`theme.warnings`, `engine.themeWarnings`).
 */
export async function themeFromCssFile(
    path: string,
    options: ThemeFromCssFileOptions = {},
): Promise<Theme> {
    if (typeof path !== 'string' || path === '') {
        throw new TypeError('themeFromCssFile() expects a file path')
    }
    const entry = await realpath(resolve(path))
    const root =
        options.root === undefined
            ? dirname(entry)
            : await realpath(resolve(options.root))
    const reader: Reader = {
        scopes: themeScopes(options.scopes),
        stylesheets: [],
        warnings: themeWarningList(),
        visited: new Set(),
        stack: [],
        bytes: 0,
    }
    await readTheme(reader, entry, root, 0)
    return Object.freeze({
        stylesheets: Object.freeze(reader.stylesheets),
        warnings: reader.warnings.list(),
    })
}
