import type { BackendName } from '@rentnerkev/pdf'
import type { Problem } from './problems.ts'

/** Figures of a successful render. */
export interface RenderStats {
    readonly pageCount: number
    readonly bytes: number
    /** Transpile, evaluation and engine time in milliseconds. */
    readonly milliseconds: number
    readonly backend: BackendName
}

/** What rendering the editor's source produced. */
export interface RenderOutcome {
    /** The PDF; missing when transpiling, loading or rendering failed. */
    readonly pdf?: Uint8Array
    readonly stats?: RenderStats
    /** Syntax errors, the thrown error, warnings and wrap diagnostics. */
    readonly problems: readonly Problem[]
}
