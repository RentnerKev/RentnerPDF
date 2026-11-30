import type { Document } from '../../ir/ir.generated.ts'
import type { PdfElement } from '../../jsx/Types/element.ts'
import type { RenderResult } from './render-result.ts'

/** An IR document; `v` defaults to the IR version this package writes. */
export type DocumentInput = Omit<Document, 'v'> & { v?: number }

/**
 * What the engine renders: a JSX element (evaluated to the IR first; its root
 * must render a `Document`) or an IR document, for example from the
 * factories.
 */
export type RenderInput = PdfElement | DocumentInput

export interface EngineOptions {
    /**
     * TrueType or OpenType font files. The first font's family is the default
     * family; every font also serves as fallback for characters the others
     * lack. A family defined here replaces the bundled font of the same name.
     */
    fonts?: readonly Uint8Array[]
    /**
     * Registers the bundled Noto Sans family (Regular, Bold, Italic, Bold
     * Italic; Latin, Greek, Cyrillic). It is the default family when `fonts`
     * is empty. Defaults to `true`.
     */
    defaultFont?: boolean
    /**
     * Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
     * `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors. `IGNORED_VARIANT`
     * and `NO_EFFECT` stay warnings, so components shared with a web UI also
     * render in strict mode.
     */
    strict?: boolean
}

export interface Engine {
    /**
     * Evaluates the components, then renders off the event loop (native:
     * libuv thread pool). Components may be `async`.
     */
    render(input: RenderInput): Promise<Uint8Array>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(input: RenderInput): Promise<RenderResult>
    /**
     * Renders on the calling thread; for scripts and CLIs. Components must be
     * synchronous: an `async` component fails with `INVALID_DOCUMENT`.
     */
    renderSync(input: RenderInput): Uint8Array
}
