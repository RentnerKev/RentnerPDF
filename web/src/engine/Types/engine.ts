import type { Document } from '../../ir/ir.generated.ts'

/** An IR document; `v` defaults to the IR version this package writes. */
export type DocumentInput = Omit<Document, 'v'> & { v?: number }

export interface EngineOptions {
    /**
     * TrueType or OpenType font files. The first one is the default font
     * until RentnerPDF ships its own default font (D-21).
     */
    fonts?: readonly Uint8Array[]
}

export interface Engine {
    /** Renders off the event loop (native: libuv thread pool). */
    render(document: DocumentInput): Promise<Uint8Array>
    /** Renders on the calling thread; for scripts and CLIs. */
    renderSync(document: DocumentInput): Uint8Array
}
