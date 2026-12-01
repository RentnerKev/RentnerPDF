import type { RentnerPdfMergeConfig } from './Types/merge-config.ts'

/** A line count for `widows-*` and `orphans-*`: `widows-2` or `widows-[3]`. */
export function isLineCount(classPart: string): boolean {
    return /^(?:[1-9]\d*|\[[1-9]\d*\])$/.test(classPart)
}

/**
 * A plain config object for tailwind-merge's `extendTailwindMerge` that
 * registers RentnerPDF's print utilities, so `twMerge` dedupes them like
 * Tailwind's own classes. It has no dependency on tailwind-merge.
 *
 * ```ts
 * import { extendTailwindMerge } from 'tailwind-merge'
 * import {
 *     rentnerPdfMergeConfig,
 *     type RentnerPdfClassGroupId,
 * } from '@rentnerkev/pdf/tailwind-merge'
 *
 * export const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
 *     rentnerPdfMergeConfig,
 * )
 * ```
 *
 * Without it, plain `twMerge` keeps the print utilities as unknown classes,
 * which RentnerPDF still renders correctly ("last class wins").
 */
export const rentnerPdfMergeConfig = {
    extend: {
        classGroups: {
            // keep-with-next means break-after: avoid, so it conflicts with break-after-*.
            'break-after': ['keep-with-next'],
            'rentnerpdf-widows': [{ widows: [isLineCount] }],
            'rentnerpdf-orphans': [{ orphans: [isLineCount] }],
            'rentnerpdf-repeat-header': ['repeat-header'],
        },
    },
} as const satisfies RentnerPdfMergeConfig
