// The render lifecycle behind `usePdf`: debounce, cancellation of stale
// renders through the signal, and the kept PDF on failure.
import { describe, expect, test } from 'bun:test'
import { RentnerPdfError } from '../../engine/errors.ts'
import type { RenderOptions } from '../../engine/Types/render-options.types.ts'
import type { RenderResult } from '../../engine/Types/render-result.types.ts'
import { document, page, text } from '../../ir/factories.ts'
import {
    debounceDelay,
    initialPdfState,
    schedulePdfRender,
} from '../../react/pdf-render.ts'
import type {
    PdfRenderer,
    UsePdfState,
} from '../../react/Types/preview.types.ts'

function doc(label: string) {
    return document({}, [page({}, [text(label)])])
}

function result(label: string): RenderResult {
    return {
        pdf: new TextEncoder().encode(`%PDF-${label}`),
        pageCount: 1,
        warnings: [
            {
                code: 'UNKNOWN_CLASS',
                message: `warning of ${label}`,
                className: 'x',
            },
        ],
        diagnostics: [],
        imageDiagnostics: [],
    }
}

/** A renderer that answers when the test resolves the render. */
function manualRenderer() {
    const calls: {
        label: string
        signal: AbortSignal | undefined
        onProgress: RenderOptions['onProgress']
        resolve: (value: RenderResult) => void
        reject: (reason: unknown) => void
    }[] = []
    const renderer: PdfRenderer = {
        renderDetailed: (input, options?: RenderOptions) =>
            new Promise<RenderResult>((resolve, reject) => {
                const label = JSON.stringify(input)
                calls.push({
                    label,
                    signal: options?.signal,
                    onProgress: options?.onProgress,
                    resolve,
                    reject,
                })
            }),
    }
    return { renderer, calls }
}

/** A state holder that applies updates like React's functional setState. */
function stateHolder() {
    let state: UsePdfState = initialPdfState
    function update(change: (current: UsePdfState) => UsePdfState) {
        state = change(state)
    }
    return { update, current: () => state }
}

function tick(ms = 0): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms))
}

describe('schedulePdfRender', () => {
    test('shows the progress while the document renders', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        schedulePdfRender({
            document: doc('a'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        const call = calls[0]
        call?.onProgress?.({
            stage: 'write',
            page: 4,
            pages: 134,
            fraction: 0.5,
        })
        expect(holder.current()).toMatchObject({
            status: 'rendering',
            progress: { stage: 'write', page: 4, pages: 134 },
        })
        call?.resolve(result('a'))
        await tick()
        expect(holder.current().status).toBe('done')
        expect(holder.current().progress).toBeUndefined()

        // The next render starts without the old progress, and a failed
        // one drops its own.
        const cancel = schedulePdfRender({
            document: doc('b'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        expect(holder.current()).toMatchObject({ status: 'rendering' })
        await tick()
        calls[1]?.onProgress?.({ stage: 'layout', fraction: 0.1 })
        calls[1]?.reject(new Error('broken'))
        await tick()
        expect(holder.current().status).toBe('failed')
        expect(holder.current().progress).toBeUndefined()
        cancel()
        // Updates of a cancelled render are dropped.
        calls[1]?.onProgress?.({ stage: 'write', fraction: 0.6 })
        expect(holder.current().progress).toBeUndefined()
    })

    test('renders after the debounce and reports the PDF', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        schedulePdfRender({
            document: doc('a'),
            engine: () => renderer,
            debounceMs: 20,
            update: holder.update,
        })
        expect(holder.current().status).toBe('rendering')
        await tick(5)
        expect(calls).toHaveLength(0)
        await tick(30)
        expect(calls).toHaveLength(1)
        calls[0]?.resolve(result('a'))
        await tick()
        const state = holder.current()
        expect(state).toMatchObject({ status: 'done', pageCount: 1 })
        expect(state.warnings).toHaveLength(1)
        expect(new TextDecoder().decode(state.pdf)).toBe('%PDF-a')
    })

    test('cancelling before the debounce ends never renders', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        const cancel = schedulePdfRender({
            document: doc('a'),
            engine: () => renderer,
            debounceMs: 10,
            update: holder.update,
        })
        cancel()
        await tick(30)
        expect(calls).toHaveLength(0)
    })

    test('cancelling aborts the render and drops its result', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        const cancel = schedulePdfRender({
            document: doc('a'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        expect(calls).toHaveLength(1)
        cancel()
        expect(calls[0]?.signal?.aborted).toBe(true)
        calls[0]?.resolve(result('stale'))
        calls[0]?.reject(new RentnerPdfError('ABORTED', 'aborted'))
        await tick()
        expect(holder.current()).toMatchObject({ status: 'rendering' })
        expect(holder.current().pdf).toBeUndefined()
    })

    test('cancelling while the renderer loads prevents stale work', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        const { promise, resolve } = Promise.withResolvers<PdfRenderer>()
        const cancel = schedulePdfRender({
            document: doc('a'),
            engine: () => promise,
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        cancel()
        resolve(renderer)
        await tick()
        expect(calls).toHaveLength(0)
    })

    test('a failed document keeps the previous PDF and reports the error', async () => {
        const { renderer, calls } = manualRenderer()
        const holder = stateHolder()
        schedulePdfRender({
            document: doc('a'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        calls[0]?.resolve(result('a'))
        await tick()
        const done = holder.current()
        schedulePdfRender({
            document: doc('b'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        expect(holder.current()).toMatchObject({
            status: 'rendering',
            pdf: done.pdf,
        })
        await tick()
        const error = new RentnerPdfError('INVALID_DOCUMENT', 'broken')
        calls[1]?.reject(error)
        await tick()
        expect(holder.current()).toMatchObject({
            status: 'failed',
            error,
            pdf: done.pdf,
        })
        schedulePdfRender({
            document: doc('c'),
            engine: () => renderer,
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        calls[2]?.resolve(result('c'))
        await tick()
        expect(holder.current().status).toBe('done')
        expect(holder.current().error).toBeUndefined()
    })

    test('the engine may be a promise or a function that returns one', async () => {
        const { renderer, calls } = manualRenderer()
        let created = 0
        async function lazy(): Promise<PdfRenderer> {
            created++
            return renderer
        }
        for (const engine of [Promise.resolve(renderer), lazy]) {
            const holder = stateHolder()
            schedulePdfRender({
                document: doc('a'),
                engine: () => engine,
                debounceMs: 0,
                update: holder.update,
            })
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            await tick()
            calls.at(-1)?.resolve(result('a'))
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            await tick()
            expect(holder.current().status).toBe('done')
        }
        expect(created).toBe(1)
    })

    test('an engine that cannot be created fails the render', async () => {
        const holder = stateHolder()
        const reason = new Error('no worker here')
        schedulePdfRender({
            document: doc('a'),
            engine: () => () => Promise.reject(reason),
            debounceMs: 0,
            update: holder.update,
        })
        await tick()
        expect(holder.current()).toMatchObject({
            status: 'failed',
            error: reason,
        })
    })
})

describe('debounceDelay', () => {
    test('defaults to 200 ms and rejects invalid delays', () => {
        expect(debounceDelay(undefined)).toBe(200)
        expect(debounceDelay(0)).toBe(0)
        expect(() => debounceDelay(-1)).toThrow(RangeError)
        expect(() => debounceDelay(Number.NaN)).toThrow(RangeError)
    })
})
