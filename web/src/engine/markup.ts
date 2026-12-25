// The markup entry of an engine, for `@rentnerkev/pdf/react`: React renders
// documents to `rpdf-*` markup that the engine parses instead of IR JSON.
// It is not part of the public `Engine` interface; the React path finds the
// backend and the lifecycle by engine object.
import type { XmlInvoiceThreadValidator } from '../invoice/Types/xml-invoice-reader.types.ts'
import type { EngineLifecycle } from './lifecycle.ts'
import type { Backend } from './Types/backend.types.ts'
import type { Engine } from './Types/engine.types.ts'

/** What the React path renders with: the engine's backend and lifecycle. */
export interface EngineInternals {
    readonly backend: Backend
    readonly lifecycle: EngineLifecycle
    /** Validates the XML of invoices on the engine's threads, if it has any. */
    readonly validate: XmlInvoiceThreadValidator | undefined
}

const internals = new WeakMap<Engine, EngineInternals>()

/** Records the internals of an engine created by `createEngine`. */
export function registerBackend(engine: Engine, parts: EngineInternals): void {
    internals.set(engine, parts)
}

/** The internals of an engine created by `createEngine`. */
export function internalsOf(engine: Engine): EngineInternals {
    const found = internals.get(engine)
    if (found === undefined) {
        throw new TypeError(
            'options.engine must be an engine created with createEngine() from @rentnerkev/pdf',
        )
    }
    return found
}
