import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { themeFromCssFile } from '../../node.ts'
import {
    MAX_IMPORT_DEPTH,
    MAX_IMPORTS_PER_FILE,
    MAX_THEME_BYTES,
    MAX_THEME_FILE_BYTES,
} from '../../theme/theme-from-css-file.ts'
import { MAX_THEME_WARNINGS } from '../../theme/warnings.ts'

// A throwaway project: an app entry that imports Tailwind, the RentnerPDF
// tokens, a RentnerKev package's theme (a copy of fixtures/themes/rentner-table
// in node_modules), local files and files it must not read.
const fixtures = fileURLToPath(
    new URL('../../../../fixtures/', import.meta.url),
)
let project: string

function write(path: string, css: string): void {
    mkdirSync(join(project, path, '..'), { recursive: true })
    writeFileSync(join(project, path), css)
}

function paths(theme: { stylesheets: readonly { source?: string }[] }) {
    return theme.stylesheets.map(({ source }) =>
        source?.replace(/^.*?app\//, ''),
    )
}

beforeAll(() => {
    project = mkdtempSync(join(tmpdir(), 'rentnerpdf-theme-'))
    cpSync(
        join(fixtures, 'themes/rentner-table'),
        join(project, 'app/node_modules/@rentnerkev/table'),
        { recursive: true },
    )
    write('outside.css', ':root { --outside: 1 }')
    write(
        'app/src/tokens.css',
        "@import './nested/radius.css';\n:root { --rentner-surface: #fafafa }",
    )
    write('app/src/nested/radius.css', '@theme { --radius-card: 6px; }')
    write('app/src/print.css', '.rentner-pdf { --rentner-border: #cccccc }')
    write('app/src/screen.css', ':root { --rentner-border: #000000 }')
    write('app/src/cycle-a.css', "@import './cycle-b.css';")
    write('app/src/cycle-b.css', "@import './cycle-a.css';")
    write('app/src/secret.txt', 'not css')
    write(
        'app/src/styles.css',
        [
            "@import 'tailwindcss';",
            "@import '@rentnerkev/pdf/tailwind.css';",
            "@import '@rentnerkev/table/tailwind.css';",
            "@import 'tw-animate-css';",
            "@import url('https://fonts.example.com/inter.css');",
            "@import './tokens.css';",
            "@import './tokens.css';",
            "@import './print.css' print;",
            "@import './screen.css' screen;",
            "@import './cycle-a.css';",
            "@import '../../outside.css';",
            "@import './secret.txt';",
            "@import './missing.css';",
            "@import '/etc/hosts.css';",
            "@import '@rentnerkev/unknown/theme.css';",
            '@theme { --color-primary: #2563eb; }',
        ].join('\n'),
    )
})

afterAll(() => {
    rmSync(project, { recursive: true, force: true })
})

describe('themeFromCssFile', () => {
    test('reads imported files before the importer, once each', async () => {
        const theme = await themeFromCssFile(
            join(project, 'app/src/styles.css'),
        )
        expect(paths(theme)).toEqual([
            'node_modules/@rentnerkev/table/theme.css',
            'node_modules/@rentnerkev/table/tailwind.css',
            'src/nested/radius.css',
            'src/tokens.css',
            'src/print.css',
            'src/cycle-b.css',
            'src/cycle-a.css',
            'src/styles.css',
        ])
        expect(
            theme.stylesheets.every(
                ({ scopes }) =>
                    scopes.length === 1 && scopes[0] === '.rentner-pdf',
            ),
        ).toBe(true)
    })

    test('warns about the imports it refuses', async () => {
        const theme = await themeFromCssFile(
            join(project, 'app/src/styles.css'),
        )
        const messages = theme.warnings.map(({ code, message }) => {
            expect(code).toBe('INVALID_THEME')
            return message
        })
        expect(messages).toHaveLength(6)
        function has(text: string) {
            return messages.some((message) => message.includes(text))
        }
        expect(
            has(
                "'./cycle-a.css'` is not followed: it imports a file that is already being read",
            ),
        ).toBe(true)
        expect(has("'../../outside.css'` is not followed: it leaves")).toBe(
            true,
        )
        expect(has("'./secret.txt'` is not followed: only .css files")).toBe(
            true,
        )
        expect(has("'./missing.css'` is not followed")).toBe(true)
        expect(has("'/etc/hosts.css'` is not followed: absolute paths")).toBe(
            true,
        )
        expect(has("'@rentnerkev/unknown/theme.css'` is not followed")).toBe(
            true,
        )
    })

    test('a wider root allows imports outside the entry directory', async () => {
        const theme = await themeFromCssFile(
            join(project, 'app/src/styles.css'),
            { root: project, scopes: [] },
        )
        expect(
            theme.stylesheets.some(({ source }) =>
                source?.endsWith('/outside.css'),
            ),
        ).toBe(true)
        expect(theme.warnings).toHaveLength(5)
        expect(theme.stylesheets[0]?.scopes).toEqual([])
    })

    test('limits the import depth', async () => {
        for (let level = 0; level <= MAX_IMPORT_DEPTH + 1; level += 1) {
            write(`app/deep/${level}.css`, `@import './${level + 1}.css';`)
        }
        const theme = await themeFromCssFile(join(project, 'app/deep/0.css'))
        expect(theme.stylesheets).toHaveLength(MAX_IMPORT_DEPTH + 1)
        expect(theme.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining('nest deeper than'),
        ])
    })

    test('preserves depth-first order and file limits across terminal imports', async () => {
        const earlier = Array.from({ length: 46 }, (_, index) => {
            write(
                `app/terminal/earlier-${index}.css`,
                ':root { --token: early }',
            )
            return `@import './earlier-${index}.css';`
        })
        write(
            'app/terminal/0.css',
            [...earlier, "@import './1.css';"].join(' '),
        )
        for (let depth = 1; depth < MAX_IMPORT_DEPTH - 1; depth += 1) {
            write(`app/terminal/${depth}.css`, `@import './${depth + 1}.css';`)
        }
        write(
            `app/terminal/${MAX_IMPORT_DEPTH - 1}.css`,
            "@import './first.css'; @import './second.css'; @import './missing.css';",
        )
        write('app/terminal/first.css', "@import './grandchild.css';")
        write('app/terminal/second.css', ':root { --token: second }')
        const theme = await themeFromCssFile(
            join(project, 'app/terminal/0.css'),
        )
        expect(theme.stylesheets).toHaveLength(64)
        expect(paths(theme).slice(46, 49)).toEqual([
            'terminal/first.css',
            'terminal/second.css',
            `terminal/${MAX_IMPORT_DEPTH - 1}.css`,
        ])
        expect(theme.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining("'./grandchild.css'"),
            expect.stringContaining('a theme reads at most 64 files'),
        ])
    })

    test('reads admitted terminal files once and respects the remaining byte budget', async () => {
        const path = 'app/terminal-bytes'
        const entry = join(project, path, '0.css')
        for (let depth = 0; depth < MAX_IMPORT_DEPTH - 1; depth += 1) {
            write(`${path}/${depth}.css`, `@import './${depth + 1}.css';`)
        }
        write(
            `${path}/${MAX_IMPORT_DEPTH - 1}.css`,
            "@import './first.css'; @import '././first.css'; @import './second.css';",
        )
        const full = ':root { --token: full }'.padEnd(MAX_THEME_FILE_BYTES, ' ')
        write(`${path}/first.css`, full)
        write(`${path}/second.css`, "@import './grandchild.css';")

        const simple = await themeFromCssFile(entry)
        expect(paths(simple).slice(0, 2)).toEqual([
            'terminal-bytes/first.css',
            'terminal-bytes/second.css',
        ])
        expect(simple.stylesheets).toHaveLength(MAX_IMPORT_DEPTH + 2)
        expect(simple.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining("'./grandchild.css'"),
        ])

        const fill = Array.from({ length: 3 }, (_, index) => {
            write(`${path}/fill-${index}.css`, full)
            return `@import './fill-${index}.css';`
        })
        write(`${path}/0.css`, [...fill, "@import './1.css';"].join(' '))
        const tight = await themeFromCssFile(entry)
        expect(paths(tight).slice(0, 4)).toEqual([
            'terminal-bytes/fill-0.css',
            'terminal-bytes/fill-1.css',
            'terminal-bytes/fill-2.css',
            'terminal-bytes/second.css',
        ])
        expect(tight.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining(
                `the file has ${MAX_THEME_FILE_BYTES} bytes`,
            ),
            expect.stringContaining("'./grandchild.css'"),
        ])
    })

    test('recognizes the ECMAScript whitespace around import specifiers', async () => {
        write('app/whitespace/child.css', ':root { --token: child }')
        write(
            'app/whitespace/entry.css',
            "@import\u1680'./child.css'; @import\u0085'./missing.css';",
        )
        const theme = await themeFromCssFile(
            join(project, 'app/whitespace/entry.css'),
        )
        expect(paths(theme)).toEqual([
            'whitespace/child.css',
            'whitespace/entry.css',
        ])
        expect(theme.warnings).toEqual([])
    })

    test('follows a quoted url() import with parentheses in its path', async () => {
        write('app/parens/theme(v2).css', ':root { --token: v2 }')
        write('app/parens/entry.css', '@import url("./theme(v2).css") print;')
        const theme = await themeFromCssFile(
            join(project, 'app/parens/entry.css'),
        )
        expect(paths(theme)).toEqual([
            'parens/theme(v2).css',
            'parens/entry.css',
        ])
        expect(theme.warnings).toEqual([])
    })

    test('reads a relative import without ./ like Vite and Tailwind CSS', async () => {
        write('app/bare/tokens.css', '@theme { --color-brand: #0f766e; }')
        write('app/bare/styles/print.css', ':root { --token: print }')
        write(
            'app/bare/entry.css',
            [
                '@import "tokens.css";',
                "@import 'styles/print.css' print;",
                // No such file here: a package, skipped without a warning.
                "@import 'normalize.css';",
                "@import 'missing/theme.css';",
                // Still confined to the root, before the file system is asked.
                "@import 'styles/../../outside.css';",
            ].join('\n'),
        )
        const theme = await themeFromCssFile(
            join(project, 'app/bare/entry.css'),
        )
        expect(paths(theme)).toEqual([
            'bare/tokens.css',
            'bare/styles/print.css',
            'bare/entry.css',
        ])
        expect(theme.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining(
                "`@import 'styles/../../outside.css'` is not followed: it leaves",
            ),
        ])
    })

    test('skips a file larger than the per-file limit', async () => {
        const token = ':root { --rentner-surface: #ffffff }'
        write('app/large/big.css', token.padEnd(MAX_THEME_FILE_BYTES + 1, ' '))
        write('app/large/ok.css', token.padEnd(MAX_THEME_FILE_BYTES, ' '))
        write('app/large/entry.css', "@import './big.css'; @import './ok.css';")
        const theme = await themeFromCssFile(
            join(project, 'app/large/entry.css'),
        )
        expect(paths(theme)).toEqual(['large/ok.css', 'large/entry.css'])
        expect(
            theme.warnings.map(({ message, path }) => [message, path]),
        ).toEqual([
            [
                `the file has ${MAX_THEME_FILE_BYTES + 1} bytes; themes read at most ${MAX_THEME_FILE_BYTES} bytes per file and ${MAX_THEME_BYTES} in all, so it is skipped`,
                expect.stringMatching(/large\/big\.css$/),
            ],
        ])
    })

    test('stops at the limit for all files of a theme', async () => {
        const files = MAX_THEME_BYTES / MAX_THEME_FILE_BYTES
        const imports: string[] = []
        for (let index = 0; index < files; index += 1) {
            write(
                `app/budget/${index}.css`,
                `:root { --part-${index}: 1 }`.padEnd(
                    MAX_THEME_FILE_BYTES,
                    ' ',
                ),
            )
            imports.push(`@import './${index}.css';`)
        }
        write('app/budget/entry.css', imports.join(' '))
        const theme = await themeFromCssFile(
            join(project, 'app/budget/entry.css'),
        )
        // The entry's own bytes count too, so the last full-size file no longer fits.
        expect(paths(theme)).toEqual([
            ...Array.from(
                { length: files - 1 },
                (_, index) => `budget/${index}.css`,
            ),
            'budget/entry.css',
        ])
        expect(theme.warnings).toHaveLength(1)
        expect(theme.warnings[0]?.message).toStartWith('the file has ')
        expect(theme.warnings[0]?.path).toEndWith(`budget/${files - 1}.css`)
        const bytes = theme.stylesheets.reduce(
            (sum, { css }) => sum + Buffer.byteLength(css),
            0,
        )
        expect(bytes).toBeLessThanOrEqual(MAX_THEME_BYTES)
    })

    test('package imports stay inside their package', async () => {
        // Node's resolver normalizes `..` against node_modules, so these
        // read any .css file on disk before the Phase 7 review.
        write(
            'app/escape/entry.css',
            [
                "@import '@rentnerkev/../../../outside.css';",
                "@import '@rentnerkev/table/../../../../outside.css';",
                "@import '@rentnerkev/table/./theme.css';",
                "@import '@rentnerkev/table/theme.css';",
            ].join('\n'),
        )
        const theme = await themeFromCssFile(
            join(project, 'app/escape/entry.css'),
            { root: project },
        )
        expect(paths(theme)).toEqual([
            'node_modules/@rentnerkev/table/theme.css',
            'escape/entry.css',
        ])
        expect(theme.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining('only .css files of @rentnerkev packages'),
            expect.stringContaining('only .css files of @rentnerkev packages'),
            expect.stringContaining('only .css files of @rentnerkev packages'),
        ])
    })

    test('a refused path does not reveal whether it exists', async () => {
        write(
            'app/oracle/entry.css',
            "@import '../../outside.css'; @import '../../none.css';",
        )
        const theme = await themeFromCssFile(
            join(project, 'app/oracle/entry.css'),
        )
        const [existing, missing] = theme.warnings.map(({ message }) =>
            message.replace(/'[^']*'/, ''),
        )
        expect(existing).toBe(missing)
    })

    test('limits imports per file and the warnings of a theme', async () => {
        write(
            'app/many/entry.css',
            Array.from(
                { length: MAX_IMPORTS_PER_FILE + 50 },
                (_, index) => `@import './missing-${index}.css';`,
            ).join('\n'),
        )
        const theme = await themeFromCssFile(
            join(project, 'app/many/entry.css'),
        )
        expect(theme.warnings).toHaveLength(MAX_THEME_WARNINGS + 1)
        expect(theme.warnings.at(-1)?.message).toBe(
            `${MAX_IMPORTS_PER_FILE + 1 - MAX_THEME_WARNINGS} more theme warnings are not listed`,
        )
    })

    test('the entry file must exist', async () => {
        await expect(
            themeFromCssFile(join(project, 'nope.css')),
        ).rejects.toThrow()
        await expect(themeFromCssFile('')).rejects.toThrow(TypeError)
    })
})
