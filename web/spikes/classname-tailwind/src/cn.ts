/**
 * The usual `cn()` helper of React + Tailwind projects, extended with the
 * RentnerPDF print utilities. RentnerPDF does not need it: the engine already
 * applies "last class wins". It keeps class lists short and readable.
 */
import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

import { rentnerPdfMergeConfig } from './tailwind-merge.ts'
import type { RentnerPdfClassGroupId } from './Types/merge-config.types.ts'

export const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)

export function cn(...inputs: ClassValue[]): string {
    return twMerge(clsx(inputs))
}
