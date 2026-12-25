// The worker engine beyond rendering in this browser: page export, merging
// and render progress. The PDFs go back as Base64, so the Playwright tests can
// compare them with what the native engine of the package writes.
import { type RenderProgress, RentnerPdfError } from '@rentnerkev/pdf'
import { openPdf, type PdfPageSize } from '@rentnerkev/pdf/viewer/core'
import { ASSET_BASE_URL, createPdfEngine } from '../pdf/engine.ts'
import { type Draft, invoiceDocument } from '../pdf/invoice.tsx'
import { exportedPages, mergedPages } from './page-selections.ts'

/** How a call failed, as data Playwright can read. */
export interface Failure {
    readonly name: string
    readonly code?: string
    readonly path?: string
}

/** Two pages of the invoice. */
const twoPages: Draft = {
    number: 'RE-2026-0042',
    customer: 'Example Ltd',
    items: 60,
    loadMs: 0,
}

function base64(bytes: Uint8Array): string {
    let binary = ''
    for (let start = 0; start < bytes.length; start += 0x8000)
        binary += String.fromCharCode(...bytes.subarray(start, start + 0x8000))
    return btoa(binary)
}

function sameBytes(left: Uint8Array, right: Uint8Array): boolean {
    return (
        left.length === right.length &&
        left.every((byte, index) => byte === right[index])
    )
}

/** The error of a call that must fail. */
function failure(promise: Promise<unknown>): Promise<Failure | 'resolved'> {
    return promise.then(
        () => 'resolved' as const,
        (error: unknown) => ({
            name: error instanceof Error ? error.name : typeof error,
            ...(error instanceof RentnerPdfError
                ? { code: error.code, path: error.path }
                : {}),
        }),
    )
}

/** The page sizes the viewer engine reads, rotation applied. */
async function pageSizes(pdf: Uint8Array): Promise<PdfPageSize[]> {
    const viewer = await openPdf(pdf.slice(), { assetBaseUrl: ASSET_BASE_URL })
    try {
        return Array.from({ length: viewer.pageCount }, (_, index) => {
            const { width, height } = viewer.getPageSize(index)
            return {
                width: Math.round(width * 100) / 100,
                height: Math.round(height * 100) / 100,
            }
        })
    } finally {
        viewer.close()
    }
}

export const featureChecks = {
    /** exportPages() and mergePdfs() of the worker engine. */
    async pageWorkflows() {
        const engine = await createPdfEngine()
        try {
            const source = await engine.render(invoiceDocument(twoPages))
            const exported = await engine.exportPages(source, {
                pages: exportedPages,
            })
            const merged = await engine.mergePdfs([
                exported,
                { pdf: source, pages: mergedPages },
            ])
            return {
                source: base64(source),
                exported: base64(exported),
                merged: base64(merged),
                sizes: {
                    source: await pageSizes(source),
                    exported: await pageSizes(exported),
                    merged: await pageSizes(merged),
                },
                invalid: await failure(
                    engine.exportPages(source, { pages: [0, 12] }),
                ),
                unreadable: await failure(
                    engine.mergePdfs([source, source.subarray(0, 40)]),
                ),
            }
        } finally {
            await engine.close()
        }
    },

    /** onProgress of a long render and of a preview through the worker. */
    async renderProgress() {
        const engine = await createPdfEngine()
        try {
            // Long enough that a render usually reports stages before its end.
            const long = invoiceDocument({ ...twoPages, items: 8000 })
            const plain = await engine.renderDetailed(long)
            const updates: RenderProgress[] = []
            const started = performance.now()
            const reported = await engine.renderDetailed(long, {
                onProgress: (progress) => updates.push(progress),
            })
            const renderMs = performance.now() - started
            const preview: RenderProgress[] = []
            await engine.renderPreview(invoiceDocument(twoPages), {
                onProgress: (progress) => preview.push(progress),
            })
            return {
                pageCount: reported.pageCount,
                samePdf: sameBytes(plain.pdf, reported.pdf),
                updates,
                renderMs,
                preview,
            }
        } finally {
            await engine.close()
        }
    },
}
