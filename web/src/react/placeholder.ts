import type { ReactNode } from 'react'
import type { PlaceholderProps } from './Types/preview.types.ts'

/**
 * What a component shows while it has nothing else: `error` once something
 * failed, and `fallback` before that or without an `error`.
 */
export function placeholder(
    { fallback, error }: PlaceholderProps,
    state: { readonly error?: unknown },
): ReactNode {
    if (error === undefined || !('error' in state)) return fallback
    return typeof error === 'function' ? error(state.error) : error
}
