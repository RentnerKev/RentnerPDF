// React's static renderer through a namespace import with feature detection
// (Spike E): the Node build of react-dom/static has `prerender` only since
// React 19.2, older 19.x releases offer `prerenderToNodeStream` there, and
// edge and browser builds only `prerender`. A named import of a missing
// export would fail when the module links.
import type { ReactNode } from 'react'
import * as ReactDomStatic from 'react-dom/static'
import type { PrerenderOptions } from 'react-dom/static'
import { readStream } from './read-stream.ts'
import type { Prerendered } from './Types/render.types.ts'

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
