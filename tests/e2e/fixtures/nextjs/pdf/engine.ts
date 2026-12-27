import { createEngine, type Engine } from '@rentnerkev/pdf'

/** `native` loads the platform's addon; `wasm` the bundled WebAssembly. */
export type Backend = 'native' | 'wasm'

const engines = new Map<Backend, Promise<Engine>>()

/** One engine per backend and server process, reused for every request. */
export function pdfEngine(backend: Backend): Promise<Engine> {
    let engine = engines.get(backend)
    if (engine === undefined) {
        engine = createEngine({ backend })
        engines.set(backend, engine)
    }
    return engine
}

/** The backend a request asks for: `?backend=wasm`, otherwise native. */
export function requestedBackend(value: unknown): Backend {
    return value === 'wasm' ? 'wasm' : 'native'
}

/** What the consumer check reads about a rendered PDF, as headers. */
export function pdfHeaders(
    engine: Engine,
    result: { pageCount: number; warnings: readonly unknown[] },
): Record<string, string> {
    return {
        'x-pdf-backend': engine.backend,
        'x-pdf-pages': String(result.pageCount),
        'x-pdf-warnings': String(
            result.warnings.length + engine.themeWarnings.length,
        ),
    }
}
