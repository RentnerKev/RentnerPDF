// The markup entry of an engine, for `@rentnerkev/pdf/react`: React renders
// documents to `rpdf-*` markup that the engine parses instead of IR JSON.
// It is not part of the public `Engine` interface; the React path finds it
// by engine object.
import type { Backend } from './Types/backend.ts'
import type { Engine } from './Types/engine.ts'

const backends = new WeakMap<Engine, Backend>()

/** Records the backend of an engine created by `createEngine`. */
export function registerBackend(engine: Engine, backend: Backend): void {
    backends.set(engine, backend)
}

/** The backend of an engine created by `createEngine`. */
export function backendOf(engine: Engine): Backend {
    const backend = backends.get(engine)
    if (backend === undefined) {
        throw new TypeError(
            'options.engine must be an engine created with createEngine() from @rentnerkev/pdf',
        )
    }
    return backend
}
