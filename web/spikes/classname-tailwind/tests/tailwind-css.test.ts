import { beforeAll, describe, expect, test } from 'bun:test'

import { loadDesignSystem } from '../src/design-system.ts'

type DesignSystem = Awaited<ReturnType<typeof loadDesignSystem>>

let designSystem: DesignSystem

beforeAll(async () => {
    designSystem = await loadDesignSystem()
})

describe('tailwind.css prototype', () => {
    test('registers the print utilities for IntelliSense', () => {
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

    test('compiles the stubs to the closest browser CSS', () => {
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
        const [page] = designSystem.candidatesToCss(['px-page'])
        expect(page).toContain('var(--spacing-page)')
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
})
