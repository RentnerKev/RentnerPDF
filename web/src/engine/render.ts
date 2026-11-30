import { createEngine } from './create-engine.ts'
import type { Engine, RenderInput } from './Types/engine.ts'

let defaultEngine: Promise<Engine> | undefined

/**
 * Renders with a default engine that is created on first use and reused:
 * the bundled Noto Sans fonts and default options. For your own fonts or
 * `strict` mode, create an engine with `createEngine()`.
 */
export async function render(input: RenderInput): Promise<Uint8Array> {
    defaultEngine ??= createEngine().catch((error: unknown) => {
        defaultEngine = undefined
        throw error
    })
    const engine = await defaultEngine
    return engine.render(input)
}
