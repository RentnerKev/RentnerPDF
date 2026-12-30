// Type-level tests of `openPdf()`: `undefined` only comes with `onError`.
import {
    openPdf,
    type OpenPdfErrorOptions,
    type OpenPdfOptions,
    type PdfViewerDocument,
} from '@rentnerkev/pdf/viewer/core'

declare const source: Blob
declare const options: OpenPdfOptions
declare const maybeReported: OpenPdfOptions & Partial<OpenPdfErrorOptions>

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

const withoutFunction: Promise<PdfViewerDocument> = openPdf(source, {
    onError: undefined,
})
const optional: Promise<PdfViewerDocument | undefined> = openPdf(
    source,
    maybeReported,
)
// @ts-expect-error -- the options may have an `onError`
const uncertain: Promise<PdfViewerDocument> = openPdf(source, maybeReported)

/** Wrappers from before `onError` keep their types. */
async function wrapped(
    ...args: Parameters<typeof openPdf>
): Promise<Awaited<ReturnType<typeof openPdf>>> {
    const pdf: PdfViewerDocument = await openPdf(...args)
    return pdf
}

const asked = [
    openPdf(source, { onPassword: () => 'secret' }),
    openPdf(source, { onPassword: () => null }),
    openPdf(source, { onPassword: () => prompt('Password') }),
    openPdf(source, { onPassword: async () => null }),
    // @ts-expect-error -- a password is text
    openPdf(source, { onPassword: () => 42 }),
]

export {
    asked,
    certain,
    optional,
    plain,
    reported,
    uncertain,
    withoutFunction,
    withOptions,
    wrapped,
}
