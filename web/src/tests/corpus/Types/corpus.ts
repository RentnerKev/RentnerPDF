import type { PdfElement } from '../../../jsx/Types/element.ts'

/** A document of the Phase 1 exit corpus (`fixtures/documents/<name>.json`). */
export interface CorpusDocument {
    /** File name without extension, in kebab case. */
    readonly name: string
    /** What the document exercises, for test names and the fixtures README. */
    readonly covers: string
    readonly element: PdfElement
}
