import type { RenderWarning } from './render-result.types.ts'

/** The callback of `onWarning`. */
export type OnWarning = (warning: RenderWarning) => void

/**
 * Returns what takes the warnings of a render, or `undefined` if nobody
 * listens, so the render need not ask the engine for them. `onWarning` is the
 * callback of the render; `returned` says that the method returns the warnings
 * itself.
 */
export type WarningReporter = (
    onWarning: OnWarning | undefined,
    returned?: boolean,
) => ((warnings: readonly RenderWarning[]) => void) | undefined
