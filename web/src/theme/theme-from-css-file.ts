import { open, realpath, stat } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'
import type { RenderWarning } from '../engine/Types/render-result.ts'
import { appliesToPrint, cssImports, importKind } from './css-imports.ts'
import { themeScopes, themeStylesheet, themeWarning } from './theme-from-css.ts'
import type { CssImport } from './Types/css-imports.ts'
import type {
    Theme,
    ThemeFromCssFileOptions,
    ThemeStylesheet,
} from './Types/theme.ts'

/** Files one theme reads, the entry included (07 – Security). */
export const MAX_THEME_FILES = 64
/** Nesting of `@import`s below the entry file. */
export const MAX_IMPORT_DEPTH = 16
/** Bytes of one file; the engine reads at most 4 MiB of a stylesheet anyway. */
export const MAX_THEME_FILE_BYTES = 4 * 1024 * 1024
/** Bytes of all files of one theme. */
export const MAX_THEME_BYTES = 16 * 1024 * 1024

interface Reader {
    readonly scopes: readonly string[]
    readonly stylesheets: ThemeStylesheet[]
    readonly warnings: RenderWarning[]
    /** Real paths already read: diamonds are read once, cycles are cut. */
    readonly visited: Set<string>
    /** Real paths of the files being read, for cycle detection. */
    readonly stack: string[]
    bytes: number
}

/** A file path for warnings: relative to the working directory when inside it. */
const display = (path: string): string => {
    const local = relative(process.cwd(), path)
    const shown =
        local !== '' && !local.startsWith('..') && !isAbsolute(local)
            ? local
            : path
    return shown.split(sep).join('/')
}

const isInside = (directory: string, path: string): boolean => {
    const local = relative(directory, path)
    return local === '' || (!local.startsWith('..') && !isAbsolute(local))
}

/** The directory of the nearest `package.json` above a package file. */
const packageRoot = async (file: string): Promise<string> => {
    let directory = dirname(file)
    for (let level = 0; level < 8; level += 1) {
        try {
            // oxlint-disable-next-line no-await-in-loop -- each level is checked only when the one below has no package.json
            await stat(join(directory, 'package.json'))
            return directory
        } catch {
            const parent = dirname(directory)
            if (parent === directory) break
            directory = parent
        }
    }
    return dirname(file)
}

/** A file's text and byte count, or its size when it is larger than allowed. */
type LimitedRead =
    | { readonly css: string; readonly bytes: number }
    | { readonly tooLarge: string }

/**
 * Reads a file through one handle, so the size check and the read see the
 * same file: at most `limit` bytes, plus one to notice a file that grew
 * after its size was taken.
 */
const readLimited = async (
    file: string,
    limit: number,
): Promise<LimitedRead> => {
    const handle = await open(file, 'r')
    try {
        const { size } = await handle.stat()
        if (size > limit) return { tooLarge: `${size} bytes` }
        const buffer = Buffer.allocUnsafe(limit + 1)
        let read = 0
        while (read < buffer.length) {
            // oxlint-disable-next-line no-await-in-loop -- each read continues where the previous one stopped
            const { bytesRead } = await handle.read(
                buffer,
                read,
                buffer.length - read,
                read,
            )
            if (bytesRead === 0) break
            read += bytesRead
        }
        if (read > limit) return { tooLarge: `more than ${limit} bytes` }
        return { css: buffer.toString('utf8', 0, read), bytes: read }
    } finally {
        await handle.close()
    }
}

const errorText = (error: unknown): string =>
    error instanceof Error ? error.message : String(error)

