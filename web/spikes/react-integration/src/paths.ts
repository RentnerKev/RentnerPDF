import type { ReactNode } from 'react'
import type { IrStats, SpikeAddon } from './native/addon.ts'
import type { PdfNode } from './own/element.ts'
import { renderToIr } from './own/render.ts'
import { renderToMarkup, type StreamMode } from './react/render.ts'
import { walkToIr } from './walker/walk.ts'

/**
 * End-to-end adapters "authoring path → Rust IR" used by benchmarks and
 * equivalence tests. Phases are wall-clock milliseconds.
 */
export interface PathRun {
    readonly stats: IrStats
    /** Framework/JS phase, encoding phase, Rust phase (incl. boundary crossing). */
    readonly phases: {
        readonly js: number
        readonly encode: number
        readonly rust: number
    }
    /** Bytes handed to Rust: IR JSON, or markup + side channel. */
    readonly transferBytes: number
    readonly markupBytes: number
    readonly sideChannelBytes: number
}

export type PathName = 'own' | 'walker' | 'react-web' | 'react-node'

/** `measureSizes` encodes payloads to count bytes; `probe` samples the heap between phases. */
export interface RunOptions {
    readonly measureSizes?: boolean
    readonly probe?: () => void
}

const encoder = new TextEncoder()

/** A: own JSX runtime → IR object → JSON → Rust. */
export async function runOwn(
    element: PdfNode,
    addon: SpikeAddon,
    { measureSizes = false, probe }: RunOptions = {},
): Promise<PathRun> {
    const start = performance.now()
    const { ir, assets } = await renderToIr(element)
    const built = performance.now()
    probe?.()
    const json = JSON.stringify(ir)
    const encoded = performance.now()
    probe?.()
    const stats = addon.decodeIrJson(json, assets)
    const done = performance.now()
    probe?.()
    const bytes = measureSizes ? encoder.encode(json).byteLength : 0
    return {
        stats,
        phases: {
            js: built - start,
            encode: encoded - built,
            rust: done - encoded,
        },
        transferBytes: bytes,
        markupBytes: 0,
        sideChannelBytes: 0,
    }
}

/** B: element walker over React elements → IR object → JSON → Rust. */
export function runWalker(
    element: ReactNode,
    addon: SpikeAddon,
    { measureSizes = false, probe }: RunOptions = {},
): PathRun {
    const start = performance.now()
    const { ir, assets } = walkToIr(element)
    const built = performance.now()
    probe?.()
    const json = JSON.stringify(ir)
    const encoded = performance.now()
    probe?.()
    const stats = addon.decodeIrJson(json, assets)
    const done = performance.now()
    probe?.()
    const bytes = measureSizes ? encoder.encode(json).byteLength : 0
    return {
        stats,
        phases: {
            js: built - start,
            encode: encoded - built,
            rust: done - encoded,
        },
        transferBytes: bytes,
        markupBytes: 0,
        sideChannelBytes: 0,
    }
}

/** D: React `react-dom/static` → markup bytes + side channel → Rust. */
export async function runReact(
    element: ReactNode,
    addon: SpikeAddon,
    stream: StreamMode,
    { measureSizes = false, probe }: RunOptions = {},
): Promise<PathRun> {
    const start = performance.now()
    const { markup, registry } = await renderToMarkup(element, { stream })
    const rendered = performance.now()
    probe?.()
    const side = registry.sideChannel()
    const encoded = performance.now()
    probe?.()
    const stats = addon.parseMarkup(markup, side, registry.assets)
    const done = performance.now()
    probe?.()
    const sideBytes = measureSizes ? encoder.encode(side).byteLength : 0
    return {
        stats,
        phases: {
            js: rendered - start,
            encode: encoded - rendered,
            rust: done - encoded,
        },
        transferBytes: markup.byteLength + sideBytes,
        markupBytes: markup.byteLength,
        sideChannelBytes: sideBytes,
    }
}

/** Canonical IR JSON from Rust, for equivalence checks across paths. */
export async function canonicalIr(
    path: PathName,
    element: () => PdfNode | ReactNode,
    addon: SpikeAddon,
): Promise<string> {
    if (path === 'own') {
        const { ir, assets } = await renderToIr(element() as PdfNode)
        return addon.decodeIrJsonToJson(JSON.stringify(ir), assets)
    }
    if (path === 'walker') {
        const { ir, assets } = walkToIr(element() as ReactNode)
        return addon.decodeIrJsonToJson(JSON.stringify(ir), assets)
    }
    const { markup, registry } = await renderToMarkup(element() as ReactNode, {
        stream: path === 'react-web' ? 'web' : 'node',
    })
    return addon.parseMarkupToJson(
        markup,
        registry.sideChannel(),
        registry.assets,
    )
}
