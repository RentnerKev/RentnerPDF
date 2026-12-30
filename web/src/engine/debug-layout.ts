import type { DocumentInput } from '../ir/Types/input.types.ts'

/**
 * `document` with the `debugLayout` of its render, or else of the engine.
 * Without either, that of the document itself applies.
 */
export function withDebugLayout(
    document: DocumentInput,
    debugLayout: boolean | undefined,
): DocumentInput {
    return debugLayout === undefined ? document : { ...document, debugLayout }
}
