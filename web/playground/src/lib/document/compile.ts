import { transpile } from '../transpile/client.ts'
import { loadDocument } from './load.ts'
import { errorProblem, syntaxProblems } from './problems.ts'
import type { CompiledDocument } from './Types/compile.ts'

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
