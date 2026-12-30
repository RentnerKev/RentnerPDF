// The worker checks page: each check runs the published package in this
// browser and returns plain data for the Playwright tests in e2e/.
import {
    createWorkerEngine,
    readXmlInvoice,
    RentnerPdfError,
} from '@rentnerkev/pdf'
import { openPdf } from '@rentnerkev/pdf/viewer/core'
import wasmUrl from '@rentnerkev/pdf/wasm-binary?url'
import { ASSET_BASE_URL, createPdfEngine } from '../pdf/engine.ts'
import {
    brokenDocument,
    type Draft,
    imageDocument,
    invoiceDocument,
} from '../pdf/invoice.tsx'
import { viewerInvoice } from '../viewer/invoice.ts'
import { containsColor, revisionColors } from '../viewer/markers.ts'
import { featureChecks } from './features.ts'
import { receivedInvoice } from './received-invoice.ts'
import { compareXmlInvoices, handWrittenCii } from './xml-invoices.ts'

/** How a call settled, as data Playwright can read. */
export type Outcome =
    | { readonly ok: true }
    | {
          readonly ok: false
          readonly name: string
          readonly code?: string
          readonly message: string
          readonly cause?: string
      }

function draft(change: Partial<Draft> = {}): Draft {
    return {
        number: 'RE-2026-0042',
        customer: 'Example Ltd',
        items: 60,
        loadMs: 0,
        ...change,
    }
}

/** A draft whose table makes the engine work for a while. */
function largeDraft(): Draft {
    return draft({ items: 1500 })
}

function wait(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms))
}

function header(pdf: Uint8Array): string {
    return new TextDecoder().decode(pdf.subarray(0, 5))
}

function describe(error: unknown): Outcome {
    if (!(error instanceof Error)) {
        return { ok: false, name: typeof error, message: String(error) }
    }
    const cause = error.cause instanceof Error ? error.cause.message : undefined
    return {
        ok: false,
        name: error.name,
        message: error.message,
        ...(error instanceof RentnerPdfError ? { code: error.code } : {}),
        ...(cause === undefined ? {} : { cause }),
    }
}

function outcome(promise: Promise<unknown>): Promise<Outcome> {
    return promise.then(
        (): Outcome => ({ ok: true }),
        (error: unknown) => describe(error),
    )
}

/** A 1×1 PNG. */
function pngBytes(): Uint8Array {
    return Uint8Array.from(
        atob(
            'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
        ),
        (char) => char.charCodeAt(0),
    )
}

/** A module worker from a script that throws while it loads. */
function throwingWorker(): Worker {
    return new Worker(
        URL.createObjectURL(
            new Blob(['throw new Error("worker setup failed")'], {
                type: 'text/javascript',
            }),
        ),
        { type: 'module' },
    )
}

