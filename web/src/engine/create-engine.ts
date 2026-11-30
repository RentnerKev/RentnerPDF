import { nativeBinding } from '../native/loader.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { toRentnerPdfError } from './errors.ts'
import { toRenderResult } from './render-result.ts'
import type { DocumentInput, Engine, EngineOptions } from './Types/engine.ts'

/** IR version written by this package; must match `rentnerpdf::ir::IR_VERSION`. */
export const IR_VERSION = 0

const encoder = new TextEncoder()

// The IR crosses the boundary once, as UTF-8 JSON (D-06).
const encode = (document: DocumentInput): Uint8Array =>
    encoder.encode(JSON.stringify({ ...document, v: document.v ?? IR_VERSION }))

const rethrow = (error: unknown): never => {
    throw toRentnerPdfError(error)
}

/** Creates an engine with its fonts; reuse it for every render. */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    const { NativeEngine } = nativeBinding()
    const defaultFonts =
        options.defaultFont === false ? [] : await loadDefaultFonts()
    let native: InstanceType<typeof NativeEngine>
    try {
        native = new NativeEngine([...(options.fonts ?? [])], defaultFonts, {
            strict: options.strict ?? false,
        })
    } catch (error) {
        return rethrow(error)
    }
    return {
        render: async (document) => {
            try {
                return await native.render(encode(document))
            } catch (error) {
                return rethrow(error)
            }
        },
        renderDetailed: async (document) => {
            try {
                return toRenderResult(
                    await native.renderDetailed(encode(document)),
                )
            } catch (error) {
                return rethrow(error)
            }
        },
        renderSync: (document) => {
            try {
                return native.renderSync(encode(document))
            } catch (error) {
                return rethrow(error)
            }
        },
    }
}