/** Resolves an import to a real file path and the root its imports must stay in. */
const resolveImport = async (
    cssImport: CssImport,
    importer: string,
    root: string,
): Promise<{ file: string; root: string } | string | undefined> => {
    const { specifier } = cssImport
    switch (importKind(cssImport)) {
        case 'relative': {
            const target = specifier.split(/[?#]/, 1)[0] ?? specifier
            if (!target.toLowerCase().endsWith('.css')) {
                return `\`@import '${specifier}'\` is not followed: only .css files are read`
            }
            let file: string
            try {
                file = await realpath(resolve(dirname(importer), target))
            } catch (error) {
                return `\`@import '${specifier}'\` is not followed: ${errorText(error)}`
            }
            if (!isInside(root, file)) {
                return `\`@import '${specifier}'\` is not followed: it leaves ${display(root)} (set the \`root\` option to allow it)`
            }
            return { file, root }
        }
        case 'package': {
            if (!specifier.toLowerCase().endsWith('.css')) {
                return `\`@import '${specifier}'\` is not followed: only .css files of @rentnerkev packages are read`
            }
            let file: string
            try {
                file = await realpath(
                    createRequire(importer).resolve(specifier),
                )
            } catch (error) {
                return `\`@import '${specifier}'\` is not followed: ${errorText(error)}`
            }
            return { file, root: await packageRoot(file) }
        }
        case 'refused':
            return `\`@import '${specifier}'\` is not followed: absolute paths and file: URLs are never read; use a relative path`
        case 'built-in':
        case 'skipped':
            return undefined
    }
}

/** Reads one file and, before it, the files it imports (CSS order). */
async function readTheme(
    reader: Reader,
    file: string,
    root: string,
    depth: number,
): Promise<void> {
    reader.visited.add(file)
    reader.stack.push(file)
    const path = display(file)
    const read = await readLimited(
        file,
        Math.min(MAX_THEME_FILE_BYTES, MAX_THEME_BYTES - reader.bytes),
    )
    if ('tooLarge' in read) {
        reader.warnings.push(
            themeWarning(
                `the file has ${read.tooLarge}; themes read at most ${MAX_THEME_FILE_BYTES} bytes per file and ${MAX_THEME_BYTES} in all, so it is skipped`,
                path,
            ),
        )
        reader.stack.pop()
        return
    }
    const { css } = read
    reader.bytes += read.bytes
    for (const cssImport of cssImports(css)) {
        if (!appliesToPrint(cssImport.media)) continue
        // oxlint-disable-next-line no-await-in-loop -- imports are read one after another in CSS order
        const resolved = await resolveImport(cssImport, file, root)
        if (resolved === undefined) continue
        if (typeof resolved === 'string') {
            reader.warnings.push(themeWarning(resolved, path))
            continue
        }
        if (reader.stack.includes(resolved.file)) {
            reader.warnings.push(
                themeWarning(
                    `\`@import '${cssImport.specifier}'\` is not followed: it imports a file that is already being read (a cycle)`,
                    path,
                ),
            )
            continue
        }
        if (reader.visited.has(resolved.file)) continue
        if (depth + 1 > MAX_IMPORT_DEPTH) {
            reader.warnings.push(
                themeWarning(
                    `\`@import '${cssImport.specifier}'\` is not followed: imports nest deeper than ${MAX_IMPORT_DEPTH} levels`,
                    path,
                ),
            )
            continue
        }
        if (reader.visited.size >= MAX_THEME_FILES) {
            reader.warnings.push(
                themeWarning(
                    `\`@import '${cssImport.specifier}'\` is not followed: a theme reads at most ${MAX_THEME_FILES} files`,
                    path,
                ),
            )
            continue
        }
        // oxlint-disable-next-line no-await-in-loop -- an import's files come before the next import's
        await readTheme(reader, resolved.file, resolved.root, depth + 1)
    }
    reader.stylesheets.push(themeStylesheet(css, reader.scopes, path))
    reader.stack.pop()
}

/**
 * Reads design tokens from a CSS file and the files it imports, such as the
 * app's Tailwind CSS entry (D-22). Relative `@import`s (`./theme.css`) are
 * followed inside `root` (default: the entry's directory), and imports of
 * `@rentnerkev/*` packages (`@rentnerkev/table/theme.css`) are resolved
 * like Node resolves modules from the importing file. Tailwind itself and
 * `@rentnerkev/pdf/tailwind.css` are built into the engine; other
 * packages and URLs are never read. Only `.css` files are read, each
 * file once, with limits on file count, depth and size.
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
        warnings: [],
        visited: new Set(),
        stack: [],
        bytes: 0,
    }
    await readTheme(reader, entry, root, 0)
    return Object.freeze({
        stylesheets: Object.freeze(reader.stylesheets),
        warnings: Object.freeze(reader.warnings),
    })
}
