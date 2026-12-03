// React's static renderer through a namespace import with feature detection
// (Spike E): the Node build of react-dom/static has `prerender` only since
// React 19.2, older 19.x releases offer `prerenderToNodeStream` there, and
// edge and browser builds only `prerender`. A named import of a missing
// export would fail when the module links.
import type { ReactNode } from 'react'
import * as ReactDomStatic from 'react-dom/static'
import type { PrerenderOptions } from 'react-dom/static'

/** What a prerender produced: the markup and whether React postponed parts. */
export interface Prerendered {
    readonly markup: Uint8Array
    readonly postponed: boolean
}

interface PrerenderResult<Prelude> {
    readonly prelude: Prelude
    readonly postponed?: unknown
}

type Prerender = (
    node: ReactNode,
    options: PrerenderOptions,
) => Promise<PrerenderResult<ReadableStream<Uint8Array>>>

type PrerenderToNodeStream = (
    node: ReactNode,
    options: PrerenderOptions,
) => Promise<PrerenderResult<AsyncIterable<Uint8Array | string>>>

/** Joins the prelude's chunks into one buffer for the engine. */
const concat = (chunks: readonly Uint8Array[]): Uint8Array => {
    if (chunks.length === 1 && chunks[0] !== undefined) return chunks[0]
    let length = 0
    for (const chunk of chunks) length += chunk.byteLength
    const markup = new Uint8Array(length)
    let offset = 0
    for (const chunk of chunks) {
        markup.set(chunk, offset)
        offset += chunk.byteLength
    }
    return markup
}

/** A Web stream from `prerender` or a Node.js stream from `prerenderToNodeStream`. */
type PreludeStream =
    AsyncIterable<Uint8Array | string> | ReadableStream<Uint8Array>

const isAsyncIterable = (
    stream: PreludeStream,
): stream is AsyncIterable<Uint8Array | string> =>
    typeof Reflect.get(stream, Symbol.asyncIterator) === 'function'

/** Reads the prelude; Web streams without async iteration (Safari) through a reader. */
export async function readStream(stream: PreludeStream): Promise<Uint8Array> {
    const chunks: Uint8Array[] = []
    if (isAsyncIterable(stream)) {
        let utf8: TextEncoder | undefined
        for await (const chunk of stream) {
            chunks.push(
                typeof chunk === 'string'
                    ? (utf8 ??= new TextEncoder()).encode(chunk)
                    : chunk,
            )
        }
        return concat(chunks)
    }
    const reader = (stream as ReadableStream<Uint8Array>).getReader()
    try {
        for (;;) {
            // oxlint-disable-next-line no-await-in-loop -- the reader delivers chunks in order
            const { done, value } = await reader.read()
            if (done) break
            chunks.push(value)
        }
    } finally {
        reader.releaseLock()
    }
    return concat(chunks)
}

const isPostponed = (result: PrerenderResult<unknown>): boolean =>
    result.postponed !== null && result.postponed !== undefined

/**
 * Renders `node` with `prerender` where react-dom has it, else with
 * `prerenderToNodeStream`, and collects the markup as UTF-8 bytes.
 */
export async function prerenderMarkup(
    node: ReactNode,
    options: PrerenderOptions,
): Promise<Prerendered> {
    const prerender: unknown = Reflect.get(ReactDomStatic, 'prerender')
    if (typeof prerender === 'function') {
        const result = await (prerender as Prerender)(node, options)
        return {
            markup: await readStream(result.prelude),
            postponed: isPostponed(result),
        }
    }
    const toNodeStream: unknown = Reflect.get(
        ReactDomStatic,
        'prerenderToNodeStream',
    )
    if (typeof toNodeStream === 'function') {
        const result = await (toNodeStream as PrerenderToNodeStream)(
            node,
            options,
        )
        return {
            markup: await readStream(result.prelude),
            postponed: isPostponed(result),
        }
    }
    throw new Error(
        'react-dom/static has neither prerender nor prerenderToNodeStream; @rentnerkev/pdf/react needs react-dom 19 or later',
    )
}
