import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf'
import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)

/** One `cn()` for the web UI and the PDFs. */
export function cn(...inputs: ClassValue[]): string {
    return twMerge(clsx(inputs))
}
