import { createEngine, type Engine } from '@rentnerkev/pdf'
import { transpile } from '../transpile/client.ts'
import { loadDocument } from './load.ts'
import { errorProblem, resultProblems, syntaxProblems } from './problems.ts'
import type { RenderOutcome } from './Types/render.ts'

let engine: Promise<Engine> | undefined

/**
 * The playground's engine: WebAssembly, created on first use and reused for
 * every render (fonts and caches load once). A failed creation is retried.
 */
function playgroundEngine(): Promise<Engine> {
    engine ??= createEngine({ backend: 'wasm' }).catch((error: unknown) => {
        engine = undefined
        throw error
    })
    return engine
}

/** Lets the browser paint before the WebAssembly engine blocks the thread. */
const nextFrame = (): Promise<void> =>
    new Promise((resolve) => {
        requestAnimationFrame(() => setTimeout(resolve, 0))
    })

/**
 * Transpiles, evaluates and renders the editor's source. Never throws: every
 * failure becomes a problem.
 */
export async function renderSource(source: string): Promise<RenderOutcome> {
    const started = performance.now()
    try {
        const transpiled = await transpile(source)
        if (!transpiled.ok) {
            return { problems: syntaxProblems(transpiled.errors) }
        }
        const [input, current] = await Promise.all([
            loadDocument(transpiled.code),
            playgroundEngine(),
        ])
        await nextFrame()
        const result = await current.renderDetailed(input)
        return {
            pdf: result.pdf,
            stats: {
                pageCount: result.pageCount,
                bytes: result.pdf.byteLength,
                milliseconds: performance.now() - started,
                backend: current.backend,
            },
            problems: resultProblems(current.themeWarnings, result),
        }
    } catch (error) {
        return { problems: [errorProblem(error)] }
    }
}
