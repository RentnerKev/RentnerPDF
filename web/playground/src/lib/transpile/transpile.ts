import type {
    TranspileError,
    TranspileResult,
} from './Types/transpile.types.ts'

// The editor's document becomes an ES module in the browser, so the
// playground needs no server and can be hosted as static files. Sucrase
// strips the types and compiles JSX for the own development runtime
// (`jsxDEV` from `@rentnerkev/pdf/jsx-dev-runtime`, resolved by the page's
// import map), which records each element's file and line. Sucrase keeps
// every line where it was, so element locations and the stack frames of
// errors thrown by the module point at the editor's lines. It loads on
// first use, in its own chunk, so the page does not wait for it.

let sucrase: Promise<typeof import('sucrase')> | undefined

/** Sucrase's syntax errors: `loc` counts lines and columns from 1. */
interface SucraseError {
    readonly message?: unknown
    readonly loc?: { readonly line?: unknown; readonly column?: unknown }
}

const prefix = /^Error transforming [^:]*: /
const position = / \(\d+:\d+\)$/

const toError = (value: unknown): TranspileError => {
    if (typeof value !== 'object' || value === null) {
        return { message: String(value) }
    }
    const { message, loc } = value as SucraseError
    const text =
        typeof message === 'string' ? message : 'The transpiler failed.'
    return {
        message: text.replace(prefix, '').replace(position, ''),
        ...(typeof loc?.line === 'number' ? { line: loc.line } : {}),
        ...(typeof loc?.column === 'number' ? { column: loc.column } : {}),
    }
}

/**
 * Transpiles a playground document named `file` (`.ts` without JSX,
 * otherwise TSX); syntax errors are returned, not thrown.
 */
export async function transpileDocument(
    source: string,
    file: string,
): Promise<TranspileResult> {
    // A failed load is not kept, so the next document loads Sucrase again.
    sucrase ??= import('sucrase').catch((error: unknown) => {
        sucrase = undefined
        throw error
    })
    const { transform } = await sucrase
    try {
        const { code } = transform(source, {
            transforms: file.endsWith('.ts')
                ? ['typescript']
                : ['typescript', 'jsx'],
            jsxRuntime: 'automatic',
            jsxImportSource: '@rentnerkev/pdf',
            production: false,
            disableESTransforms: true,
            filePath: file,
        })
        return { ok: true, code }
    } catch (error) {
        return { ok: false, errors: [toError(error)] }
    }
}
