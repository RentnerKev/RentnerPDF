// The page's side of the viewer: what it makes of the replies of a worker,
// and files that arrive in parts.
import { describe, expect, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import { openPdf, PdfPasswordError } from '../../viewer/core.ts'
import type {
    ViewerRequest,
    ViewerResponse,
} from '../../viewer/Types/protocol.ts'
import { fixture } from '../fixtures.ts'

type Reply = ViewerResponse | Event | Error | undefined | object

/** Opens files in workers that answer every request with `answer`. */
async function withWorkers(
    answer: (request: ViewerRequest, worker: number) => Reply,
    run: (terminated: readonly number[]) => Promise<void>,
): Promise<void> {
    const terminated: number[] = []
    let workers = 0
    class ScriptedWorker extends EventTarget {
        readonly id = ++workers
        postMessage(request: ViewerRequest) {
            if (request.type === 'prepare') return
            const reply = answer(request, this.id)
            if (reply instanceof Error) throw reply
            queueMicrotask(() =>
                this.dispatchEvent(
                    reply instanceof Event
                        ? reply
                        : new MessageEvent('message', { data: reply }),
                ),
            )
        }
        terminate() {
            terminated.push(this.id)
        }
    }
    const { Worker } = globalThis
    globalThis.Worker = ScriptedWorker as unknown as typeof Worker
    try {
        await run(terminated)
    } finally {
        globalThis.Worker = Worker
    }
}

const opened = (sizes: unknown = new Float64Array([100, 200])) => ({
    type: 'opened',
    encrypted: false,
    sizes,
})
const file = new Blob(['PDF'])

const locked = async () => {
    const pdf = await PDF.load(fixture('pdf/viewer-form.pdf'))
    pdf.setProtection({ userPassword: 'geheim' })
    return pdf.save()
}

const randomBytes = (length: number) => {
    const bytes = new Uint8Array(length)
    for (let at = 0; at < length; at += 65_536)
        crypto.getRandomValues(bytes.subarray(at, at + 65_536))
    return bytes
}

/** A file with much more data than its page and its invoice need. */
const large = async () => {
    const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
    pdf.addAttachment('factur-x.xml', fixture('zugferd/factur-x.xml'))
    pdf.addAttachment('data.bin', randomBytes(3_000_000))
    return pdf.save()
}

describe('replies of the viewer worker', () => {
    test('a document needs valid page sizes', async () => {
        for (const sizes of [
            [100, 200],
            new Float64Array(),
            new Float64Array([100]),
            new Float64Array([100, 0]),
            new Float64Array([NaN, 100]),
        ])
            // eslint-disable-next-line no-await-in-loop -- One worker after another.
            await withWorkers(
                () => opened(sizes),
                async (terminated) => {
                    await expect(openPdf(file)).rejects.toThrow(
                        'Invalid PDF viewer page dimensions',
                    )
                    expect(terminated).toEqual([1])
                },
            )
    })

    test('an answer to another question is an error', async () => {
        await withWorkers(
            () => ({ type: 'outline', items: [] }),
            async () => {
                await expect(openPdf(file)).rejects.toThrow(
                    'Expected PDF viewer to open',
                )
            },
        )
        await withWorkers(
            () => opened(),
            async () => {
                const pdf = await openPdf(file)
                await expect(pdf.renderPage(0)).rejects.toThrow(
                    'Expected PDF viewer pixels',
                )
                await expect(pdf.getPageContent(0)).rejects.toThrow(
                    'Expected PDF page content',
                )
                await expect(pdf.getOutline()).rejects.toThrow(
                    'Expected PDF bookmarks',
                )
                await expect(pdf.getInvoiceFile()).rejects.toThrow(
                    'Expected invoice data',
                )
                await expect(
                    pdf.getPdfBlob({ formValues: { name: 'x' } }),
                ).rejects.toThrow('Expected a PDF file')
                pdf.close()
            },
        )
        await withWorkers(
            () => ({}),
            async () => {
                await expect(openPdf(file)).rejects.toThrow(
                    'Invalid PDF viewer reply',
                )
            },
        )
    })

    test('a worker that cannot load or answer fails its file', async () => {
        const failures: [Reply, string][] = [
            [new ErrorEvent('error', { message: 'blocked' }), 'blocked'],
            [new ErrorEvent('error'), 'PDF viewer worker failed to load'],
            [new MessageEvent('messageerror'), 'Cannot read PDF viewer reply'],
            [new Error('cannot be cloned'), 'cannot be cloned'],
        ]
        for (const [reply, message] of failures)
            // eslint-disable-next-line no-await-in-loop -- One worker after another.
            await withWorkers(
                () => reply,
                async (terminated) => {
                    await expect(openPdf(file)).rejects.toThrow(message)
                    expect(terminated).toEqual([1])
                },
            )
    })

    test('a page that stops the engine gets a new worker for the next', async () => {
        await withWorkers(
            (request, worker) => {
                if (request.type === 'open') return opened()
                return worker === 1
                    ? {
                          type: 'failed',
                          error: { name: 'RuntimeError', message: 'stopped' },
                      }
                    : { type: 'outline', items: [] }
            },
            async (terminated) => {
                const pdf = await openPdf(file)
                await expect(pdf.getOutline()).rejects.toThrow('stopped')
                expect(terminated).toEqual([1])
                expect(await pdf.getOutline()).toEqual([])
                pdf.close()
                expect(terminated).toEqual([1, 2])
            },
        )
    })

    test('a file never changes its pages while it is open', async () => {
        await withWorkers(
            (request, worker) => {
                if (request.type !== 'open')
                    return {
                        type: 'failed',
                        error: { name: 'RuntimeError', message: 'stopped' },
                    }
                return opened(new Float64Array([100, 200 + worker]))
            },
            async () => {
                const pdf = await openPdf(file)
                await expect(pdf.getOutline()).rejects.toThrow('stopped')
                await expect(pdf.getOutline()).rejects.toThrow(
                    'PDF page dimensions changed while loading',
                )
                pdf.close()
            },
        )
    })
})

describe('a locked file', () => {
    test('says whether a password was missing or wrong', async () => {
        const source = await locked()
        const missing = await openPdf(source).catch((error: unknown) => error)
        expect(missing).toBeInstanceOf(PdfPasswordError)
        expect(missing).toMatchObject({
            code: 'PASSWORD_REQUIRED',
            incorrect: false,
        })
        await expect(
            openPdf(source, { password: 'falsch' }),
        ).rejects.toMatchObject({
            code: 'INCORRECT_PASSWORD',
        })
    })

    test('asks until the caller gives up or knows the password', async () => {
        const source = await locked()
        const asked: boolean[] = []
        await expect(
            openPdf(source, {
                onPassword: (incorrect) => {
                    asked.push(incorrect)
                    if (asked.length > 2) throw new Error('given up')
                    return 'falsch'
                },
            }),
        ).rejects.toThrow('given up')
        expect(asked).toEqual([false, true, true])

        const pdf = await openPdf(source, { onPassword: () => 'geheim' })
        expect(pdf.isEncrypted).toBe(true)
        // The original file can be saved, but its form cannot be filled in.
        expect((await pdf.getPdfBlob()).size).toBe(source.length)
        await expect(
            pdf.getPdfBlob({ formValues: { notes: 'x' } }),
        ).rejects.toThrow('Cannot modify encrypted PDF forms')
        pdf.close()
    })
})

describe('a file that arrives in parts', () => {
    test('opens before all of it is there and saves all of it', async () => {
        const bytes = await large()
        const ranges: string[] = []
        const server = Bun.serve({
            port: 0,
            fetch(request) {
                const range = request.headers.get('range')
                const headers = {
                    'accept-ranges': 'bytes',
                    etag: '"1"',
                    'content-type': 'application/pdf',
                }
                if (range === null)
                    return new Response(new Uint8Array(bytes), {
                        headers: {
                            ...headers,
                            'content-length': String(bytes.length),
                        },
                    })
                ranges.push(range)
                const [, from, to] = /bytes=(\d+)-(\d+)/.exec(range)!
                const end = Math.min(Number(to), bytes.length - 1)
                return new Response(bytes.slice(Number(from), end + 1), {
                    status: 206,
                    headers: {
                        ...headers,
                        'content-range': `bytes ${from}-${end}/${bytes.length}`,
                    },
                })
            },
        })
        try {
            const url = new URL('/large.pdf', server.url)
            const pdf = await openPdf(url)
            expect(pdf.pageCount).toBe(1)
            const frame = await pdf.renderPage(0)
            expect(frame.rgba.some((value) => value !== 255)).toBe(true)
            const invoice = await pdf.getInvoiceFile()
            expect(await invoice?.xml.text()).toBe(
                new TextDecoder().decode(fixture('zugferd/factur-x.xml')),
            )
            expect(ranges.length).toBeGreaterThan(0)
            const saved = await (await pdf.getPdfBlob()).bytes()
            expect(Buffer.compare(saved, bytes)).toBe(0)
            pdf.close()
        } finally {
            await server.stop(true)
        }
    })
})
