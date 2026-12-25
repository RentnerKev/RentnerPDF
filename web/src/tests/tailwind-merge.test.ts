import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { type ClassValue, clsx } from 'clsx'
import { extendTailwindMerge, twMerge } from 'tailwind-merge'
import {
    appTwMerge,
    buildMergeFixture,
    mergeFixturePath,
    serializeMergeFixture,
} from '../../../scripts/tailwind/merge-fixture.ts'
import {
    isLineCount,
    type RentnerPdfClassGroupId,
    rentnerPdfMergeConfig,
} from '../tailwind-merge.ts'

// The usual `cn()` helper of React + Tailwind projects, extended with the
// RentnerPDF print utilities.
const merge = extendTailwindMerge<RentnerPdfClassGroupId>(rentnerPdfMergeConfig)
function cn(...inputs: ClassValue[]): string {
    return merge(clsx(inputs))
}

describe('merge fixture', () => {
    test('matches the installed tailwind-merge (otherwise run `bun run fixtures:tailwind`)', () => {
        expect(serializeMergeFixture(buildMergeFixture())).toBe(
            readFileSync(mergeFixturePath, 'utf8').replaceAll('\r\n', '\n'),
        )
    })

    // The Rust merge test checks that the configured result computes like the
    // input and the plain one does not.
    test('documents where plain twMerge needs the configured merge', () => {
        const configured = buildMergeFixture().cases.filter(
            (entry) => entry.needsThemeConfig,
        )
        expect(configured.length).toBeGreaterThan(0)
        for (const entry of configured) {
            expect(entry.merged).not.toBe(entry.mergedWithConfig)
        }
    })

    test('keeps a leading before a font size, as Tailwind CSS v4 does', () => {
        expect(cn('leading-6 text-sm')).toBe('leading-6 text-sm')
        expect(cn('leading-6 text-sm/7')).toBe('text-sm/7')
    })
})

describe('rentnerPdfMergeConfig', () => {
    test('dedupes the print utilities', () => {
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

    test('validates line counts like the engine', () => {
        expect(isLineCount('2')).toBe(true)
        expect(isLineCount('[3]')).toBe(true)
        expect(isLineCount('0')).toBe(false)
        expect(isLineCount('two')).toBe(false)
        expect(isLineCount('[2.5]')).toBe(false)
    })

    test('is plain data that ships without tailwind-merge', () => {
        const source = readFileSync(
            new URL('../tailwind/merge-config.ts', import.meta.url),
            'utf8',
        )
        expect(source).not.toMatch(/^import .*'tailwind-merge'/m)
        expect(Object.keys(rentnerPdfMergeConfig.extend.classGroups)).toEqual([
            'break-after',
            'rentnerpdf-widows',
            'rentnerpdf-orphans',
            'rentnerpdf-repeat-header',
        ])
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
