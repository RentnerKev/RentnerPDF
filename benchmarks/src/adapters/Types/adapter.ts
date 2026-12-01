import type { InstallSize } from '../../lib/install-size.ts'
import type { Scenario, ScenarioId } from '../../scenarios/Types/scenario.ts'

/**
 * The libraries, and RentnerPDF's other authoring paths for S14: `rentnerpdf`
 * is the own JSX runtime, `rentnerpdf-factories` the factories and
 * `rentnerpdf-react` the React components.
 */
export type LibraryId =
    | 'react-pdf'
    | 'pdfmake'
    | 'rentnerpdf'
    | 'rentnerpdf-factories'
    | 'rentnerpdf-react'

export interface FontFile {
    readonly path: string
    readonly bytes: Uint8Array
}

/** Inputs shared by every adapter, so all libraries embed the same files. */
export interface Assets {
    readonly fonts: { readonly regular: FontFile; readonly bold: FontFile }
    readonly logo: {
        readonly png: Uint8Array
        readonly widthPt: number
        readonly heightPt: number
    }
}

export interface Renderer {
    render(scenario: Scenario): Promise<Uint8Array>
}

export interface Adapter {
    /** One-time, idiomatic setup such as font registration (warm instance). */
    setup(assets: Assets): Promise<Renderer>
}

export interface Library {
    readonly id: LibraryId
    /** npm package whose version and install size are reported. */
    readonly packageName: string
    /** Loads only this library, so a child process never pays for the others. */
    load(): Promise<Adapter>
    /** Scenarios the library cannot render yet, with the reason for the report. */
    readonly unsupported?: Partial<Record<ScenarioId, string>>
    /**
     * Why the library cannot run on this machine (for example a missing local
     * build); `undefined` when it can.
     */
    unavailable?(): string | undefined
    /** Install size for libraries that are not installed from npm. */
    installSize?(): Promise<InstallSize>
    /**
     * Measures the JS heap of one render after a full GC, sampled every
     * millisecond (S14); costs one more render.
     */
    readonly heapProbe?: boolean
}
