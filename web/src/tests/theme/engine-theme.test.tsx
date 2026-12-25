import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    Document,
    type EngineOptions,
    Page,
    themeFromCss,
    View,
} from '../../index.ts'
import { notoSans } from '../fixtures.ts'
import { same } from '../same-bytes.ts'

function fixtureCss(path: string): string {
    return readFileSync(
        new URL(`../../../../fixtures/${path}`, import.meta.url),
        'utf8',
    )
}

const app = themeFromCss(fixtureCss('themes/tanstack-dummy-styles.css'), {
    source: 'web/src/styles.css',
})
const table = themeFromCss(fixtureCss('themes/rentner-table/theme.css'))

function box(className: string) {
    return (
        <Document>
            <Page size="A5">
                <View className={`h-10 ${className}`} />
            </Page>
        </Document>
    )
}

const backends = ['native', 'wasm'] as const

describe.each(backends)('themes on the %s backend', (backend) => {
    function engine(options: EngineOptions = {}) {
        return createEngine({
            fonts: [notoSans],
            backend,
            strict: true,
            ...options,
        })
    }

    test('app and sibling tokens render like their values', async () => {
        const themed = await engine({ theme: [app, table] })
        // The CSS itself is sound; only the sibling packages' imports are
        // not followed by themeFromCss() (themeFromCssFile() would).
        expect(themed.themeWarnings).toHaveLength(8)
        for (const { code, path, message } of themed.themeWarnings) {
            expect([code, path]).toEqual([
                'INVALID_THEME',
                'web/src/styles.css',
            ])
            expect(message).toMatch(
                /^`@import '@rentnerkev\/\w+\/tailwind\.css'`/,
            )
        }
        const plain = await engine()
        const pairs = [
            ['bg-primary', 'bg-[#2563eb]'],
            ['bg-rentner-accent', 'bg-[#2563eb]'],
            ['bg-rentner-surface', 'bg-[#ffffff]'],
            ['bg-paper', 'bg-[#ffffff]'],
        ] as const
        const results = await Promise.all(
            pairs.map(async ([token, value]) =>
                same(
                    await themed.render(box(token)),
                    await plain.render(box(value)),
                ),
            ),
        )
        expect(results).toEqual(pairs.map(() => true))
    })

    test('scopes and JS overrides come last', async () => {
        const css = themeFromCss(
            ':root { --rentner-surface: #181a1f } .pdf { --rentner-surface: #fdfdfd }',
            { scopes: ['.pdf'] },
        )
        const themed = await engine({
            theme: [table, css, { '--color-brand': '#0f766e' }],
        })
        const plain = await engine()
        expect(
            same(
                await themed.render(box('bg-rentner-surface')),
                await plain.render(box('bg-[#fdfdfd]')),
            ),
        ).toBe(true)
        expect(
            same(
                await themed.render(box('bg-brand')),
                await plain.render(box('bg-[#0f766e]')),
            ),
        ).toBe(true)
    })

    test('the root font size scales rem values', async () => {
        const large = await engine({ rootFontSize: 20 })
        const plain = await engine()
        // `h-10` = 2.5rem: 50px at 20px per rem.
        expect(
            same(
                await large.render(box('')),
                await plain.render(box('h-[50px]')),
            ),
        ).toBe(true)
    })

    test('broken themes warn and never throw, also in strict mode', async () => {
        const themed = await engine({
            theme: [
                themeFromCss(
                    "@import './tokens.css'; @theme { --color-bad: nope; /*",
                    { source: 'pdf.css' },
                ),
                { brand: '#fff' } as unknown as Record<`--${string}`, string>,
            ],
            rootFontSize: -1,
        })
        expect(
            themed.themeWarnings.map(({ code, path }) => `${code} ${path}`),
        ).toEqual([
            'INVALID_THEME pdf.css',
            'INVALID_THEME rootFontSize',
            'INVALID_THEME pdf.css',
            'INVALID_THEME pdf.css',
            'INVALID_THEME theme.variables',
            'INVALID_THEME pdf.css',
        ])
        expect(Object.isFrozen(themed.themeWarnings)).toBe(true)
        const result = await themed.renderDetailed(box('bg-white'))
        expect(result.warnings).toEqual([])
    })

    test('without a theme, app tokens are invalid values', async () => {
        const plain = await createEngine({ fonts: [notoSans], backend })
        expect(plain.themeWarnings).toEqual([])
        const result = await plain.renderDetailed(box('bg-primary'))
        expect(result.warnings.map(({ code }) => code)).toEqual([
            'INVALID_VALUE',
        ])
    })
})
