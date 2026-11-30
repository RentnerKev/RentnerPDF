import { nativeBinding } from './native/loader.ts'

export { Document, Page, Text, View } from './components/components.ts'
export type {
    BoxAttributes,
    DocumentAttributes,
    DocumentProps,
    PageAttributes,
    PageProps,
    TextAttributes,
    TextContent,
    TextProps,
    ViewAttributes,
    ViewProps,
} from './components/Types/props.ts'
export { createEngine } from './engine/create-engine.ts'
export { RentnerPdfError } from './engine/errors.ts'
export { render } from './engine/render.ts'
export type {
    DocumentInput,
    Engine,
    EngineOptions,
    RenderInput,
} from './engine/Types/engine.ts'
export type {
    RentnerPdfErrorCode,
    RentnerPdfErrorOptions,
} from './engine/Types/errors.ts'
export type {
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
} from './engine/Types/render-result.ts'
export { document, page, text, view } from './ir/factories.ts'
/** IR types generated from the Rust engine (`ir.Document`, `ir.Node`, …). */
export type * as ir from './ir/ir.generated.ts'
export { IR_VERSION } from './ir/version.ts'
export { createContext, useContext } from './jsx/context.ts'
export { Fragment, isElement } from './jsx/element.ts'
export { renderToIr, renderToIrSync } from './jsx/evaluate.ts'
export type { Context, Provider, ProviderProps } from './jsx/Types/context.ts'
export type {
    Component,
    Key,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './jsx/Types/element.ts'

/** Returns the version of the native RentnerPDF engine. */
export function engineVersion(): string {
    return nativeBinding().engineVersion()
}
