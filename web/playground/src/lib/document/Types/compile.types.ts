import type { RenderInput } from '@rentnerkev/pdf'
import type { DocumentOrigin, Problem } from './problems.types.ts'

/** A document source as a document, or why it is none. */
export interface CompiledDocument {
    /** The default export; missing when transpiling or loading failed. */
    readonly document?: RenderInput
    readonly problems: readonly Problem[]
    /** Where the module came from, to locate the errors of its render. */
    readonly origin: DocumentOrigin
    /** An app file's sources the editor can show: the files of its build. */
    readonly files?: readonly string[]
}
