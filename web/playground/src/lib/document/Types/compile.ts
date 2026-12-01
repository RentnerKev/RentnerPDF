import type { RenderInput } from '@rentnerkev/pdf'
import type { Problem } from './problems.ts'

/** The editor's source as a document, or why it is none. */
export interface CompiledDocument {
    /** The module's default export; missing when transpiling or loading failed. */
    readonly document?: RenderInput
    /** Syntax errors or the error thrown while loading the module. */
    readonly problems: readonly Problem[]
}
