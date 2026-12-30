// Type-level tests of `openPdf()`: `undefined` only comes with `onError`.
import {
    openPdf,
    type OpenPdfOptions,
    type PdfViewerDocument,
} from '@rentnerkev/pdf/viewer/core'

declare const source: Blob
declare const options: OpenPdfOptions

const plain: Promise<PdfViewerDocument> = openPdf(source)
const withOptions: Promise<PdfViewerDocument> = openPdf(source, options)
const reported: Promise<PdfViewerDocument | undefined> = openPdf(source, {
    ...options,
    onError: ({ code, message }) => {
        const wrong: boolean = code === 'INCORRECT_PASSWORD'
        // @ts-expect-error -- no error has this code
        const unknown: boolean = code === 'WRONG_PASSWORD'
        console.log(wrong, unknown, message)
    },
})
// @ts-expect-error -- with onError, there may be no document
const certain: Promise<PdfViewerDocument> = openPdf(source, {
    onError() {},
})

const asked = [
    openPdf(source, { onPassword: () => 'secret' }),
    openPdf(source, { onPassword: () => null }),
    openPdf(source, { onPassword: () => prompt('Password') }),
    openPdf(source, { onPassword: async () => null }),
    // @ts-expect-error -- a password is text
    openPdf(source, { onPassword: () => 42 }),
]

export { asked, certain, plain, reported, withOptions }
