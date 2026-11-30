import { createElement, type ReactNode } from 'react'
import * as ReactDomStatic from 'react-dom/static'
import { createRegistry, type RenderRegistry } from '../ir/registry.ts'
import { RegistryContext } from './registry.ts'

/** Which `react-dom/static` API renders the markup. */
export type StreamMode = 'web' | 'node' | 'auto'

export interface RenderToMarkupOptions {
    readonly signal?: AbortSignal
    /** Aborts the render after this many milliseconds (keeps the process alive). */
    readonly timeoutMs?: number
    readonly stream?: StreamMode
}

export interface MarkupResult {
    /** UTF-8 markup exactly as React produced it. */
    readonly markup: Uint8Array
    /** Assets and table data; serialized with `registry.sideChannel()`. */
    readonly registry: RenderRegistry
    readonly mode: 'web' | 'node'
}

/** Error raised when React reported errors during the render. */
export class ReactRenderError extends Error {
    constructor(
        readonly errors: readonly unknown[],
        readonly componentStack: string | undefined,
    ) {
        const first = errors[0]
        super(first instanceof Error ? first.message : String(first), {
            cause: first,
        })
        this.name = 'ReactRenderError'
    }
}

interface WebPrerender {
    (
        children: ReactNode,
        options: object,
    ): Promise<{ prelude: ReadableStream<Uint8Array> }>
}

interface NodePrerender {
    (
        children: ReactNode,
        options: object,
    ): Promise<{ prelude: AsyncIterable<Uint8Array> }>
}

const staticApi = ReactDomStatic as unknown as {
    prerender?: WebPrerender
    prerenderToNodeStream?: NodePrerender
}

/**
 * Picks the renderer. `react-dom/static` exposes `prerender` (Web Streams) in
 * its Node build only since React 19.2; 19.0 and 19.1 offer
 * `prerenderToNodeStream` there (and `prerender` in `static.edge`/`browser`).
 */
export function resolveStreamMode(mode: StreamMode = 'auto'): 'web' | 'node' {
    if (mode === 'web' && !staticApi.prerender) {
        throw new Error(
            'react-dom/static has no prerender() in this React version',
        )
    }
    if (mode === 'node' && !staticApi.prerenderToNodeStream) {
        throw new Error('react-dom/static has no prerenderToNodeStream()')
    }
    if (mode !== 'auto') return mode
    return staticApi.prerender ? 'web' : 'node'
}

async function collectWeb(
    stream: ReadableStream<Uint8Array>,
): Promise<Uint8Array> {
    const chunks: Uint8Array[] = []
    let length = 0
    const reader = stream.getReader()
    for (;;) {
        // A stream is read chunk by chunk.
        // oxlint-disable-next-line no-await-in-loop
        const { done, value } = await reader.read()
        if (done) break
        chunks.push(value)
        length += value.byteLength
    }
    return concat(chunks, length)
}

async function collectNode(
    stream: AsyncIterable<Uint8Array>,
): Promise<Uint8Array> {
    const chunks: Uint8Array[] = []
    let length = 0
    for await (const chunk of stream) {
        chunks.push(chunk)
        length += chunk.byteLength
    }
    return concat(chunks, length)
}

function concat(chunks: Uint8Array[], length: number): Uint8Array {
    if (chunks.length === 1) return chunks[0] as Uint8Array
    const out = new Uint8Array(length)
    let offset = 0
    for (const chunk of chunks) {
        out.set(chunk, offset)
        offset += chunk.byteLength
    }
    return out
}

function combineSignals(options: RenderToMarkupOptions): {
    signal: AbortSignal | undefined
    dispose: () => void
} {
    if (options.timeoutMs === undefined) {
        return { signal: options.signal, dispose: () => {} }
    }
    const controller = new AbortController()
    // A ref'd timer: AbortSignal.timeout() is unref'd, so a never-settling
    // promise would let Node exit silently instead of failing the render.
    const timer = setTimeout(
        () =>
            controller.abort(
                new Error(`PDF render timed out after ${options.timeoutMs} ms`),
            ),
        options.timeoutMs,
    )
    const forward = () => controller.abort(options.signal?.reason)
    options.signal?.addEventListener('abort', forward, { once: true })
    return {
        signal: controller.signal,
        dispose: () => {
            clearTimeout(timer)
            options.signal?.removeEventListener('abort', forward)
        },
    }
}

/**
 * Renders RentnerPDF React components with `react-dom/static`. Waits for all
 * Suspense data; any error React reports (also inside Suspense boundaries,
 * where React would otherwise fall back silently) rejects the render.
 */
export async function renderToMarkup(
    element: ReactNode,
    options: RenderToMarkupOptions = {},
): Promise<MarkupResult> {
    const registry = createRegistry()
    const errors: unknown[] = []
    let componentStack: string | undefined
    const onError = (error: unknown, info?: { componentStack?: string }) => {
        errors.push(error)
        componentStack ??= info?.componentStack ?? undefined
    }
    const root = createElement(RegistryContext, { value: registry }, element)
    const mode = resolveStreamMode(options.stream)
    const { signal, dispose } = combineSignals(options)
    try {
        const renderOptions = signal ? { onError, signal } : { onError }
        const markup =
            mode === 'web'
                ? await collectWeb(
                      (
                          await (staticApi.prerender as WebPrerender)(
                              root,
                              renderOptions,
                          )
                      ).prelude,
                  )
                : await collectNode(
                      (
                          await (
                              staticApi.prerenderToNodeStream as NodePrerender
                          )(root, renderOptions)
                      ).prelude,
                  )
        if (errors.length > 0)
            throw new ReactRenderError(errors, componentStack)
        return { markup, registry, mode }
    } catch (error) {
        if (error instanceof ReactRenderError) throw error
        throw new ReactRenderError(
            errors.length > 0 ? errors : [error],
            componentStack,
        )
    } finally {
        dispose()
    }
}
