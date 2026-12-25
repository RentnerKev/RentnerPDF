import { describe, expect, test } from 'bun:test'
import {
    downloadName,
    downloadBlob,
    printPdf,
} from '../../../../react/Components/PdfViewer/viewer-files.ts'
import { withPageDocument, type PrintFrame } from '../../page-document.ts'

const bytes = new TextEncoder().encode('%PDF-1.7')
const pdf = new Blob([bytes])

describe('the name of a download', () => {
    test('comes from the caller, the file or the end of the URL', () => {
        const file = new File([bytes], 'scan.pdf')
        expect(downloadName(file, 'Offer 12')).toBe('Offer 12.pdf')
        expect(downloadName(file, '  ')).toBe('scan.pdf')
        expect(downloadName('/files/report%202026.PDF?v=1#page=2')).toBe(
            'report 2026.PDF',
        )
        expect(downloadName(new URL('https://example.test/a/b.pdf'))).toBe(
            'b.pdf',
        )
    })

    test('falls back for sources without a usable name', () => {
        for (const source of [
            undefined,
            bytes,
            pdf,
            '/api/files/12',
            '/files/%E0%A4%A.pdf',
        ])
            expect(downloadName(source)).toBe('document.pdf')
    })

    test('has no characters that a file system rejects', () => {
        expect(downloadName(undefined, '../a\\b:c*"d"\u0000.pdf')).toBe(
            '.._a_b_c__d__.pdf',
        )
    })
})

test('a download goes through a link that does not stay', async () => {
    await withPageDocument(async ({ downloads }) => {
        downloadBlob(pdf, 'offer.pdf')
        const [download] = downloads
        expect(download?.name).toBe('offer.pdf')
        expect(await download!.file).toEqual(bytes)
    })
})

/** Starts a print and waits for the file in its frame. */
async function startPrint(
    run: (
        frame: PrintFrame,
        controller: AbortController,
        errors: readonly unknown[],
    ) => void | Promise<void>,
) {
    return withPageDocument(async ({ frames }) => {
        const controller = new AbortController()
        const errors: unknown[] = []
        printPdf(
            pdf,
            controller.signal,
            (error) => void errors.push(error),
            'PDF',
        )
        await frames[0]!.file
        await run(frames[0]!, controller, errors)
    })
}

describe('a print', () => {
    test('removes its frame when the viewer goes away', async () => {
        await startPrint((frame, controller, errors) => {
            expect(frame.isConnected).toBe(true)
            controller.abort()
            expect(frame.isConnected).toBe(false)
            frame.dispatchEvent(new Event('load'))
            expect(frame.contentWindow?.printed).toBe(0)
            expect(errors).toEqual([])
        })
    })

    test('does not start for a viewer that is gone', async () => {
        await withPageDocument(async ({ frames }) => {
            printPdf(pdf, AbortSignal.abort(), () => {}, 'PDF')
            expect(frames).toEqual([])
        })
    })

    test('reports a file that does not load', async () => {
        await startPrint((frame, _, errors) => {
            frame.dispatchEvent(new Event('error'))
            expect(errors).toMatchObject([
                { message: 'Could not load the PDF for printing' },
            ])
            expect(frame.isConnected).toBe(false)
        })
    })

    test('reports a browser that cannot print', async () => {
        await startPrint((frame, _, errors) => {
            frame.contentWindow = null
            frame.dispatchEvent(new Event('load'))
            expect(errors).toMatchObject([
                { message: 'PDF printing is unavailable' },
            ])
            expect(frame.isConnected).toBe(false)
        })
    })

    test('cleans up when the page takes no frame', async () => {
        await withPageDocument(async ({ refuse }) => {
            const failure = new Error('blocked')
            refuse(failure)
            const { signal } = new AbortController()
            expect(() => printPdf(pdf, signal, () => {}, 'PDF')).toThrow(
                failure,
            )
        })
    })
})
