import type {
    TranspileError,
    TranspileResult,
} from '../../web/playground/src/lib/transpile/Types/transpile.ts'
import type { BuildMessageLike } from './Types/playground.ts'

// The editor's TSX becomes an ES module with the own JSX runtime's automatic
// imports (`import { jsx } from "@rentnerkev/pdf/jsx-runtime"`), which the
// playground page's import map resolves. Browsers have no transpiler, so the
// local server runs Bun's.
const transpiler = new Bun.Transpiler({
    loader: 'tsx',
    target: 'browser',
    autoImportJSX: true,
    tsconfig: {
        compilerOptions: {
            jsx: 'react-jsx',
            jsxImportSource: '@rentnerkev/pdf',
        },
    },
})

const toError = (value: unknown): TranspileError => {
    if (typeof value !== 'object' || value === null) {
        return { message: String(value) }
    }
    const { message, position } = value as BuildMessageLike
    return {
        // oxlint-disable-next-line typescript/no-base-to-string -- Bun build messages stringify to their text
        message: typeof message === 'string' ? message : String(value),
        ...(typeof position?.line === 'number' ? { line: position.line } : {}),
        ...(typeof position?.column === 'number'
            ? { column: position.column }
            : {}),
    }
}

/** Transpiles a playground document; syntax errors are returned, not thrown. */
export function transpileDocument(source: string): TranspileResult {
    try {
        return { ok: true, code: transpiler.transformSync(source) }
    } catch (error) {
        const errors = error instanceof AggregateError ? error.errors : [error]
        return { ok: false, errors: errors.map(toError) }
    }
}
