/**
 * Prototype of `@rentnerkev/pdf/tailwind-merge`: a plain config object for
 * `extendTailwindMerge` that registers RentnerPDF's print utilities. It has no
 * dependency on tailwind-merge; validators are plain functions.
 *
 * ```ts
 * import { extendTailwindMerge } from 'tailwind-merge'
 * import { rentnerPdfMergeConfig } from '@rentnerkev/pdf/tailwind-merge'
 *
 * export const twMerge = extendTailwindMerge(rentnerPdfMergeConfig)
 * ```
 */
import type { RentnerPdfMergeConfig } from './Types/merge-config.types.ts'

/** `widows-2` or `widows-[3]`. */
export function isLineCount(classPart: string): boolean {
    return /^(?:\d+|\[\d+\])$/.test(classPart)
}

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
