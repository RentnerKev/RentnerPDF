import type { BackendName } from '@rentnerkev/pdf'

/** Figures of a successful render. */
export interface RenderStats {
    readonly pageCount: number
    readonly bytes: number
    /**
     * Milliseconds from handing the document to the engine until its PDF:
     * evaluation, waiting for the worker and rendering.
     */
    readonly milliseconds: number
    readonly backend: BackendName
}
