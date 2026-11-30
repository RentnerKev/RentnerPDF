import { describe, expect, test } from 'bun:test'
import { extendTailwindMerge, twMerge } from 'tailwind-merge'

import { cn } from '../src/cn.ts'
import {
    appTwMerge,
    buildMergeFixture,
    mergeFixturePath,
    serializeMergeFixture,
} from '../src/merge-fixture.ts'
import { isLineCount, rentnerPdfMergeConfig } from '../src/tailwind-merge.ts'
import type { RentnerPdfClassGroupId } from '../src/Types/merge-config.types.ts'

describe('merge fixture', () => {
    test('matches the installed tailwind-merge output', async () => {
        const committed = await Bun.file(mergeFixturePath).text()
        expect(serializeMergeFixture(buildMergeFixture())).toBe(committed)
    })

    test('documents where plain twMerge needs the app theme', () => {
        const fixture = buildMergeFixture()
        const themed = fixture.cases.filter((entry) => entry.needsThemeConfig)
        expect(themed.length).toBeGreaterThan(0)
        for (const entry of themed) {
            expect(entry.merged).not.toBe(entry.mergedWithConfig)
            expect(entry.mergedWithConfig).toBe(entry.input)
        }
    })
})

describe('rentnerPdfMergeConfig', () => {
    const merge = extendTailwindMerge<RentnerPdfClassGroupId>(
        rentnerPdfMergeConfig,
    )

    test('dedupes print utilities', () => {
        expect(merge('widows-2 widows-3')).toBe('widows-3')
        expect(merge('orphans-[2] orphans-4')).toBe('orphans-4')
        expect(merge('break-after-page keep-with-next')).toBe('keep-with-next')
        expect(merge('keep-with-next break-after-avoid-page')).toBe(
            'break-after-avoid-page',
        )
        expect(merge('repeat-header repeat-header')).toBe('repeat-header')
    })

    test('is optional: plain twMerge keeps unknown print utilities', () => {
        expect(twMerge('widows-2 widows-3')).toBe('widows-2 widows-3')
        expect(twMerge('break-after-page keep-with-next')).toBe(
            'break-after-page keep-with-next',
        )
    })

    test('keeps Tailwind behavior for everything else', () => {
        expect(merge('p-2 p-4 text-sm text-brand bg-red-500/50 bg-paper')).toBe(
            'p-4 text-sm text-brand bg-paper',
        )
        expect(merge('w-[42mm] w-full text-[10pt] text-xs')).toBe(
            'w-full text-xs',
        )
    })

    test('combines with an app config', () => {
        expect(appTwMerge('text-title text-red-500 widows-2 widows-3')).toBe(
            'text-title text-red-500 widows-3',
        )
    })

    test('validates line counts', () => {
        expect(isLineCount('2')).toBe(true)
        expect(isLineCount('[3]')).toBe(true)
        expect(isLineCount('two')).toBe(false)
        expect(isLineCount('[2.5]')).toBe(false)
    })
})

describe('cn', () => {
    test('works with clsx inputs and print utilities', () => {
        const overdue = true
        expect(
            cn(
                'px-2 py-1 text-sm widows-2',
                { 'text-red-600 font-semibold': overdue, italic: !overdue },
                ['odd:bg-gray-50', undefined, false],
                'widows-3 px-4',
            ),
        ).toBe(
            'py-1 text-sm text-red-600 font-semibold odd:bg-gray-50 widows-3 px-4',
        )
    })
})
