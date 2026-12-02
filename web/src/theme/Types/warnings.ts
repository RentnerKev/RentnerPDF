import type { RenderWarning } from '../../engine/Types/render-result.ts'

/** The warnings of one theme, bounded. */
export interface ThemeWarningList {
    /** Adds an `INVALID_THEME` warning, or counts it once the list is full. */
    readonly add: (message: string, path: string | undefined) => void
    /** The warnings, followed by a summary of the ones that did not fit. */
    readonly list: () => readonly RenderWarning[]
}
