import { fetchAppFileBuild } from '../dev/app-files.ts'
import { transpileDocument } from '../transpile/transpile.ts'
import type { TranspileResult } from '../transpile/Types/transpile.types.ts'
import { importDocument } from './load.ts'
import { buildProblems, errorProblem, syntaxProblems } from './problems.ts'
import type { CompiledDocument } from './Types/compile.types.ts'
import type { DocumentOrigin } from './Types/problems.types.ts'

async function importCompiled(
    url: string,
    origin: DocumentOrigin,
    signal: AbortSignal,
): Promise<CompiledDocument | undefined> {
    try {
        const document = await importDocument(url)
        return signal.aborted ? undefined : { document, problems: [], origin }
    } catch (error) {
        return signal.aborted
            ? undefined
            : { problems: [errorProblem(error, origin)], origin }
    }
}

/**
 * Transpiles the editor's source, named `file`, and loads its module on the
 * page; the document it exports renders in the worker. Failures become
 * problems and cancellation discards the result.
 */
export async function compileSource(
    source: string,
    file: string,
    signal: AbortSignal,
): Promise<CompiledDocument | undefined> {
    let transpiled: TranspileResult
    try {
        transpiled = await transpileDocument(source, file)
    } catch (error) {
        // The transpiler did not load, e.g. offline; the next edit retries.
        return signal.aborted
            ? undefined
            : { problems: [errorProblem(error)], origin: { file } }
    }
    if (signal.aborted) return undefined
    if (!transpiled.ok) {
        return {
            problems: syntaxProblems(transpiled.errors, file),
            origin: { file },
        }
    }
    const url = URL.createObjectURL(
        new Blob([transpiled.code], { type: 'text/javascript' }),
    )
    try {
        return await importCompiled(url, { file, url }, signal)
    } finally {
        URL.revokeObjectURL(url)
    }
}

/**
 * Loads the development server's latest build of an app file. Its build
 * errors become problems located in the app's files.
 */
export async function compileAppFile(
    id: string,
    signal: AbortSignal,
): Promise<CompiledDocument | undefined> {
    try {
        const build = await fetchAppFileBuild(id, signal)
        if (signal.aborted) return undefined
        const { files } = build
        const origin = { file: build.file }
        if (!build.ok) {
            return {
                problems: buildProblems(build.errors, build.file),
                origin,
                files,
            }
        }
        const compiled = await importCompiled(build.module, origin, signal)
        return compiled === undefined ? undefined : { ...compiled, files }
    } catch (error) {
        return signal.aborted
            ? undefined
            : { problems: [errorProblem(error)], origin: { file: id } }
    }
}
