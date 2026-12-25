import { beforeAll, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import {
    classListPath,
    embeddedThemePath,
    loadDesignSystem,
    serializeList,
    tailwindClassList,
    tailwindCssPath,
    tailwindVariantList,
    variantListPath,
} from '../../../../scripts/tailwind/design-system.ts'
import type { DesignSystem } from '../../../../scripts/tailwind/Types/design-system.types.ts'

// `@rentnerkev/pdf/tailwind.css` inside Tailwind's own design system, as
// Tailwind CSS IntelliSense and Tailwind builds see it.
let designSystem: DesignSystem

function read(path: string) {
    return {
        path,
        base: '.',
        content: readFileSync(path, 'utf8'),
    }
}

function committed(path: string): string {
    return readFileSync(path, 'utf8').replaceAll('\r\n', '\n')
}

beforeAll(async () => {
    designSystem = await loadDesignSystem()
})

describe('tailwind.css', () => {
    test('registers the print utilities and tokens for IntelliSense', () => {
        const classes = new Set(
            designSystem.getClassList().map(([name]) => name),
        )
        for (const name of [
            'keep-with-next',
            'repeat-header',
            'widows-2',
            'orphans-3',
            'break-inside-avoid',
            'bg-paper',
            'text-ink',
            'p-page',
        ]) {
            expect(classes.has(name)).toBe(true)
        }
    })

    test('gives browsers the closest CSS', () => {
        const [keep, widows, orphans, header, arbitrary] =
            designSystem.candidatesToCss([
                'keep-with-next',
                'widows-2',
                'orphans-3',
                'repeat-header',
                'widows-[4]',
            ])
        expect(keep).toContain('break-after: avoid')
        // `inline` theme keys: plain values, no var() in the browser CSS.
        expect(widows).toContain('widows: 2')
        expect(orphans).toContain('orphans: 3')
        expect(header).toContain('display: table-header-group')
        expect(arbitrary).toContain('widows: 4')
    })

    test('adds tokens without redefining Tailwind defaults', () => {
        expect(designSystem.resolveThemeValue('--color-paper')).toBe('#ffffff')
        expect(designSystem.resolveThemeValue('--spacing-page')).toBe('20mm')
        expect(designSystem.resolveThemeValue('--font-sans')).toContain(
            'Segoe UI',
        )
    })

    test('knows the print units and variants used in PDFs', () => {
        const [width, text, printOnly, odd] = designSystem.candidatesToCss([
            'w-[42mm]',
            'text-[10pt]',
            'print:hidden',
            'odd:bg-gray-50',
        ])
        expect(width).toContain('width: 42mm')
        expect(text).toContain('font-size: 10pt')
        expect(printOnly).toContain('@media print')
        expect(odd).toContain(':nth-child(odd)')
    })

    test('builds with Tailwind into CSS that uses only the stubs it needs', async () => {
        const { compile } = (await import('tailwindcss')) as unknown as {
            compile: (
                css: string,
                options: {
                    base: string
                    loadStylesheet: (
                        id: string,
                        base: string,
                    ) => Promise<{
                        path: string
                        base: string
                        content: string
                    }>
                },
            ) => Promise<{ build: (candidates: string[]) => string }>
        }
        const require = createRequire(import.meta.url)
        const compiler = await compile(
            `@import 'tailwindcss';\n@import '@rentnerkev/pdf/tailwind.css';`,
            {
                base: '.',
                loadStylesheet: async (id) =>
                    id === '@rentnerkev/pdf/tailwind.css'
                        ? read(tailwindCssPath)
                        : read(
                              require.resolve(
                                  id === 'tailwindcss'
                                      ? 'tailwindcss/index.css'
                                      : id,
                              ),
                          ),
            },
        )
        const css = compiler.build(['keep-with-next', 'p-4'])
        expect(css).toContain('.keep-with-next')
        expect(css).not.toContain('.repeat-header')
        expect(css).not.toContain('--color-paper')
    })
})

describe('Tailwind fixtures (otherwise run `bun run fixtures:tailwind`)', () => {
    test('the engine embeds the installed Tailwind theme unchanged', () => {
        const require = createRequire(import.meta.url)
        expect(committed(embeddedThemePath)).toBe(
            committed(require.resolve('tailwindcss/theme.css')),
        )
    })

    test('the class list matches the installed Tailwind', async () => {
        expect(
            serializeList(
                'every class IntelliSense suggests',
                await tailwindClassList(designSystem),
            ),
        ).toBe(committed(classListPath))
    })

    test('the variant list matches the installed Tailwind', async () => {
        expect(
            serializeList(
                'every variant',
                await tailwindVariantList(designSystem),
            ),
        ).toBe(committed(variantListPath))
    })
})
