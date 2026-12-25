// React's static renderer through a namespace import with feature detection
// (Spike E): the Node build of react-dom/static has `prerender` only since
// React 19.2, older 19.x releases offer `prerenderToNodeStream` there, and
// edge and browser builds only `prerender`. A named import of a missing
// export would fail when the module links.
import type { ReactNode } from 'react'
import * as ReactDomStatic from 'react-dom/static'
import type { PrerenderOptions } from 'react-dom/static'
import { concatBytes, utf8Encoder } from '../engine/bytes.ts'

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

interface NodeReadableStream extends AsyncIterable<Uint8Array | string> {
    on(event: 'data', listener: (chunk: Uint8Array | string) => void): this
    on(event: 'end', listener: () => void): this
    on(event: 'error', listener: (error: unknown) => void): this
}

/** A Web stream from `prerender` or a Node.js stream from `prerenderToNodeStream`. */
type PreludeStream =
    AsyncIterable<Uint8Array | string> | ReadableStream<Uint8Array>

function isNodeReadable(stream: PreludeStream): stream is NodeReadableStream {
    return typeof Reflect.get(stream, 'on') === 'function'
}

function isWebReadable(
    stream: PreludeStream,
): stream is ReadableStream<Uint8Array> {
    return typeof Reflect.get(stream, 'getReader') === 'function'
}

/**
 * Reads the prelude into one UTF-8 buffer: Node streams through `.on('data')`
 * (avoiding async-iterator overhead), Web streams through a reader (which also
 * handles Safari without `Symbol.asyncIterator`), and other async iterables
 * through `for await`.
 */
export async function readStream(stream: PreludeStream): Promise<Uint8Array> {
    if (isNodeReadable(stream)) {
        return new Promise<Uint8Array>((resolve, reject) => {
            const chunks: Uint8Array[] = []
            let length = 0
            stream.on('data', (chunk) => {
                const bytes =
                    typeof chunk === 'string'
                        ? utf8Encoder().encode(chunk)
                        : chunk
                chunks.push(bytes)
                length += bytes.length
            })
            stream.on('end', () => resolve(concatBytes(chunks, length)))
            stream.on('error', reject)
        })
    }
    if (isWebReadable(stream)) {
        const chunks: Uint8Array[] = []
        let length = 0
        const reader = stream.getReader()
        try {
            for (;;) {
                // eslint-disable-next-line no-await-in-loop -- the reader delivers chunks in order
                const { done, value } = await reader.read()
                if (done) break
                chunks.push(value)
                length += value.length
            }
        } finally {
            reader.releaseLock()
        }
        return concatBytes(chunks, length)
    }
    const chunks: Uint8Array[] = []
    let length = 0
    for await (const chunk of stream) {
        const bytes =
            typeof chunk === 'string' ? utf8Encoder().encode(chunk) : chunk
        chunks.push(bytes)
        length += bytes.length
    }
    return concatBytes(chunks, length)
}

function isPostponed(result: PrerenderResult<unknown>): boolean {
    return result.postponed !== null && result.postponed !== undefined
}

const prerenderToNodeStreamFn: PrerenderToNodeStream | undefined = (() => {
    const fn: unknown = Reflect.get(ReactDomStatic, 'prerenderToNodeStream')
    return typeof fn === 'function' ? (fn as PrerenderToNodeStream) : undefined
})()

const prerenderFn: Prerender | undefined = (() => {
    const fn: unknown = Reflect.get(ReactDomStatic, 'prerender')
    return typeof fn === 'function' ? (fn as Prerender) : undefined
})()

/**
 * Renders `node` with `prerenderToNodeStream` in Node.js (avoiding Web Streams
 * overhead) or `prerender` in browser/edge runtimes, and collects the markup as
 * UTF-8 bytes.
 */
export async function prerenderMarkup(
    node: ReactNode,
    options: PrerenderOptions,
): Promise<Prerendered> {
    if (prerenderToNodeStreamFn !== undefined) {
        const result = await prerenderToNodeStreamFn(node, options)
        return {
            markup: await readStream(result.prelude),
            postponed: isPostponed(result),
        }
    }
    if (prerenderFn !== undefined) {
        const result = await prerenderFn(node, options)
        return {
            markup: await readStream(result.prelude),
            postponed: isPostponed(result),
        }
    }
    throw new Error(
        'react-dom/static has neither prerender nor prerenderToNodeStream; @rentnerkev/pdf/react needs react-dom 19 or later',
    )
}
