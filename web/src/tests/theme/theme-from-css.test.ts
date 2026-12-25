import { describe, expect, test } from 'bun:test'
import { DEFAULT_THEME_SCOPES, themeFromCss } from '../../index.ts'
import {
    appliesToPrint,
    cssImports,
    importKind,
} from '../../theme/css-imports.ts'
import { normalizeTheme } from '../../theme/normalize.ts'

function kind(specifier: string, url = false) {
    return importKind({ specifier, url, media: '' })
}

describe('themeFromCss', () => {
    test('keeps the CSS with the default scope as plain, frozen data', () => {
        const css = '@theme { --color-brand: #0f766e; }'
        const theme = themeFromCss(css)
        expect(theme).toEqual({
            stylesheets: [{ css, scopes: ['.rentner-pdf'] }],
            warnings: [],
        })
        expect(DEFAULT_THEME_SCOPES).toEqual(['.rentner-pdf'])
        expect(Object.isFrozen(theme)).toBe(true)
        expect(Object.isFrozen(theme.stylesheets[0])).toBe(true)
        expect(JSON.parse(JSON.stringify(theme))).toEqual(theme)
    })

    test('takes scopes and a source name', () => {
        const theme = themeFromCss(':root {}', {
            scopes: ['.pdf', '[data-pdf]'],
            source: 'src/pdf.css',
        })
        expect(theme.stylesheets).toEqual([
            {
                css: ':root {}',
                scopes: ['.pdf', '[data-pdf]'],
                source: 'src/pdf.css',
            },
        ])
        expect(themeFromCss('', { scopes: [] }).stylesheets[0]?.scopes).toEqual(
            [],
        )
    })

    test('warns about imports it does not follow', () => {
        const theme = themeFromCss(
            `@import 'tailwindcss';
             @import '@rentnerkev/pdf/tailwind.css';
             @import './tokens.css';
             @import '@rentnerkev/table/theme.css';
             @import url('https://fonts.example.com/css');
             @theme { --color-brand: #0f766e; }`,
            { source: 'app.css' },
        )
        expect(theme.warnings.map(({ code, path }) => [code, path])).toEqual([
            ['INVALID_THEME', 'app.css'],
            ['INVALID_THEME', 'app.css'],
        ])
        expect(theme.warnings[0]?.message).toContain("'./tokens.css'")
        expect(theme.warnings[1]?.message).toContain('themeFromCssFile()')
    })

    test('warns about a relative import written without ./', () => {
        const theme = themeFromCss(
            `@import "tokens.css"; @import 'tw-animate-css';`,
        )
        expect(theme.warnings.map(({ message }) => message)).toEqual([
            expect.stringContaining(
                "`@import 'tokens.css'` is not followed by themeFromCss()",
            ),
        ])
    })

    test('rejects wrong argument types', () => {
        expect(() => themeFromCss(42 as unknown as string)).toThrow(TypeError)
        expect(() =>
            themeFromCss('', { scopes: '.pdf' as unknown as string[] }),
        ).toThrow(TypeError)
    })
})

