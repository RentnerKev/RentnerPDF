import type { RenderInput } from '@rentnerkev/pdf'
import { transpile } from '../transpile/client.ts'
import { loadDocument } from './load.ts'
import { errorProblem, syntaxProblems } from './problems.ts'
import type { Problem } from './Types/problems.ts'

/** The editor's source as a document, or why it is none. */
interface CompiledDocument {
    /** The default export; missing when transpiling or loading failed. */
    readonly document?: RenderInput
    readonly problems: readonly Problem[]
}

/**
 * Transpiles the editor's source and loads its module on the page; the
 * document it exports renders in the worker. Failures become problems and
 * cancellation discards the result.
 */
export async function compileSource(
    source: string,
    signal: AbortSignal,
): Promise<CompiledDocument | undefined> {
    try {
        const transpiled = await transpile(source, signal)
        if (signal.aborted) return undefined
        if (!transpiled.ok) {
            return { problems: syntaxProblems(transpiled.errors) }
        }
        const document = await loadDocument(transpiled.code)
        return signal.aborted ? undefined : { document, problems: [] }
    } catch (error) {
        return signal.aborted ? undefined : { problems: [errorProblem(error)] }
    }
}
