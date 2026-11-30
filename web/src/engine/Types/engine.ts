import type { Document } from '../../ir/ir.generated.ts'
import type { RenderResult } from './render-result.ts'

/** An IR document; `v` defaults to the IR version this package writes. */
export type DocumentInput = Omit<Document, 'v'> & { v?: number }

export interface EngineOptions {
    /**
     * TrueType or OpenType font files. The first one is the default font
     * until RentnerPDF ships its own default font (D-21).
     */
    fonts?: readonly Uint8Array[]
    /**
     * Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
     * `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors. `IGNORED_VARIANT`
     * and `NO_EFFECT` stay warnings, so components shared with a web UI also
     * render in strict mode.
     */
    strict?: boolean
}

export interface Engine {
    /** Renders off the event loop (native: libuv thread pool). */
    render(document: DocumentInput): Promise<Uint8Array>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(document: DocumentInput): Promise<RenderResult>
    /** Renders on the calling thread; for scripts and CLIs. */
    renderSync(document: DocumentInput): Uint8Array
}