const checks = {
    /** readXmlInvoice() next to the DOMParser of the browser. */
    xmlInvoices: compareXmlInvoices,

    /** openInvoice() with XML and PDFs. */
    receivedInvoice,

    /** Page export, merging and render progress in the worker. */
    ...featureChecks,

    /** The browser's isolation state; the worker engine must not need it. */
    isolation: () => ({
        crossOriginIsolated: globalThis.crossOriginIsolated,
        sharedArrayBuffer: typeof SharedArrayBuffer !== 'undefined',
    }),

    /** Renders the invoice: components, async data, context, a table. */
    async render() {
        const engine = await createPdfEngine()
        try {
            const result = await engine.renderDetailed(
                invoiceDocument(draft({ loadMs: 20 })),
            )
            return {
                backend: engine.backend,
                version: engine.version,
                header: header(result.pdf),
                pageCount: result.pageCount,
                warnings: result.warnings.map((warning) => warning.code),
            }
        } finally {
            await engine.close()
        }
    },

    /** The files that the Vite plugin serves, without `assetBaseUrl`. */
    async engineFiles() {
        const engine = await createPdfEngine()
        try {
            return {
                backend: engine.backend,
                header: header(await engine.render(invoiceDocument(draft()))),
                invoice: (await readXmlInvoice(handWrittenCii)).status,
            }
        } finally {
            await engine.close()
        }
    },

    /** The worker of the package: no `worker`, also with other options. */
    async packageWorker() {
        const document = invoiceDocument(draft())
        const [packaged, own, directory] = await Promise.all([
            createWorkerEngine(),
            createPdfEngine(),
            createWorkerEngine({ assetBaseUrl: ASSET_BASE_URL }),
        ])
        const font = await fetch('/NotoColorEmoji-COLRv1-Subset.ttf')
        const fonts = await createWorkerEngine({
            fonts: [new Uint8Array(await font.arrayBuffer())],
        })
        try {
            const [pdf, expected, fromDirectory, ownFonts] = await Promise.all([
                packaged.render(document),
                own.render(document),
                directory.render(document),
                fonts.render(document),
            ])
            return {
                backend: packaged.backend,
                header: header(pdf),
                sameAsOwnWorker:
                    pdf.length === expected.length &&
                    pdf.every((byte, index) => byte === expected[index]),
                fromDirectory: header(fromDirectory),
                ownFonts: header(ownFonts),
            }
        } finally {
            await Promise.all(
                [packaged, own, directory, fonts].map((engine) =>
                    engine.close(),
                ),
            )
        }
    },

    /** The package's files in a directory of the app: `assetBaseUrl`. */
    async assetDirectory() {
        const engine = await createPdfEngine({ assetBaseUrl: ASSET_BASE_URL })
        try {
            return header(await engine.render(invoiceDocument(draft())))
        } finally {
            await engine.close()
        }
    },

    /** The page keeps running timers while the worker renders. */
    async responsive() {
        const engine = await createPdfEngine()
        try {
            // Load the engine first, so only the render is measured.
            await engine.render(invoiceDocument(draft({ items: 1 })))
            let ticks = 0
            const timer = setInterval(() => {
                ticks += 1
            }, 5)
            const started = performance.now()
            const pdf = await engine.render(invoiceDocument(largeDraft()))
            const renderMs = performance.now() - started
            clearInterval(timer)
            return { header: header(pdf), renderMs, ticks }
        } finally {
            await engine.close()
        }
    },

    /** An engine error from the worker becomes a RentnerPdfError. */
    async engineError() {
        const engine = await createPdfEngine()
        try {
            return await outcome(engine.render(brokenDocument()))
        } finally {
            await engine.close()
        }
    },

    /** A queued render whose signal aborts never reaches the worker. */
    async cancelQueued() {
        const engine = await createPdfEngine()
        try {
            await engine.render(invoiceDocument(draft({ items: 1 })))
            const busy = engine.render(invoiceDocument(largeDraft()))
            const controller = new AbortController()
            const queued = outcome(
                engine.render(invoiceDocument(draft()), {
                    signal: controller.signal,
                }),
            )
            await wait(20)
            const started = performance.now()
            controller.abort(new Error('newer draft'))
            const aborted = await queued
            const abortMs = performance.now() - started
            return { aborted, abortMs, busy: header(await busy) }
        } finally {
            await engine.close()
        }
    },

    /** A signal stops a component that waits for data, on the page. */
    async cancelEvaluation() {
        const engine = await createPdfEngine()
        try {
            const controller = new AbortController()
            const rendering = outcome(
                engine.render(invoiceDocument(draft({ loadMs: 60_000 })), {
                    signal: controller.signal,
                }),
            )
            await wait(50)
            const started = performance.now()
            controller.abort()
            const aborted = await rendering
            const abortMs = performance.now() - started
            const after = header(await engine.render(invoiceDocument(draft())))
            return { aborted, abortMs, after }
        } finally {
            await engine.close()
        }
    },

    /** close() cancels the render in the worker and stops the worker. */
    async closeWhileRendering() {
        const engine = await createPdfEngine()
        await engine.render(invoiceDocument(draft({ items: 1 })))
        const rendering = outcome(engine.render(invoiceDocument(largeDraft())))
        await wait(20)
        await engine.close()
        const pending = await rendering
        const later = await outcome(engine.render(invoiceDocument(draft())))
        const font = await outcome(engine.registerFont(new Uint8Array(4)))
        // A new engine starts its own worker.
        const next = await createPdfEngine()
        try {
            return {
                pending,
                later,
                font,
                recreated: header(await next.render(invoiceDocument(draft()))),
            }
        } finally {
            await next.close()
        }
    },

    /** A worker that fails to load rejects createWorkerEngine(). */
    failingWorker: () =>
        outcome(
            createWorkerEngine({
                worker: throwingWorker(),
                assetBaseUrl: ASSET_BASE_URL,
            }),
        ),

    /** A wrong asset directory rejects createWorkerEngine() in the worker. */
    missingAssets: () =>
        outcome(createPdfEngine({ assetBaseUrl: '/missing/' })),

    /** The caller's font and image bytes stay usable after crossing. */
    async callerBuffers() {
        // The bundled fonts' list names the files; any of them will do.
        const fonts = `${ASSET_BASE_URL}fonts/`
        const sources = (await (
            await fetch(`${fonts}sources.json`)
        ).json()) as {
            readonly files: readonly { readonly name: string }[]
        }
        const response = await fetch(`${fonts}${sources.files[0]?.name}`)
        const font = new Uint8Array(await response.arrayBuffer())
        const image = pngBytes()
        const sizes = [font.byteLength, image.byteLength]
        const engine = await createPdfEngine()
        try {
            await engine.registerFont(font)
            const pdf = await engine.render(imageDocument(image))
            return {
                header: header(pdf),
                kept:
                    font.byteLength === sizes[0] &&
                    image.byteLength === sizes[1],
            }
        } finally {
            await engine.close()
        }
    },

    /** `wasmModule` from `@rentnerkev/pdf/wasm-binary?url`. */
    async wasmModuleUrl() {
        const engine = await createPdfEngine({ wasmModule: wasmUrl })
        try {
            return {
                url: new URL(wasmUrl, location.href).pathname,
                header: header(await engine.render(invoiceDocument(draft()))),
            }
        } finally {
            await engine.close()
        }
    },

    async viewer() {
        const engine = await createPdfEngine()
        const options = { assetBaseUrl: ASSET_BASE_URL, cacheBytes: 1024 }
        const pdf = await engine
            .render(viewerInvoice(false))
            .finally(() => engine.close())
        const viewer = await openPdf(pdf, options)
        try {
            const pageSize = viewer.getPageSize(0)
            const half = await viewer.renderPage(0, { scale: 0.5 })
            const controller = new AbortController()
            const pending = outcome(
                viewer.renderPage(0, {
                    scale: 2,
                    signal: controller.signal,
                    priority: 'background',
                }),
            )
            // Let the worker request start before cancelling the rasterization.
            await Promise.resolve()
            controller.abort()
            const aborted = await pending
            const visible = await viewer.renderPage(0, { priority: 'visible' })
            viewer.close()

            const direct = await openPdf(
                { document: viewerInvoice(false) },
                options,
            )
            try {
                const frame = await direct.renderPage(0)
                return {
                    pageCount: viewer.pageCount,
                    pageSize,
                    half: { width: half.width, height: half.height },
                    visible: { width: visible.width, height: visible.height },
                    rgbaBytes: visible.rgba.byteLength,
                    marker: containsColor(visible.rgba, revisionColors[0]),
                    callerKeptBytes: header(pdf) === '%PDF-',
                    aborted,
                    closed: await outcome(viewer.renderPage(0)),
                    invalid: await outcome(
                        openPdf(new ArrayBuffer(4), options),
                    ),
                    direct: {
                        pageCount: direct.pageCount,
                        width: frame.width,
                        height: frame.height,
                        marker: containsColor(frame.rgba, revisionColors[0]),
                    },
                }
            } finally {
                direct.close()
            }
        } finally {
            viewer.close()
        }
    },
}

export type Checks = typeof checks

declare global {
    interface Window {
        rentnerPdfChecks: Checks
    }
}

window.rentnerPdfChecks = checks
document.body.dataset.ready = 'true'
