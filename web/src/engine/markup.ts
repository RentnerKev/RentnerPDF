// The markup entry of an engine, for `@rentnerkev/pdf/react`: React renders
// documents to `rpdf-*` markup that the engine parses instead of IR JSON.
// It is not part of the public `Engine` interface; the React path finds the
// backend and the lifecycle by engine object.
import type { Engine } from './Types/engine.types.ts'
import type { EngineInternals } from './Types/markup.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'
import { warningReporter } from './warning-reporter.ts'

const internals = new WeakMap<Engine, EngineInternals>()

/** Records the internals of an engine created by `createEngine`. */
export function registerBackend(engine: Engine, parts: EngineInternals): void {
    internals.set(engine, parts)
}

let ownReporter: EngineInternals['report'] | undefined

/**
 * Passes on `warnings` as a render of `engine` without an own `onWarning`
 * does. Without an engine, only the console gets them, during development.
 */
export function reportWarnings(
    engine: object | undefined,
    warnings: readonly RenderWarning[],
): void {
    if (warnings.length === 0) return
    const report =
        internals.get(engine as Engine)?.report ??
        (ownReporter ??= warningReporter(undefined))
    report(undefined)?.(warnings)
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
