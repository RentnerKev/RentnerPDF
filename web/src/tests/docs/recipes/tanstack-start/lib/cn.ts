// `src/lib/cn.ts` of the TanStack Start recipe.

// #region cn
import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf'
import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)

export function cn(...inputs: ClassValue[]): string {
    return twMerge(clsx(inputs))
}
// #endregion cn