describe('cssImports', () => {
    test('finds top-level imports with their conditions', () => {
        const imports = cssImports(`
            /* @import 'commented.css'; */
            @charset "utf-8";
            @import "tailwindcss" source(none);
            @import './print.css' print;
            @import url(./screen.css) screen and (min-width: 40rem);
            @import url("./layered.css") layer(base) supports(display: grid);
            @IMPORT './upper.css';
            .a { content: "@import 'in-string.css';" }
            @media print { @import './nested.css'; }
        `)
        expect(imports).toEqual([
            { specifier: 'tailwindcss', url: false, media: '' },
            { specifier: './print.css', url: false, media: 'print' },
            {
                specifier: './screen.css',
                url: true,
                media: 'screen and (min-width: 40rem)',
            },
            { specifier: './layered.css', url: true, media: '' },
            { specifier: './upper.css', url: false, media: '' },
        ])
    })

    test('reads a quoted url() argument that contains parentheses', () => {
        expect(
            cssImports(
                `@import url("./theme(v2).css") print;\n@import url( './a)b.css' ) layer(base) screen;`,
            ),
        ).toEqual([
            { specifier: './theme(v2).css', url: true, media: 'print' },
            { specifier: './a)b.css', url: true, media: 'screen' },
        ])
    })

    test('survives broken input', () => {
        expect(cssImports("@import 'open")).toEqual([
            { specifier: 'open', url: false, media: '' },
        ])
        expect(cssImports('@import url(;')).toEqual([])
        expect(cssImports('/* open')).toEqual([])
        expect(cssImports('@import')).toEqual([])
    })

    test('classifies specifiers', () => {
        expect(kind('./a.css')).toBe('relative')
        expect(kind('../a.css')).toBe('relative')
        expect(kind('a.css', true)).toBe('relative')
        expect(kind('@rentnerkev/table/theme.css')).toBe('package')
        expect(kind('tailwindcss')).toBe('built-in')
        expect(kind('tailwindcss/theme.css')).toBe('built-in')
        expect(kind('@rentnerkev/pdf/tailwind.css')).toBe('built-in')
        expect(kind('tokens.css')).toBe('bare')
        expect(kind('styles/tokens.css?v=2')).toBe('bare')
        expect(kind('normalize.css')).toBe('bare')
        expect(kind('@scope/package/theme.css')).toBe('skipped')
        expect(kind('tw-animate-css')).toBe('skipped')
        expect(kind('https://example.com/a.css', true)).toBe('skipped')
        expect(kind('/etc/a.css')).toBe('refused')
        expect(kind('C:\\a.css')).toBe('refused')
        expect(kind('file:///etc/a.css', true)).toBe('refused')
    })

    test('applies print and all media only', () => {
        expect(appliesToPrint('')).toBe(true)
        expect(appliesToPrint('print')).toBe(true)
        expect(appliesToPrint('only print')).toBe(true)
        expect(appliesToPrint('screen, print')).toBe(true)
        expect(appliesToPrint('all')).toBe(true)
        expect(appliesToPrint('screen')).toBe(false)
        expect(appliesToPrint('print and (orientation: landscape)')).toBe(false)
    })
})

describe('normalizeTheme', () => {
    test('puts every stylesheet before every override', () => {
        const app = themeFromCss('@theme { --color-a: red; }')
        const other = themeFromCss(':root { --b: 1 }', { scopes: [] })
        const normalized = normalizeTheme(
            [{ '--color-a': 'blue' }, app, { '--spacing': 2 }, other],
            undefined,
        )
        expect(normalized.backend).toEqual({
            stylesheets: [...app.stylesheets, ...other.stylesheets],
            variables: [
                ['--color-a', 'blue'],
                ['--spacing', '2'],
            ],
            rootFontSize: undefined,
        })
    })

    test('leaves the built-in theme alone without input', () => {
        expect(normalizeTheme(undefined, undefined).backend).toBeUndefined()
        expect(normalizeTheme([], undefined).backend).toBeUndefined()
        expect(normalizeTheme(undefined, 20).backend).toEqual({
            stylesheets: [],
            variables: [],
            rootFontSize: 20,
        })
    })

    test('rejects values that are not CSS text', () => {
        expect(() =>
            normalizeTheme({ '--a': {} as unknown as string }, undefined),
        ).toThrow(TypeError)
        expect(() => normalizeTheme({ '--a': Number.NaN }, undefined)).toThrow(
            TypeError,
        )
        expect(() =>
            normalizeTheme([null as unknown as { '--a': string }], undefined),
        ).toThrow(TypeError)
        expect(() =>
            normalizeTheme(undefined, '16px' as unknown as number),
        ).toThrow(TypeError)
    })
})
