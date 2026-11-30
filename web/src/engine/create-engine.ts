import { IR_VERSION } from '../ir/version.ts'
import { isElement } from '../jsx/element.ts'
import { evaluate, evaluateSync } from '../jsx/evaluate.ts'
import { nativeBinding } from '../native/loader.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { toRentnerPdfError } from './errors.ts'
import { toRenderResult } from './render-result.ts'
import type {
    DocumentInput,
    Engine,
    EngineOptions,
    RenderInput,
} from './Types/engine.ts'
import type { SourceLocator } from './Types/errors.ts'

const encoder = new TextEncoder()

// The IR crosses the boundary once, as UTF-8 JSON (D-06).
const encode = (document: DocumentInput): Uint8Array =>
    encoder.encode(JSON.stringify({ ...document, v: document.v ?? IR_VERSION }))

interface Prepared {
    readonly document: DocumentInput
    readonly locate?: SourceLocator
}

// Elements are evaluated to the IR first; IR documents pass through.
const prepare = async (input: RenderInput): Promise<Prepared> =>
    isElement(input) ? evaluate(input) : { document: input }

const prepareSync = (input: RenderInput): Prepared =>
    isElement(input) ? evaluateSync(input) : { document: input }

const rethrow = (error: unknown, locate?: SourceLocator): never => {
    throw toRentnerPdfError(error, locate)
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
        render: async (input) => {
            const { document, locate } = await prepare(input)
            try {
                return await native.render(encode(document))
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        renderDetailed: async (input) => {
            const { document, locate } = await prepare(input)
            try {
                return toRenderResult(
                    await native.renderDetailed(encode(document)),
                    locate,
                )
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        renderSync: (input) => {
            const { document, locate } = prepareSync(input)
            try {
                return native.renderSync(encode(document))
            } catch (error) {
                return rethrow(error, locate)
            }
        },
    }
}
