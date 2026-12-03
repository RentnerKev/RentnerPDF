import type { RenderInput } from '@rentnerkev/pdf'
import type { TranspileResult } from '../transpile/Types/transpile.ts'
import { loadDocument } from './load.ts'
import { errorProblem, syntaxProblems } from './problems.ts'
import type { Problem } from './Types/problems.ts'

/** The editor's source as a document, or why it is none. */
interface CompiledDocument {
    /** The default export; missing when transpiling or loading failed. */
    readonly document?: RenderInput
    readonly problems: readonly Problem[]
}

/** Uses the local playground server's Bun transpiler from the browser. */
async function transpile(source: string): Promise<TranspileResult> {
    const response = await fetch('/api/transpile', {
        method: 'POST',
        headers: { 'content-type': 'text/plain; charset=utf-8' },
        body: source,
    })
    if (!response.ok) {
        throw new Error(
            `The playground server could not transpile the source (HTTP ${response.status}).`,
        )
    }
    return (await response.json()) as TranspileResult
}

/**
 * Transpiles the editor's source and loads its module on the page; the
 * document it exports renders in the worker. Never throws: every failure
 * becomes a problem.
 */
export async function compileSource(source: string): Promise<CompiledDocument> {
    try {
        const transpiled = await transpile(source)
        if (!transpiled.ok) {
            return { problems: syntaxProblems(transpiled.errors) }
        }
        return { document: await loadDocument(transpiled.code), problems: [] }
    } catch (error) {
        return { problems: [errorProblem(error)] }
    }
}
