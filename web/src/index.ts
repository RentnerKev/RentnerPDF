import { nativeBinding } from './native/loader.ts'

export { createEngine, IR_VERSION } from './engine/create-engine.ts'
export { RentnerPdfError } from './engine/errors.ts'
export type { RentnerPdfErrorCode } from './engine/errors.ts'
export type {
    DocumentInput,
    Engine,
    EngineOptions,
} from './engine/Types/engine.ts'
export type {
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
} from './engine/Types/render-result.ts'
/** IR types generated from the Rust engine (`ir.Document`, `ir.Node`, …). */
export type * as ir from './ir/ir.generated.ts'

/** Returns the version of the native RentnerPDF engine. */
export function engineVersion(): string {
    return nativeBinding().engineVersion()
}
