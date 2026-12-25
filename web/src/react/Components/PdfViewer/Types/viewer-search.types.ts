import type { RefObject } from 'react'

export interface PdfSearchMatch {
    readonly page: number
    readonly firstRun: number
    readonly lastRun: number
    readonly start: number
    readonly end: number
    readonly x: number
    readonly y: number
}

export interface ViewerSearch {
    readonly input: RefObject<HTMLInputElement | null>
    readonly isOpen: boolean
    readonly query: string
    readonly matches: readonly PdfSearchMatch[]
    readonly matchesByPage: ReadonlyMap<number, readonly PdfSearchMatch[]>
    readonly active: PdfSearchMatch | undefined
    readonly status: string
    readonly setQuery: (query: string) => void
    readonly open: () => void
    readonly close: () => void
    /** Goes to the field after `open`, also when the field arrives later. */
    readonly focus: () => void
    readonly next: () => void
    readonly previous: () => void
}
